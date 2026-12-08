//! The in-process engine: snapshots in, compared findings out.
//! Milestone 2 runs the same engine behind the daemon.

use std::collections::{BTreeSet, HashMap};
use std::path::Path;
use std::sync::Arc;

use archagent_core::config::ConfigError;
use archagent_core::delivery::{self, Extent, Selection};
use archagent_core::finding::compare;
use archagent_core::{Compared, Config, Policy};
use archagent_lang_ts::{FileFacts, analyze, is_source};
use archagent_rules::{Analysis, evaluate};
use archagent_snapshot::{Repo, Snapshot, SnapshotError, Spec};

pub use archagent_rules::{ModuleInfo, Notice};

#[derive(Debug, thiserror::Error)]
pub enum EngineError {
    #[error(transparent)]
    Config(#[from] ConfigError),
    #[error(transparent)]
    Snapshot(#[from] SnapshotError),
}

pub type Result<T> = std::result::Result<T, EngineError>;

pub struct Engine {
    pub repo: Repo,
    pub policy: Policy,
    /// Facts per git blob ID. The same blob in two snapshots is parsed once.
    cache: HashMap<String, Arc<FileFacts>>,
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

impl Report {
    pub fn select(&self, extent: Extent, budget: usize, page: usize) -> Selection {
        delivery::select(&self.compared, extent, &self.touched, budget, page)
    }
}

impl Engine {
    /// Opens the repository that contains `dir` and loads its `archagent.toml`.
    pub fn open(dir: &Path) -> Result<Self> {
        let mut repo = Repo::discover(dir, "main")?;
        let config = Config::load(&repo.root)?;
        repo.target = config.repo.target.clone();
        Ok(Self { repo, policy: Policy::new(config)?, cache: HashMap::new() })
    }

    pub fn snapshot(&self, spec: &Spec) -> Result<Snapshot> {
        Ok(self.repo.snapshot(spec, &is_source)?)
    }

    pub fn analyze(&mut self, snap: &Snapshot) -> Analysis {
        let files = snap
            .files
            .iter()
            .map(|(path, file)| {
                let facts =
                    self.cache.entry(file.blob.clone()).or_insert_with(|| Arc::new(analyze(path, &file.text))).clone();
                (path.clone(), facts)
            })
            .collect();
        Analysis { files }
    }

    /// Evaluates both snapshots against the current policy and compares the findings.
    pub fn check(&mut self, original: &Spec, changed: &Spec) -> Result<Report> {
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

    pub fn modules(&self) -> Vec<ModuleInfo> {
        archagent_rules::modules(&self.policy)
    }
}
