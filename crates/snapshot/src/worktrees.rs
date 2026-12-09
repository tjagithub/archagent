use std::path::PathBuf;

use crate::Result;
use crate::git::err;

/// One worktree of a repository, as `git worktree list` shows it. Bare repositories are skipped.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Worktree {
    pub root: PathBuf,
    pub head: Option<String>,
    /// Short branch name, or `None` when detached.
    pub branch: Option<String>,
}

/// The main worktree first, then the linked ones.
pub fn list(repo: &gix::Repository) -> Result<Vec<Worktree>> {
    let mut found = Vec::new();
    for wt in repo.worktrees_including_main().map_err(err)? {
        let Ok(wt) = wt else { continue };
        let Some(root) = wt.workdir().map(PathBuf::from) else { continue };
        let head = wt.head_id().ok().map(|id| id.to_string());
        let branch = wt.head_name().ok().flatten().map(|name| name.shorten().to_string());
        found.push(Worktree { root, head, branch });
    }
    Ok(found)
}
