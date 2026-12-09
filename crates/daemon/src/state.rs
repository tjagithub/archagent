//! What the daemon knows: worktrees, their engines and last checks, and subscribers.

use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet};
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use archagent_broker::{Headroom, Pool, PoolError, Serial};
use archagent_core::Compared;
use archagent_core::delivery::{Extent, Summary};
use archagent_engine::{Cache, Engine, EngineError};
use archagent_snapshot::{Repo, SnapshotError, Spec, Worktree};
use archagent_store::Store;
use notify::{RecommendedWatcher, RecursiveMode, Watcher};

use crate::agent::Agents;
use crate::lock;
use crate::options::Options;
use crate::outbox::Subscribers;
use crate::protocol::{Event, Status, WorktreeState};

/// Pending file changes, merged at the source; see `watch`.
#[derive(Default)]
pub(crate) struct Changes {
    pub roots: BTreeMap<PathBuf, Instant>,
    pub rediscover: bool,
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

pub(crate) struct State {
    pub common: PathBuf,
    pub socket: PathBuf,
    pub opts: Options,
    pub watcher: Mutex<Option<RecommendedWatcher>>,
    pub changes: Mutex<Changes>,
    pub subscribers: Subscribers,
    pub pool: Arc<Pool>,
    pub connections: AtomicUsize,
    /// The latest sample; see `headroom::control`.
    pub headroom: Mutex<Headroom>,
    pub store: Store,
    pub agents: Agents,
    rechecks: Serial<PathBuf>,
    started: Instant,
    cache: Cache,
    last_activity: Mutex<Instant>,
    stopping: AtomicBool,
    worktrees: Mutex<BTreeMap<PathBuf, Tracked>>,
    watched: Mutex<BTreeSet<PathBuf>>,
}

impl State {
    pub fn new(common: PathBuf, socket: PathBuf, opts: Options, store: Store) -> Arc<Self> {
        let pool = Arc::new(Pool::new(opts.workers, opts.queue, opts.wait));
        Arc::new_cyclic(|me: &std::sync::Weak<Self>| {
            let me = me.clone();
            let rechecks = Serial::new(pool.clone(), move |root: &PathBuf| {
                if let Some(state) = me.upgrade() {
                    state.recheck(root);
                }
            });
            Self::with(common, socket, opts, store, pool, rechecks)
        })
    }

    fn with(
        common: PathBuf,
        socket: PathBuf,
        opts: Options,
        store: Store,
        pool: Arc<Pool>,
        rechecks: Serial<PathBuf>,
    ) -> Self {
        Self {
            common,
            socket,
            opts,
            store,
            agents: Agents::default(),
            watcher: Mutex::new(None),
            changes: Mutex::default(),
            subscribers: Subscribers::default(),
            pool,
            connections: AtomicUsize::new(0),
            headroom: Mutex::default(),
            rechecks,
            started: Instant::now(),
            cache: Cache::default(),
            last_activity: Mutex::new(Instant::now()),
            stopping: AtomicBool::new(false),
            worktrees: Mutex::new(BTreeMap::new()),
            watched: Mutex::new(BTreeSet::new()),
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

    /// Queues a recheck on the worktree's actor; requests merge while one is queued or running.
    pub fn request_recheck(&self, root: &Path) {
        if let Err(e @ PoolError::Busy) = self.rechecks.request(root.to_path_buf()) {
            eprintln!("archagent: recheck of {}: {e}", root.display());
        }
    }

    /// Checks base → worktree and pushes what changed since the last check. The first check is silent.
    fn recheck(&self, root: &Path) {
        let result = self.engine(root).and_then(|e| {
            let _permit = crate::machine::hold();
            Ok((e.policy.budget(), e.check(&Spec::Base, &Spec::Worktree, &[])?))
        });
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
        let notify = t.last.is_some();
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
        let event = Event {
            worktree: root.into(),
            branch,
            appeared,
            cleared,
            more: 0,
            missed: 0,
            summary: sel.summary,
            fails: sel.fails,
        };
        self.subscribers.broadcast(&event, budget);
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
        let headroom = *lock(&self.headroom);
        Status {
            pid: std::process::id(),
            build: crate::build_id(),
            common_dir: self.common.clone(),
            socket: self.socket.clone(),
            uptime_secs: self.started.elapsed().as_secs(),
            idle_secs: self.idle().as_secs(),
            subscribers: self.subscribers.count(),
            connections: self.connections.load(Ordering::SeqCst),
            workers: self.pool.workers(),
            limit: self.pool.limit(),
            load: headroom.load,
            mem_free_pct: headroom.mem_free_pct,
            running: self.pool.running(),
            queued: self.pool.queued(),
            queue_capacity: self.pool.capacity(),
            permits: crate::machine::permits().slots(),
            permits_held: crate::machine::permits().held(),
            worktrees: self.worktree_states(),
        }
    }
}
