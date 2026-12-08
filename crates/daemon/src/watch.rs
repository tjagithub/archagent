//! File events to rechecks: classify each path, then wait for quiescence per worktree.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::mpsc::{self, Receiver, RecvTimeoutError};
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

pub(crate) fn start(state: &Arc<State>) -> notify::Result<()> {
    let (tx, rx) = mpsc::channel();
    *lock(&state.watcher) = Some(notify::recommended_watcher(tx)?);
    let s = state.clone();
    thread::spawn(move || debounce(&s, &rx));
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

fn debounce(state: &State, rx: &Receiver<notify::Result<notify::Event>>) {
    let mut pending: BTreeMap<PathBuf, Instant> = BTreeMap::new();
    let mut rediscover = false;
    loop {
        match rx.recv_timeout(TICK) {
            Ok(Ok(event)) if !event.kind.is_access() => {
                for path in &event.paths {
                    match classify(state, path) {
                        Some(Change::Worktree { root, config }) => {
                            if config {
                                state.drop_engine(&root);
                            }
                            pending.insert(root, Instant::now());
                        }
                        Some(Change::Worktrees) => rediscover = true,
                        None => {}
                    }
                }
            }
            Ok(Ok(_)) | Err(RecvTimeoutError::Timeout) => {}
            Ok(Err(e)) => eprintln!("archagent: watch error: {e}"),
            Err(RecvTimeoutError::Disconnected) => return,
        }
        if state.is_stopping() {
            return;
        }
        if std::mem::take(&mut rediscover) {
            match state.rediscover() {
                Ok(added) => added.iter().for_each(|r| state.recheck(r, false)),
                Err(e) => eprintln!("archagent: worktree discovery: {e}"),
            }
        }
        let due: Vec<PathBuf> =
            pending.iter().filter(|(_, t)| t.elapsed() >= state.opts.quiescence).map(|(r, _)| r.clone()).collect();
        for root in due {
            pending.remove(&root);
            state.recheck(&root, true);
        }
    }
}
