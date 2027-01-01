//! The engine: snapshots in, compared findings out. The CLI runs it in-process; the daemon keeps it warm.

mod accept;
mod baseline;
mod edit;
mod lock;
mod report;
mod rules;
mod source;
mod typed;
mod types;
mod uses;

use std::collections::{BTreeMap, HashMap};
use std::path::Path;
use std::sync::{Arc, Mutex, PoisonError};

use archagent_core::config::ConfigError;
use archagent_core::delivery::Extent;
use archagent_core::dialect::Site;
use archagent_core::facts::FileFacts;
use archagent_core::finding::compare;
use archagent_core::moves::follow;
use archagent_core::runtime::Resolved;
use archagent_core::{Effective, Finding, Level, Policy};
use archagent_rules::{Analysis, Evaluation, evaluate, missing_link, missing_target};
use archagent_snapshot::{Repo, Snapshot, SnapshotError, Spec, parse_range};
use serde::{Deserialize, Serialize};

pub use accept::TRAILER;
pub use archagent_lang_ts::server::{Layer, Limits, Refusal, Server, ServerError, locate};
pub use archagent_rules::{GATED, ModuleInfo, Notice};
pub use baseline::{Recorded, tool_id};
pub use lock::{Agreed, Hidden, RULES_TRAILER, policy_sha};
pub use report::{CheckOutput, Prepared, Report};
pub use rules::Rules;
use source::analyze;
pub use source::{facts, is_read, is_source};
pub use uses::Changes;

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

/// Parsed facts keyed by blob ID and kind of file (`cache_key`). Shared by the engines of all worktrees.
pub type Cache = Arc<Mutex<HashMap<String, Arc<FileFacts>>>>;

pub struct Engine {
    pub repo: Repo,
    pub policy: Policy,
    /// Hash of `archagent.toml`, to match recorded findings.
    policy_id: String,
    rules: Rules,
    cache: Cache,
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

/// One text gives other facts under another extension, and as `package.json` others than as `tsconfig.json`.
fn cache_key(path: &str, blob: &str) -> String {
    let name = path.rsplit('/').next().unwrap_or(path);
    let kind = if name.ends_with(".json") { name } else { name.rsplit('.').next().unwrap_or("") };
    format!("{blob}.{kind}")
}

impl Engine {
    /// Opens the repository that contains `dir` and loads its `archagent.toml`.
    pub fn open(dir: &Path) -> Result<Self> {
        Self::open_with(dir, Cache::default())
    }

    #[hotpath::measure]
    pub fn open_with(dir: &Path, cache: Cache) -> Result<Self> {
        let mut repo = Repo::discover(dir, "main")?;
        // The config is made from these texts, so a write in between makes this engine outdated, not wrong.
        let rules = Rules::worktree(&repo)?;
        let config = rules.config()?.with_layers()?;
        repo.target = config.repo.target.clone();
        Ok(Self { repo, policy: Policy::new(config)?, policy_id: rules.id(), rules, cache })
    }

    /// The short hash of every rule file, shown to the agent and the user.
    pub fn rules_sha(&self) -> String {
        self.rules.sha()
    }

    /// False once a rule file has another text than this engine was opened with. A new folder file is not seen here;
    /// the daemon's watcher drops the engine for it.
    pub fn is_current(&self) -> bool {
        self.rules.reread(&self.repo.root) == self.rules
    }

    pub fn snapshot(&self, spec: &Spec) -> Result<Snapshot> {
        Ok(self.repo.snapshot(spec, &is_read)?)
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
        // Documents stay out of the import graph: to an import, one is a file like any other.
        let docs: BTreeMap<_, _> = files.extract_if(.., |_, facts| facts.doc.is_some()).collect();
        let mut others = snap.others.clone();
        let mut site = Site::default();
        if !docs.is_empty() {
            Arc::make_mut(&mut others).extend(docs.keys().cloned());
            // A generator's config may be code, such as `docusaurus.config.ts`.
            site = Site::new(self.repo.on_github(), others.iter().chain(files.keys()).map(String::as_str));
            // The config is read from the worktree, whatever the snapshot is, as a snapshot keeps no text of it.
            for (dir, _) in site.generators.clone() {
                for name in ["hugo.toml", "config/_default/hugo.toml"] {
                    let path = format!("{dir}{name}");
                    if others.contains(&path)
                        && let Ok(text) = std::fs::read_to_string(self.repo.root.join(&path))
                    {
                        site.narrow(&path, &text);
                    }
                }
            }
        }
        Ok(Analysis { files, docs, others, site })
    }

    /// Findings of one snapshot.
    fn evaluate(&self, snap: &Snapshot) -> Result<Evaluation> {
        let mut eval = evaluate(&self.analyze(snap)?, &self.policy)?;
        self.drop_generated(&mut eval.findings)?;
        Ok(eval)
    }

    /// A missing file that git ignores is generated, so importing it is no finding.
    fn drop_generated(&self, findings: &mut Vec<Finding>) -> Result<()> {
        fn target(f: &Finding) -> Option<&str> {
            missing_target(f).or_else(|| missing_link(f))
        }
        let ignored = self.repo.ignored(&findings.iter().filter_map(target).collect())?;
        findings.retain(|f| target(f).is_none_or(|t| !ignored.contains(t)));
        Ok(())
    }

    /// Evaluates both snapshots against the current policy and compares the findings. The original side
    /// comes from a recorded set when this build recorded one under this policy. `accept` holds finding keys.
    #[hotpath::measure]
    pub fn check(&self, original: &Spec, changed: &Spec, accept: &[String]) -> Result<Report> {
        let (before, after) = (self.snapshot(original)?, self.snapshot(changed)?);
        let base = self.repo.resolve(original)?.map(|(sha, _)| sha);
        let mut label = before.label.clone();
        let mut old = match base.as_deref().and_then(|sha| self.reuse(sha)) {
            Some(mut recorded) => {
                label.push_str(" (recorded)");
                self.drop_generated(&mut recorded)?;
                recorded
            }
            None => self.evaluate(&before)?.findings,
        };
        let mut new = self.evaluate(&after)?;
        let typed = self.typed((&before, &after), (original, changed))?;
        old.extend(typed.0);
        new.findings.extend(typed.1);
        if !old.is_empty() && !new.findings.is_empty() {
            follow(&mut old, &new.findings, &self.repo.moves(&before, &after)?, &new.groups);
        }
        let mut compared = compare(&old, &new.findings);
        let mut notices = new.notices;
        notices.extend(accept::apply(&mut compared, &self.acceptances(base.as_deref(), changed, accept)?));
        Ok(Report {
            original: label,
            changed: after.label.clone(),
            compared,
            touched: before.changed_paths(&after).into_iter().collect(),
            before,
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
        let row =
            |module: String, eff: Effective| ViewRow { module, level: eff.level, views: eff.views, params: eff.params };
        let named = self.policy.named(path);
        let mut rows = Vec::new();
        for m in self.modules() {
            let eff = self.policy.effective(&m.name, path);
            // A finding name has a row only where its level is not that of its rule.
            let apart = named.iter().filter(|(_, rule, e)| *rule == m.name && e.level != eff.level);
            let apart: Vec<ViewRow> = apart.map(|(name, _, e)| row((*name).into(), e.clone())).collect();
            rows.push(row(m.name, eff));
            rows.extend(apart);
        }
        rows
    }
}
