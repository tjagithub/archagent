//! Snapshots of a git repository: `base`, `head`, `staged`, `worktree` or any revision.
//! Reads go through gix (ADR 6); notes writes, fetch and push still run the git CLI.

mod cli;
mod git;
mod lines;
mod merge;
mod moves;
mod notes;
mod range;
mod worktrees;

pub use git::blob_id;
pub use lines::{changes as line_changes, moves as line_moves};
pub use merge::Trial;
pub use notes::NOTES_REF;
pub use range::{Spec, parse_range};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;

pub use worktrees::Worktree;

#[derive(Debug, thiserror::Error)]
pub enum SnapshotError {
    #[error("not inside a git repository: {0}")]
    NotARepo(String),
    #[error("git {args} failed: {stderr}")]
    Git { args: String, stderr: String },
    #[error("git: {0}")]
    Gix(String),
    #[error(transparent)]
    Io(#[from] std::io::Error),
}

pub type Result<T> = std::result::Result<T, SnapshotError>;

#[derive(Debug, Clone)]
pub struct File {
    /// Git blob ID (hex SHA-1 of the blob object).
    pub blob: String,
}

/// Where a snapshot's file text comes from.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Source {
    #[default]
    Objects,
    Worktree,
}

/// Paths and blob IDs only; `Repo::contents` streams the text of the files a caller needs.
#[derive(Debug, Clone, Default)]
pub struct Snapshot {
    pub label: String,
    pub files: BTreeMap<String, File>,
    /// Every other path of the tree: files that were not kept, submodules and links. A link's target is read under
    /// its own path, so reading it here too would count its code twice.
    pub others: Arc<BTreeSet<String>>,
    pub source: Source,
}

impl Snapshot {
    /// Paths whose blob differs between `self` and `other`, including added and removed files.
    #[hotpath::measure]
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
    #[hotpath::measure]
    pub fn discover(dir: &Path, target: &str) -> Result<Self> {
        let not_a_repo = || SnapshotError::NotARepo(dir.display().to_string());
        let repo = gix::discover(dir).map_err(|_| not_a_repo())?;
        let root = std::fs::canonicalize(repo.workdir().ok_or_else(not_a_repo)?)?;
        Ok(Self { root, target: target.into() })
    }

    /// Whether the `origin` remote is on github.com.
    pub fn on_github(&self) -> bool {
        git::open(&self.root).is_ok_and(|repo| git::on_github(&repo))
    }

    /// The git common dir, shared by every worktree of the repository.
    pub fn common_dir(&self) -> Result<PathBuf> {
        let repo = git::open(&self.root)?;
        Ok(std::fs::canonicalize(repo.current_dir().join(repo.common_dir()))?)
    }

    pub fn worktrees(&self) -> Result<Vec<Worktree>> {
        worktrees::list(&git::open(&self.root)?)
    }

    /// Loads the files of `spec` whose paths pass `keep`.
    pub fn snapshot(&self, spec: &Spec, keep: &dyn Fn(&str) -> bool) -> Result<Snapshot> {
        match spec {
            Spec::Worktree => git::worktree(&git::open(&self.root)?, &self.root, keep),
            Spec::Staged => git::staged(&git::open(&self.root)?, keep),
            _ => match self.resolve(spec)? {
                Some((sha, label)) => {
                    let mut snap = git::tree(&git::open(&self.root)?, &sha, keep)?;
                    snap.label = label;
                    Ok(snap)
                }
                None => Ok(Snapshot { label: format!("{} (empty)", spec.name()), ..Default::default() }),
            },
        }
    }

    /// Those of `paths` that git ignores, as a file, as a directory or with a script extension.
    /// Reads the ignore files of the worktree.
    pub fn ignored(&self, paths: &BTreeSet<&str>) -> Result<BTreeSet<String>> {
        if paths.is_empty() { Ok(BTreeSet::new()) } else { git::ignored(&git::open(&self.root)?, paths) }
    }

    /// Calls `each(path, blob, text)` for `paths` of `snap`, one file at a time. Worktree files are read
    /// again, so `blob` is the ID of the text read and can differ from the snapshot's if the file changed.
    pub fn contents(&self, snap: &Snapshot, paths: &[&str], each: &mut dyn FnMut(&str, &str, &str)) -> Result<()> {
        match snap.source {
            Source::Worktree => git::read_files(&self.root, paths, each),
            Source::Objects => {
                let blobs = paths.iter().filter_map(|p| snap.files.get(*p).map(|f| (*p, f.blob.as_str())));
                git::cat_blobs(&self.root, blobs.collect(), each)
            }
        }
    }

    /// Resolves a commit spec to a SHA and a label. `None` means the empty tree.
    #[hotpath::measure]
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

    /// The base of work that began at commit `start`. A commit or merge to the target branch moves `Spec::Base` past
    /// that work, and then the base is where it began. A rebased branch keeps `Spec::Base`, which still covers it.
    pub fn base_since(&self, start: Option<&str>) -> Result<Option<String>> {
        let Some((base, _)) = self.resolve(&Spec::Base)? else { return Ok(None) };
        let shared = start.and_then(|s| self.merge_base(&base, s));
        let landed = self.rev("HEAD").as_ref() == Some(&base);
        Ok(Some(shared.filter(|s| landed || Some(s.as_str()) == start).unwrap_or(base)))
    }

    fn rev(&self, rev: &str) -> Option<String> {
        git::rev(&git::open(&self.root).ok()?, rev)
    }

    /// The default branch of `origin`, as a clone records it in `origin/HEAD`.
    pub fn default_branch(&self) -> Option<String> {
        git::default_branch(&git::open(&self.root).ok()?)
    }

    fn target_rev(&self) -> Option<String> {
        self.rev(&self.target).or_else(|| self.rev(&format!("origin/{}", self.target)))
    }

    fn merge_base(&self, a: &str, b: &str) -> Option<String> {
        git::merge_base(&git::open(&self.root).ok()?, a, b)
    }
}
