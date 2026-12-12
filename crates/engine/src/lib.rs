//! The engine: snapshots in, compared findings out. The CLI runs it in-process; the daemon keeps it warm.

mod accept;
mod baseline;
mod edit;
mod lock;

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::Path;
use std::sync::{Arc, Mutex, PoisonError};

use archagent_core::config::{ConfigError, FILE_NAME};
use archagent_core::delivery::{self, Extent, Selection};
use archagent_core::facts::FileFacts;
use archagent_core::finding::compare;
use archagent_core::moves::follow;
use archagent_core::runtime::Resolved;
use archagent_core::{Compared, Config, Level, Policy};
use archagent_rules::{Analysis, Evaluation, evaluate, missing_target};
use archagent_snapshot::{Repo, Snapshot, SnapshotError, Spec, blob_id, parse_range};
use serde::{Deserialize, Serialize};

/// Files some language adapter reads: TypeScript and JavaScript, Rust, and Cargo manifests.
pub fn is_source(path: &str) -> bool {
    archagent_lang_ts::is_source(path) || archagent_lang_rust::is_source(path)
}

#[hotpath::measure]
fn analyze(path: &str, src: &str) -> FileFacts {
    if archagent_lang_rust::is_source(path) {
        archagent_lang_rust::analyze(path, src)
    } else {
        archagent_lang_ts::analyze(path, src)
    }
}
/// Facts of one text, as `path` would hold it; none for a file no adapter reads.
pub fn facts(path: &str, text: &str) -> FileFacts {
    if is_source(path) { analyze(path, text) } else { FileFacts::default() }
}

pub use accept::TRAILER;
pub use archagent_rules::{GATED, ModuleInfo, Notice};
pub use baseline::{Recorded, tool_id};
pub use lock::{Agreed, Hidden, policy_sha};

#[derive(Debug, thiserror::Error)]
pub enum EngineError {
    #[error(transparent)]
    Config(#[from] ConfigError),
    #[error(transparent)]
    Snapshot(#[from] SnapshotError),
    #[error("bad range: {0}")]
    Range(String),
}

pub type Result<T> = std::result::Result<T, EngineError>;

/// Parsed facts keyed by blob ID and extension. Shared by the engines of all worktrees.
pub type Cache = Arc<Mutex<HashMap<String, Arc<FileFacts>>>>;

pub struct Engine {
    pub repo: Repo,
    pub policy: Policy,
    /// Hash of `archagent.toml`, to match recorded findings.
    policy_id: String,
    cache: Cache,
}

/// One comparison of two snapshots.
#[derive(Debug, Clone)]
pub struct Report {
    pub original: String,
    pub changed: String,
    pub compared: Vec<Compared>,
    /// Paths whose content differs between the two snapshots.
    pub touched: BTreeSet<String>,
    /// The files of the changed side.
    pub after: Snapshot,
    /// The changed side is this worktree, its index or its HEAD, not a revision named by the caller.
    pub current: bool,
    pub notices: Vec<Notice>,
}

/// What `run` checks. Unset fields come from the view, then the config.
#[derive(Debug, Clone, Default)]
pub struct Request {
    pub range: Vec<String>,
    pub extent: Option<Extent>,
    pub budget: Option<usize>,
    pub page: usize,
    pub accept: Vec<String>,
}

pub struct Prepared {
    pub report: Report,
    pub extent: Extent,
    pub budget: usize,
}

/// What `check run` prints and `check.run` returns.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CheckOutput {
    pub original: String,
    pub changed: String,
    pub extent: Extent,
    pub selection: Selection,
    /// How many source files differ between the two sides.
    #[serde(default)]
    pub files: usize,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub notices: Vec<Notice>,
    /// `findings next`: keys sent before that changed since.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub redelivered: Vec<String>,
    /// `findings next` at the end of a turn: the files are those of the turn before.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub repeat: bool,
}

impl CheckOutput {
    /// The findings on this page that must pass.
    pub fn failing(&self) -> usize {
        self.selection.groups.iter().flat_map(|g| &g.findings).filter(|c| c.fails()).count()
    }
}

/// The effective level of one module at one path.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ViewRow {
    pub module: String,
    pub level: Level,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub views: Vec<String>,
    #[serde(default, skip_serializing_if = "toml::Table::is_empty")]
    pub params: toml::Table,
}

impl Report {
    pub fn select(&self, extent: Extent, budget: usize, page: usize) -> Selection {
        delivery::select(&self.compared, extent, &self.touched, budget, page)
    }

    pub fn output(&self, extent: Extent, budget: usize, page: usize) -> CheckOutput {
        CheckOutput {
            original: self.original.clone(),
            changed: self.changed.clone(),
            extent,
            selection: self.select(extent, budget, page),
            files: self.touched.len(),
            notices: self.notices.clone(),
            redelivered: vec![],
            repeat: false,
        }
    }

    /// A hash of the changed files and their content.
    pub fn work(&self) -> String {
        let blob = |p: &String| self.after.files.get(p).map_or("-", |f| f.blob.as_str());
        let files: Vec<String> = self.touched.iter().map(|p| format!("{p} {}", blob(p))).collect();
        blob_id(files.join("\n").as_bytes())
    }
}

fn cache_key(path: &str, blob: &str) -> String {
    let ext = Path::new(path).extension().and_then(|e| e.to_str()).unwrap_or("");
    format!("{blob}.{ext}")
}

impl Engine {
    /// Opens the repository that contains `dir` and loads its `archagent.toml`.
    pub fn open(dir: &Path) -> Result<Self> {
        Self::open_with(dir, Cache::default())
    }

    #[hotpath::measure]
    pub fn open_with(dir: &Path, cache: Cache) -> Result<Self> {
        let mut repo = Repo::discover(dir, "main")?;
        // Read before the config: a write in between then makes this engine outdated, not wrong.
        let policy_id = baseline::policy_id(&std::fs::read(repo.root.join(FILE_NAME)).unwrap_or_default());
        let config = Config::load(&repo.root)?;
        repo.target = config.repo.target.clone();
        Ok(Self { repo, policy: Policy::new(config)?, policy_id, cache })
    }

    /// False once `archagent.toml` has another text than this engine was opened with.
    pub fn is_current(&self) -> bool {
        self.policy_id == baseline::policy_id(&std::fs::read(self.repo.root.join(FILE_NAME)).unwrap_or_default())
    }

    pub fn snapshot(&self, spec: &Spec) -> Result<Snapshot> {
        Ok(self.repo.snapshot(spec, &is_source)?)
    }

    /// Facts for every file of `snap`. Text is read only for cache misses and dropped after its parse.
    #[hotpath::measure]
    pub fn analyze(&self, snap: &Snapshot) -> Result<Analysis> {
        let mut files = BTreeMap::new();
        let mut missing = Vec::new();
        {
            let cache = self.cache.lock().unwrap_or_else(PoisonError::into_inner);
            for (path, file) in &snap.files {
                let key = cache_key(path, &file.blob);
                match cache.get(&key) {
                    Some(facts) => drop(files.insert(path.clone(), facts.clone())),
                    None => missing.push(path.as_str()),
                }
            }
        }
        let mut parsed = Vec::with_capacity(missing.len());
        self.repo.contents(snap, &missing, &mut |path, blob, text| {
            parsed.push((path.to_string(), cache_key(path, blob), Arc::new(analyze(path, text))));
        })?;
        let mut cache = self.cache.lock().unwrap_or_else(PoisonError::into_inner);
        for (path, key, facts) in parsed {
            cache.insert(key, facts.clone());
            files.insert(path, facts);
        }
        Ok(Analysis { files, others: snap.others.clone() })
    }

    /// Findings of one snapshot. A missing file that git ignores is generated, so importing it is no finding.
    fn evaluate(&self, snap: &Snapshot) -> Result<Evaluation> {
        let mut eval = evaluate(&self.analyze(snap)?, &self.policy)?;
        let ignored = self.repo.ignored(&eval.findings.iter().filter_map(missing_target).collect())?;
        eval.findings.retain(|f| missing_target(f).is_none_or(|t| !ignored.contains(t)));
        Ok(eval)
    }

    /// Evaluates both snapshots against the current policy and compares the findings. The original side
    /// comes from a recorded set when this build recorded one under this policy. `accept` holds finding keys.
    #[hotpath::measure]
    pub fn check(&self, original: &Spec, changed: &Spec, accept: &[String]) -> Result<Report> {
        let (before, after) = (self.snapshot(original)?, self.snapshot(changed)?);
        let base = self.repo.resolve(original)?.map(|(sha, _)| sha);
        let mut label = before.label.clone();
        let mut old = match base.as_deref().and_then(|sha| self.reuse(sha)) {
            Some(recorded) => {
                label.push_str(" (recorded)");
                recorded
            }
            None => self.evaluate(&before)?.findings,
        };
        let new = self.evaluate(&after)?;
        if !old.is_empty() && !new.findings.is_empty() {
            follow(&mut old, &new.findings, &self.repo.moves(&before, &after)?);
        }
        let mut compared = compare(&old, &new.findings);
        let mut notices = new.notices;
        notices.extend(accept::apply(&mut compared, &self.acceptances(base.as_deref(), changed, accept)?));
        Ok(Report {
            original: label,
            changed: after.label.clone(),
            compared,
            touched: before.changed_paths(&after).into_iter().collect(),
            after,
            current: matches!(changed, Spec::Worktree | Spec::Staged | Spec::Head),
            notices,
        })
    }

    /// `check run`: `range` uses git diff grammar; `budget` defaults to the config.
    /// A check seen through a runtime view: its paths, raised levels, and its base, extent and budget as defaults.
    #[hotpath::measure]
    pub fn run(&self, req: &Request, view: Option<&Resolved>) -> Result<CheckOutput> {
        let p = self.prepare(req, view)?;
        Ok(p.report.output(p.extent, p.budget, req.page))
    }

    /// The range of work that began at commit `start`; empty when that is the default range.
    pub fn since(&self, start: &str) -> Result<Vec<String>> {
        let usual = self.repo.base_since(None)?;
        Ok(self.repo.base_since(Some(start))?.filter(|b| Some(b) != usual.as_ref()).into_iter().collect())
    }

    /// The report through the view, with the extent and budget it is delivered at.
    pub fn prepare(&self, req: &Request, view: Option<&Resolved>) -> Result<Prepared> {
        let range = match (req.range.as_slice(), view.and_then(|v| v.base.clone())) {
            ([], Some(base)) => vec![base],
            _ => req.range.clone(),
        };
        let (original, changed) = parse_range(&range).map_err(EngineError::Range)?;
        let mut report = self.check(&original, &changed, &req.accept)?;
        let (mut extent, mut budget) = (req.extent, req.budget);
        if let Some(v) = view {
            v.apply(&mut report.compared);
            (extent, budget) = (extent.or(v.extent), budget.or(v.budget));
        }
        let (extent, budget) = (extent.unwrap_or_default(), budget.unwrap_or_else(|| self.policy.budget()));
        Ok(Prepared { report, extent, budget })
    }

    pub fn modules(&self) -> Vec<ModuleInfo> {
        archagent_rules::modules(&self.policy)
    }

    pub fn view_show(&self, path: &str) -> Vec<ViewRow> {
        self.modules()
            .into_iter()
            .map(|m| {
                let eff = self.policy.effective(&m.name, path);
                ViewRow { module: m.name, level: eff.level, views: eff.views, params: eff.params }
            })
            .collect()
    }
}
