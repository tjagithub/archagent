//! Worktrees that a session changes without an edit of its own, as through the shell: told apart by the state of
//! each one when it was last looked at.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use archagent_snapshot::{Repo, SnapshotError};
use archagent_store::Session;

use crate::protocol::{ENGINE_ERROR, RpcError};
use crate::rpc::{rpc_error, store_error};
use crate::state::State;

fn git(e: SnapshotError) -> RpcError {
    rpc_error(ENGINE_ERROR, e)
}

/// The worktrees but `root` and those the session works in, each with its state now.
fn others(state: &State, session: &Session, root: &Path) -> Result<Vec<(PathBuf, String)>, RpcError> {
    let repo = Repo { root: state.common.clone(), target: "main".into() };
    let mut out = Vec::new();
    for w in repo.worktrees().map_err(git)? {
        let Ok(dir) = w.root.canonicalize() else { continue };
        if dir == root || dir == session.worktree || session.worktrees.contains_key(&dir) {
            continue;
        }
        let now = Repo { root: dir.clone(), target: repo.target.clone() }.state().map_err(git)?;
        out.push((dir, now));
    }
    Ok(out)
}

pub(crate) fn mark(state: &State, session: &str, root: &Path) -> Result<(), RpcError> {
    let s = state.store.session(session).map_err(store_error)?;
    if s.elsewhere.is_some() {
        return Ok(());
    }
    let states = others(state, &s, root)?.into_iter().collect();
    state.store.mark_elsewhere(session, states).map_err(store_error)
}

/// The worktrees that changed since the last look and where no other open session works.
pub(crate) fn changed(state: &State, session: &str, root: &Path) -> Result<Vec<PathBuf>, RpcError> {
    let s = state.store.session(session).map_err(store_error)?;
    if s.elsewhere.is_none() {
        return Ok(vec![]);
    }
    let open = state.store.sessions(false).map_err(store_error)?;
    let taken: BTreeSet<&PathBuf> =
        open.iter().filter(|o| o.id != s.id).flat_map(|o| o.worktrees.keys().chain([&o.worktree])).collect();
    let mut out = Vec::new();
    for (dir, now) in others(state, &s, root)? {
        if state.store.moved(session, &dir, &now).map_err(store_error)? && !taken.contains(&dir) {
            out.push(dir);
        }
    }
    Ok(out)
}
