//! What the daemon knows: worktrees, their engines and last checks, and subscribers.

use std::collections::{BTreeMap, BTreeSet};
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Instant;

use archagent_broker::{Pool, PoolError, Serial, Signal};
use archagent_core::Compared;
use archagent_engine::{Cache, Engine, EngineError};
use archagent_snapshot::{Repo, SnapshotError, Spec, Worktree};
use archagent_store::Store;
use notify::{RecommendedWatcher, RecursiveMode, Watcher};

use crate::board::Board;
use crate::changes::Changes;
use crate::exits::Exits;
use crate::life::Life;
use crate::lock;
use crate::options::Options;
use crate::outbox::Subscribers;
use crate::protocol::{Event, Notice, WorktreeState};

mod activity;
mod asks;
mod last;
mod status;

pub(crate) use asks::{Asked, Asks, Clashes};
pub(crate) use last::{LastCheck, severe_first};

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
    pub changes: Signal<Changes>,
    pub subscribers: Subscribers,
    pub board: Signal<Board>,
    pub pool: Arc<Pool>,
    pub connections: AtomicUsize,
    pub store: Store,
    pub life: Signal<Life>,
    pub exits: Arc<Exits>,
    rechecks: Serial<PathBuf>,
    started: Instant,
    pub(crate) cache: Cache,
    stopping: AtomicBool,
    worktrees: Mutex<BTreeMap<PathBuf, Tracked>>,
    watched: Mutex<BTreeSet<PathBuf>>,
    pub(crate) update: Option<Arc<crate::update::Update>>,
    /// Edits in other sessions' claims that the user was asked about.
    pub(crate) asked: Asks,
    pub(crate) clashes: Clashes,
}

impl State {
    pub fn new(common: PathBuf, socket: PathBuf, opts: Options, store: Store) -> std::io::Result<Arc<Self>> {
        let exits = Arc::new(Exits::new()?);
        let pool = Arc::new(Pool::new(opts.workers, opts.queue, opts.wait));
        Ok(Arc::new_cyclic(|me: &std::sync::Weak<Self>| {
            let me = me.clone();
            let rechecks = Serial::new(pool.clone(), move |root: &PathBuf| {
                if let Some(state) = me.upgrade() {
                    state.recheck(root);
                    state.changed();
                }
            });
            Self::with(common, socket, opts, store, exits, pool, rechecks)
        }))
    }

    fn with(
        common: PathBuf,
        socket: PathBuf,
        opts: Options,
        store: Store,
        exits: Arc<Exits>,
        pool: Arc<Pool>,
        rechecks: Serial<PathBuf>,
    ) -> Self {
        Self {
            common,
            socket,
            opts,
            store,
            life: Signal::new(Life::new()),
            exits,
            watcher: Mutex::new(None),
            changes: Signal::default(),
            subscribers: Subscribers::default(),
            board: Signal::default(),
            pool,
            connections: AtomicUsize::new(0),
            rechecks,
            started: Instant::now(),
            cache: Cache::default(),
            stopping: AtomicBool::new(false),
            worktrees: Mutex::new(BTreeMap::new()),
            watched: Mutex::new(BTreeSet::new()),
            update: crate::update::Update::from_env().map(Arc::new),
            asked: Asks::default(),
            clashes: Clashes::default(),
        }
    }

    pub fn is_stopping(&self) -> bool {
        self.stopping.load(Ordering::SeqCst)
    }

    /// Sets the stop flag and wakes the accept loop and the observers.
    pub fn stop(&self) {
        if !self.stopping.swap(true, Ordering::SeqCst) {
            let _ = UnixStream::connect(&self.socket);
            self.life.update(|_| true);
            self.changes.update(|_| true);
            self.board.update(Board::close);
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
            self.rediscover()?.iter().for_each(|r| self.request_recheck(r));
        }
        Ok(root)
    }

    /// The engine of a tracked worktree, or a fresh untracked one. The file is compared at each use, as an agent can ask
    /// for a check before the watcher tells that `archagent.toml` changed.
    pub fn engine(&self, root: &Path) -> Result<Arc<Engine>, EngineError> {
        let known = lock(&self.worktrees).get(root).and_then(|t| t.engine.clone());
        if let Some(engine) = known.filter(|e| e.is_current()) {
            return Ok(engine);
        }
        let engine = Arc::new(Engine::open_with(root, self.cache.clone())?);
        if let Some(t) = lock(&self.worktrees).get_mut(root) {
            t.engine = Some(engine.clone());
        }
        Ok(engine)
    }

    /// Forgets the engine of a worktree, as a rule file came or went and the engine cannot see that itself.
    pub fn drop_engine(&self, root: &Path) {
        if let Some(t) = lock(&self.worktrees).get_mut(root) {
            t.engine = None;
        }
    }

    /// Queues a recheck on the worktree's actor; requests merge while one is queued or running.
    pub fn request_recheck(&self, root: &Path) {
        self.sample_headroom();
        if let Err(e @ PoolError::Busy) = self.rechecks.request(root.to_path_buf()) {
            eprintln!("archagent: recheck of {}: {e}", root.display());
        }
    }

    /// Checks base → worktree and pushes what changed since the last check. The first check is silent.
    fn recheck(&self, root: &Path) {
        let _job = self.job();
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
        let last = LastCheck::of(&report);
        let (summary, fails) = (last.summary.clone(), last.fails);
        let notify = t.last.is_some();
        let prev = t.last.take().map(|l| l.findings).unwrap_or_default();
        let mut appeared: Vec<Compared> =
            last.findings.iter().filter(|(k, _)| !prev.contains_key(*k)).map(|(_, c)| c.clone()).collect();
        let gone = |(k, _): &(String, Compared)| !last.findings.contains_key(k);
        let cleared: Vec<Compared> = prev.into_iter().filter(gone).map(|(_, c)| c).collect();
        t.last = Some(last);
        let branch = t.info.branch.clone();
        drop(map);
        if !notify || (appeared.is_empty() && cleared.is_empty()) {
            return;
        }
        severe_first(&mut appeared);
        let event =
            Event { seq: 0, worktree: root.into(), branch, appeared, cleared, more: 0, missed: 0, summary, fails };
        self.subscribers.publish(&self.store, Notice::FindingsChanged(event), budget);
    }

    /// The last check of a worktree, or why it failed. None until the first one ends.
    pub fn last(&self, root: &Path) -> Result<Option<LastCheck>, String> {
        let map = lock(&self.worktrees);
        let Some(t) = map.get(root) else { return Ok(None) };
        t.error.clone().map_or_else(|| Ok(t.last.clone()), Err)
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
}
