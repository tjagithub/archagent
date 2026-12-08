//! The engine: snapshots in, compared findings out. The CLI runs it in-process; the daemon keeps it warm.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::Path;
use std::sync::{Arc, Mutex, PoisonError};

use archagent_core::config::ConfigError;
use archagent_core::delivery::{self, Extent, Selection};
use archagent_core::facts::FileFacts;
use archagent_core::finding::compare;
use archagent_core::{Compared, Config, Level, Policy};
use archagent_rules::{Analysis, evaluate};
use archagent_snapshot::{Repo, Snapshot, SnapshotError, Spec, parse_range};
use serde::{Deserialize, Serialize};

/// Files some language adapter reads: TypeScript and JavaScript, Rust, and Cargo manifests.
pub fn is_source(path: &str) -> bool {
    archagent_lang_ts::is_source(path) || archagent_lang_rust::is_source(path)
}

fn analyze(path: &str, src: &str) -> FileFacts {
    if archagent_lang_rust::is_source(path) {
        archagent_lang_rust::analyze(path, src)
    } else {
        archagent_lang_ts::analyze(path, src)
    }
}
pub use archagent_rules::{ModuleInfo, Notice};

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
    pub notices: Vec<Notice>,
}

/// What `check run` prints and `check.run` returns.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CheckOutput {
    pub original: String,
    pub changed: String,
    pub extent: Extent,
    pub selection: Selection,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub notices: Vec<Notice>,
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
            notices: self.notices.clone(),
        }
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

    pub fn open_with(dir: &Path, cache: Cache) -> Result<Self> {
        let mut repo = Repo::discover(dir, "main")?;
        let config = Config::load(&repo.root)?;
        repo.target = config.repo.target.clone();
        Ok(Self { repo, policy: Policy::new(config)?, cache })
    }

    pub fn snapshot(&self, spec: &Spec) -> Result<Snapshot> {
        Ok(self.repo.snapshot(spec, &is_source)?)
    }

    pub fn analyze(&self, snap: &Snapshot) -> Analysis {
        let mut files = BTreeMap::new();
        let mut missing = Vec::new();
        {
            let cache = self.cache.lock().unwrap_or_else(PoisonError::into_inner);
            for (path, file) in &snap.files {
                let key = cache_key(path, &file.blob);
                match cache.get(&key) {
                    Some(facts) => drop(files.insert(path.clone(), facts.clone())),
                    None => missing.push((path, key, file)),
                }
            }
        }
        let parsed: Vec<_> =
            missing.into_iter().map(|(path, key, file)| (path, key, Arc::new(analyze(path, &file.text)))).collect();
        let mut cache = self.cache.lock().unwrap_or_else(PoisonError::into_inner);
        for (path, key, facts) in parsed {
            cache.insert(key, facts.clone());
            files.insert(path.clone(), facts);
        }
        Analysis { files }
    }

    /// Evaluates both snapshots against the current policy and compares the findings.
    pub fn check(&self, original: &Spec, changed: &Spec) -> Result<Report> {
        let (before, after) = (self.snapshot(original)?, self.snapshot(changed)?);
        let old = evaluate(&self.analyze(&before), &self.policy)?;
        let new = evaluate(&self.analyze(&after), &self.policy)?;
        Ok(Report {
            original: before.label.clone(),
            changed: after.label.clone(),
            compared: compare(&old.findings, &new.findings),
            touched: before.changed_paths(&after).into_iter().collect(),
            notices: new.notices,
        })
    }

    /// `check run`: `range` uses git diff grammar; `budget` defaults to the config.
    pub fn run(&self, range: &[String], extent: Extent, budget: Option<usize>, page: usize) -> Result<CheckOutput> {
        let (original, changed) = parse_range(range).map_err(EngineError::Range)?;
        let report = self.check(&original, &changed)?;
        Ok(report.output(extent, budget.unwrap_or_else(|| self.policy.budget()), page))
    }

    pub fn modules(&self) -> Vec<ModuleInfo> {
        archagent_rules::modules(&self.policy)
    }

    pub fn view_show(&self, path: &str) -> Vec<ViewRow> {
        self.modules()
            .into_iter()
            .map(|m| {
                let eff = self.policy.effective(&m.name, path, Level::Warn);
                ViewRow { module: m.name, level: eff.level, views: eff.views, params: eff.params }
            })
            .collect()
    }
}
