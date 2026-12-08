//! File events to rechecks: classify each path, then wait for quiescence per worktree.
//! The watcher callback keeps one timestamp per worktree, so an event storm cannot grow a queue.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

use archagent_core::config::FILE_NAME;
use archagent_engine::is_source;

use crate::state::{State, lock};

const TICK: Duration = Duration::from_millis(50);
const SKIP_DIRS: &[&str] = &[".git", "node_modules", "target", "dist", "build"];

enum Change {
    Worktree { root: PathBuf, config: bool },
    Worktrees,
}

/// Pending changes, merged at the source.
#[derive(Default)]
pub(crate) struct Changes {
    roots: BTreeMap<PathBuf, Instant>,
    rediscover: bool,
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
    thread::spawn(move || debounce(&s));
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
            lock(&state.changes).roots.insert(root, Instant::now());
        }
        Some(Change::Worktrees) => lock(&state.changes).rediscover = true,
        None => {}
    }
}

fn debounce(state: &State) {
    while !state.is_stopping() {
        thread::sleep(TICK);
        let (rediscover, due) = {
            let mut c = lock(&state.changes);
            let due: Vec<PathBuf> =
                c.roots.iter().filter(|(_, t)| t.elapsed() >= state.opts.quiescence).map(|(r, _)| r.clone()).collect();
            for r in &due {
                c.roots.remove(r);
            }
            (std::mem::take(&mut c.rediscover), due)
        };
        if rediscover {
            match state.rediscover() {
                Ok(added) => added.iter().for_each(|r| state.request_recheck(r)),
                Err(e) => eprintln!("archagent: worktree discovery: {e}"),
            }
        }
        due.iter().for_each(|r| state.request_recheck(r));
    }
}
