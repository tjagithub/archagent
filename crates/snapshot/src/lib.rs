//! Snapshots of a git repository: `base`, `head`, `staged`, `worktree` or any revision.
//! Milestone 1 reads git through its CLI. ADR 6 moves this to gix.

mod git;
mod notes;
mod range;
mod worktrees;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

pub use notes::NOTES_REF;
pub use range::{Spec, parse_range};
pub use worktrees::Worktree;

#[derive(Debug, thiserror::Error)]
pub enum SnapshotError {
    #[error("not inside a git repository: {0}")]
    NotARepo(String),
    #[error("git {args} failed: {stderr}")]
    Git { args: String, stderr: String },
    #[error("{0}")]
    Io(#[from] std::io::Error),
}

pub type Result<T> = std::result::Result<T, SnapshotError>;

#[derive(Debug, Clone)]
pub struct File {
    /// Git blob ID (hex SHA-1 of the blob object).
    pub blob: String,
    pub text: Arc<str>,
}

#[derive(Debug, Clone, Default)]
pub struct Snapshot {
    pub label: String,
    pub files: BTreeMap<String, File>,
}

impl Snapshot {
    /// Paths whose blob differs between `self` and `other`, including added and removed files.
    pub fn changed_paths(&self, other: &Snapshot) -> Vec<String> {
        let mut out: Vec<String> = other
            .files
            .iter()
            .filter(|(p, f)| self.files.get(*p).map(|o| o.blob != f.blob).unwrap_or(true))
            .map(|(p, _)| p.clone())
            .collect();
        out.extend(self.files.keys().filter(|p| !other.files.contains_key(*p)).cloned());
        out.sort();
        out
    }
}

pub struct Repo {
    pub root: PathBuf,
    /// Branch that `base` is the merge-base with.
    pub target: String,
}

impl Repo {
    pub fn discover(dir: &Path, target: &str) -> Result<Self> {
        let out = git::run(dir, &["rev-parse", "--show-toplevel"])
            .map_err(|_| SnapshotError::NotARepo(dir.display().to_string()))?;
        let root = PathBuf::from(String::from_utf8_lossy(&out).trim());
        Ok(Self { root, target: target.into() })
    }

    /// The git common dir, shared by every worktree of the repository.
    pub fn common_dir(&self) -> Result<PathBuf> {
        let out = git::run(&self.root, &["rev-parse", "--path-format=absolute", "--git-common-dir"])?;
        Ok(PathBuf::from(String::from_utf8_lossy(&out).trim()))
    }

    pub fn worktrees(&self) -> Result<Vec<Worktree>> {
        let out = git::run(&self.root, &["worktree", "list", "--porcelain", "-z"])?;
        Ok(worktrees::parse(&String::from_utf8_lossy(&out)))
    }

    /// Loads the files of `spec` whose paths pass `keep`.
    pub fn snapshot(&self, spec: &Spec, keep: &dyn Fn(&str) -> bool) -> Result<Snapshot> {
        match spec {
            Spec::Worktree => git::worktree(&self.root, keep),
            Spec::Staged => git::staged(&self.root, keep),
            _ => match self.resolve(spec)? {
                Some((sha, label)) => {
                    let mut snap = git::tree(&self.root, &sha, keep)?;
                    snap.label = label;
                    Ok(snap)
                }
                None => Ok(Snapshot { label: format!("{} (empty)", spec.name()), ..Default::default() }),
            },
        }
    }

    /// Resolves a commit spec to a SHA and a label. `None` means the empty tree.
    pub fn resolve(&self, spec: &Spec) -> Result<Option<(String, String)>> {
        let found = match spec {
            Spec::Head => self.rev("HEAD"),
            Spec::Rev(r) => Some(self.rev(r).ok_or_else(|| SnapshotError::Git {
                args: format!("rev-parse {r}"),
                stderr: "unknown revision".into(),
            })?),
            Spec::Parent(r) => self.rev(&format!("{r}^")),
            Spec::Base => {
                let target = self.target_rev();
                let head = self.rev("HEAD");
                match (head, target) {
                    (Some(h), Some(t)) => self.merge_base(&h, &t).or(Some(h)),
                    (h, _) => h,
                }
            }
            Spec::MergeBase(a, b) => {
                let a = self.resolve(a)?.map(|x| x.0);
                let b = self.resolve(b)?.map(|x| x.0);
                match (a, b) {
                    (Some(a), Some(b)) => self.merge_base(&a, &b),
                    _ => None,
                }
            }
            Spec::Worktree | Spec::Staged => None,
        };
        Ok(found.map(|sha| {
            let label = format!("{} {}", spec.name(), &sha[..sha.len().min(10)]);
            (sha, label)
        }))
    }

    fn rev(&self, rev: &str) -> Option<String> {
        let spec = format!("{rev}^{{commit}}");
        let out = git::run(&self.root, &["rev-parse", "--verify", "--quiet", &spec]).ok()?;
        Some(String::from_utf8_lossy(&out).trim().to_string()).filter(|s| !s.is_empty())
    }

    fn target_rev(&self) -> Option<String> {
        self.rev(&self.target).or_else(|| self.rev(&format!("origin/{}", self.target)))
    }

    fn merge_base(&self, a: &str, b: &str) -> Option<String> {
        let out = git::run(&self.root, &["merge-base", a, b]).ok()?;
        Some(String::from_utf8_lossy(&out).trim().to_string()).filter(|s| !s.is_empty())
    }
}
