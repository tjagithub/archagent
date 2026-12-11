//! File events to rechecks: classify each path, then wait for quiescence per worktree.
//! The watcher callback keeps one timestamp per worktree, so an event storm cannot grow a queue.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::thread;

use archagent_broker::Look;
use archagent_core::config::FILE_NAME;
use archagent_engine::is_source;

use crate::changes::Settled;
use crate::lock;
use crate::state::State;

const SKIP_DIRS: &[&str] = &[".git", "node_modules", "target", "dist", "build"];

enum Change {
    Worktree { root: PathBuf, config: bool },
    Worktrees,
}

pub(crate) fn start(state: &Arc<State>) -> notify::Result<()> {
    let weak = Arc::downgrade(state);
    let handler = move |res: notify::Result<notify::Event>| {
        let Some(state) = weak.upgrade() else { return };
        match res {
            Ok(event) if !event.kind.is_access() => event.paths.iter().for_each(|p| note(&state, p)),
            Ok(_) => {}
            Err(e) => eprintln!("archagent: watch error: {e}"),
        }
    };
    *lock(&state.watcher) = Some(notify::recommended_watcher(handler)?);
    let s = state.clone();
    thread::spawn(move || follow(&s));
    Ok(())
}

fn classify(state: &State, path: &Path) -> Option<Change> {
    if let Ok(rel) = path.strip_prefix(state.common.join("worktrees")) {
        return (rel.components().count() <= 1).then_some(Change::Worktrees);
    }
    let root = state.root_of(path)?;
    let rel = path.strip_prefix(&root).ok()?;
    if rel.components().any(|c| c.as_os_str().to_str().is_some_and(|c| SKIP_DIRS.contains(&c))) {
        return None;
    }
    let rel = rel.to_str()?;
    if rel == FILE_NAME {
        return Some(Change::Worktree { root, config: true });
    }
    is_source(rel).then_some(Change::Worktree { root, config: false })
}

fn note(state: &State, path: &Path) {
    match classify(state, path) {
        Some(Change::Worktree { root, config }) => {
            if config {
                state.drop_engine(&root);
            }
            state.changes.update(|c| c.changed(root));
        }
        Some(Change::Worktrees) => state.changes.update(|c| c.rediscover()),
        None => {}
    }
}

/// Rechecks each worktree once its changes settled. Sleeps while nothing changes.
fn follow(state: &State) {
    let settled = || {
        state.changes.wait(|c, now| {
            if state.is_stopping() {
                return Look::Done(None);
            }
            match c.next(now, state.opts.quiescence) {
                Look::Done(s) => Look::Done(Some(s)),
                Look::Wait => Look::Wait,
                Look::Until(t) => Look::Until(t),
            }
        })
    };
    while let Some(Settled { rediscover, roots }) = settled() {
        if rediscover {
            match state.rediscover() {
                Ok(added) => added.iter().for_each(|r| state.request_recheck(r)),
                Err(e) => eprintln!("archagent: worktree discovery: {e}"),
            }
        }
        roots.iter().for_each(|r| state.request_recheck(r));
    }
}
