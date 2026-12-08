//! What the daemon knows: worktrees, their engines and last checks, and subscribers.

use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet};
use std::io::Write;
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use archagent_core::Compared;
use archagent_core::delivery::{Extent, Summary};
use archagent_engine::{Cache, Engine, EngineError};
use archagent_snapshot::{Repo, SnapshotError, Spec, Worktree};
use notify::{RecommendedWatcher, RecursiveMode, Watcher};

use crate::protocol::{Event, Message, Status, WorktreeState};
use crate::server::Options;

pub(crate) fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

struct LastCheck {
    findings: BTreeMap<String, Compared>,
    summary: Summary,
    fails: bool,
}

struct Tracked {
    info: Worktree,
    engine: Option<Arc<Engine>>,
    last: Option<LastCheck>,
    error: Option<String>,
}

struct Subscriber {
    id: u64,
    stream: UnixStream,
    root: Option<PathBuf>,
    budget: Option<usize>,
}

pub(crate) struct State {
    pub common: PathBuf,
    pub socket: PathBuf,
    pub opts: Options,
    pub watcher: Mutex<Option<RecommendedWatcher>>,
    started: Instant,
    cache: Cache,
    last_activity: Mutex<Instant>,
    stopping: AtomicBool,
    worktrees: Mutex<BTreeMap<PathBuf, Tracked>>,
    watched: Mutex<BTreeSet<PathBuf>>,
    subscribers: Mutex<Vec<Subscriber>>,
    next_subscriber: AtomicU64,
}

impl State {
    pub fn new(common: PathBuf, socket: PathBuf, opts: Options) -> Self {
        Self {
            common,
            socket,
            opts,
            watcher: Mutex::new(None),
            started: Instant::now(),
            cache: Cache::default(),
            last_activity: Mutex::new(Instant::now()),
            stopping: AtomicBool::new(false),
            worktrees: Mutex::new(BTreeMap::new()),
            watched: Mutex::new(BTreeSet::new()),
            subscribers: Mutex::new(Vec::new()),
            next_subscriber: AtomicU64::new(1),
        }
    }

    pub fn touch(&self) {
        *lock(&self.last_activity) = Instant::now();
    }

    pub fn idle(&self) -> Duration {
        lock(&self.last_activity).elapsed()
    }

    pub fn is_stopping(&self) -> bool {
        self.stopping.load(Ordering::SeqCst)
    }

    /// Sets the stop flag and wakes the accept loop.
    pub fn stop(&self) {
        if !self.stopping.swap(true, Ordering::SeqCst) {
            let _ = UnixStream::connect(&self.socket);
        }
    }

    /// The tracked worktree with the longest root that contains `path`.
    pub fn root_of(&self, path: &Path) -> Option<PathBuf> {
        lock(&self.worktrees).keys().filter(|r| path.starts_with(r)).max_by_key(|r| r.as_os_str().len()).cloned()
    }

    /// Reads `git worktree list`, tracks and watches new worktrees, and returns their roots.
    pub fn rediscover(&self) -> Result<Vec<PathBuf>, SnapshotError> {
        let repo = Repo { root: self.common.clone(), target: "main".into() };
        let found: BTreeMap<PathBuf, Worktree> =
            repo.worktrees()?.into_iter().filter_map(|w| Some((std::fs::canonicalize(&w.root).ok()?, w))).collect();
        let mut added = Vec::new();
        {
            let mut map = lock(&self.worktrees);
            map.retain(|root, _| found.contains_key(root));
            for (root, info) in found {
                match map.get_mut(&root) {
                    Some(t) => t.info = info,
                    None => {
                        added.push(root.clone());
                        map.insert(root, Tracked { info, engine: None, last: None, error: None });
                    }
                }
            }
        }
        self.watch(&added);
        Ok(added)
    }

    fn watch(&self, roots: &[PathBuf]) {
        let mut guard = lock(&self.watcher);
        let Some(watcher) = guard.as_mut() else { return };
        let mut watched = lock(&self.watched);
        let worktrees_dir = self.common.join("worktrees");
        let common_inside = roots.iter().chain(watched.iter()).any(|r| self.common.starts_with(r));
        let mut wanted: Vec<(PathBuf, RecursiveMode)> =
            roots.iter().map(|r| (r.clone(), RecursiveMode::Recursive)).collect();
        if !common_inside {
            wanted.push((self.common.clone(), RecursiveMode::NonRecursive));
            if worktrees_dir.is_dir() {
                wanted.push((worktrees_dir, RecursiveMode::NonRecursive));
            }
        }
        for (path, mode) in wanted {
            if !watched.contains(&path) {
                match watcher.watch(&path, mode) {
                    Ok(()) => drop(watched.insert(path)),
                    Err(e) => eprintln!("archagent: cannot watch {}: {e}", path.display()),
                }
            }
        }
    }

    /// The canonical root of the worktree that contains `dir`. Rediscovers once when unknown.
    pub fn resolve_root(&self, dir: &Path) -> Result<PathBuf, EngineError> {
        let root = std::fs::canonicalize(Repo::discover(dir, "main")?.root).map_err(SnapshotError::from)?;
        if !lock(&self.worktrees).contains_key(&root) {
            self.rediscover()?;
        }
        Ok(root)
    }

    /// The engine of a tracked worktree, or a fresh untracked one.
    pub fn engine(&self, root: &Path) -> Result<Arc<Engine>, EngineError> {
        if let Some(engine) = lock(&self.worktrees).get(root).and_then(|t| t.engine.clone()) {
            return Ok(engine);
        }
        let engine = Arc::new(Engine::open_with(root, self.cache.clone())?);
        if let Some(t) = lock(&self.worktrees).get_mut(root) {
            t.engine = Some(engine.clone());
        }
        Ok(engine)
    }

    /// Forgets the engine so the next check reloads `archagent.toml`.
    pub fn drop_engine(&self, root: &Path) {
        if let Some(t) = lock(&self.worktrees).get_mut(root) {
            t.engine = None;
        }
    }

    /// Checks base → worktree and, when `notify`, pushes what changed since the last check.
    pub fn recheck(&self, root: &Path, notify: bool) {
        let result = self.engine(root).and_then(|e| Ok((e.policy.budget(), e.check(&Spec::Base, &Spec::Worktree)?)));
        let mut map = lock(&self.worktrees);
        let Some(t) = map.get_mut(root) else { return };
        let (budget, report) = match result {
            Ok(r) => r,
            Err(e) => {
                t.error = Some(e.to_string());
                return;
            }
        };
        t.error = None;
        let sel = report.select(Extent::Change, 0, 1);
        let now: BTreeMap<String, Compared> =
            sel.groups.into_iter().flat_map(|g| g.findings).map(|c| (c.finding.key.clone(), c)).collect();
        let prev = t.last.take().map(|l| l.findings).unwrap_or_default();
        let mut appeared: Vec<Compared> =
            now.iter().filter(|(k, _)| !prev.contains_key(*k)).map(|(_, c)| c.clone()).collect();
        let cleared: Vec<Compared> = prev.into_iter().filter(|(k, _)| !now.contains_key(k)).map(|(_, c)| c).collect();
        t.last = Some(LastCheck { findings: now, summary: sel.summary.clone(), fails: sel.fails });
        let branch = t.info.branch.clone();
        drop(map);
        if !notify || (appeared.is_empty() && cleared.is_empty()) {
            return;
        }
        appeared.sort_by(|a, b| {
            let rank = |c: &Compared| (Reverse(c.finding.level), c.finding.path.clone(), c.finding.line);
            rank(a).cmp(&rank(b))
        });
        let event =
            Event { worktree: root.into(), branch, appeared, cleared, more: 0, summary: sel.summary, fails: sel.fails };
        self.broadcast(event, budget);
    }

    fn broadcast(&self, event: Event, default_budget: usize) {
        lock(&self.subscribers).retain_mut(|s| {
            if s.root.as_ref().is_some_and(|r| *r != event.worktree) {
                return true;
            }
            let budget = s.budget.unwrap_or(default_budget);
            let take = if budget == 0 { event.appeared.len() } else { budget.min(event.appeared.len()) };
            let mut e = event.clone();
            e.more = e.appeared.len() - take;
            e.appeared.truncate(take);
            let Ok(params) = serde_json::to_value(&e) else { return true };
            let msg = Message { jsonrpc: "2.0".into(), id: None, method: "event".into(), params };
            let Ok(mut line) = serde_json::to_string(&msg) else { return true };
            line.push('\n');
            s.stream.write_all(line.as_bytes()).is_ok()
        });
    }

    pub fn subscribe(&self, stream: UnixStream, root: Option<PathBuf>, budget: Option<usize>) -> u64 {
        let id = self.next_subscriber.fetch_add(1, Ordering::SeqCst);
        let _ = stream.set_write_timeout(Some(Duration::from_secs(1)));
        lock(&self.subscribers).push(Subscriber { id, stream, root, budget });
        id
    }

    pub fn unsubscribe(&self, id: u64) {
        lock(&self.subscribers).retain(|s| s.id != id);
    }

    pub fn subscriber_count(&self) -> usize {
        lock(&self.subscribers).len()
    }

    pub fn worktree_states(&self) -> Vec<WorktreeState> {
        lock(&self.worktrees)
            .iter()
            .map(|(root, t)| WorktreeState {
                root: root.clone(),
                branch: t.info.branch.clone(),
                head: t.info.head.clone(),
                summary: t.last.as_ref().map(|l| l.summary.clone()),
                fails: t.last.as_ref().is_some_and(|l| l.fails),
                error: t.error.clone(),
            })
            .collect()
    }

    pub fn status(&self) -> Status {
        Status {
            pid: std::process::id(),
            build: crate::build_id(),
            common_dir: self.common.clone(),
            socket: self.socket.clone(),
            uptime_secs: self.started.elapsed().as_secs(),
            idle_secs: self.idle().as_secs(),
            subscribers: self.subscriber_count(),
            worktrees: self.worktree_states(),
        }
    }
}
