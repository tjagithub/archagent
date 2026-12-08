use std::fs::TryLockError;
use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::thread;
use std::time::Duration;

use archagent_broker::PoolError;
use archagent_engine::{Engine, EngineError};
use archagent_snapshot::SnapshotError;
use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::Value;

use crate::client::{ClientError, locate};
use crate::protocol::*;
use crate::state::State;
use crate::{headroom, watch};

#[derive(Debug, Clone)]
pub struct Options {
    /// Stop after this long without requests or subscribers.
    pub idle: Duration,
    /// Wait for this long without file changes before a recheck.
    pub quiescence: Duration,
    /// Threads that run checks.
    pub workers: usize,
    /// Checks that may wait for a worker. A request waits up to `wait` for room, then gets `BUSY`.
    pub queue: usize,
    pub wait: Duration,
}

/// Connections beyond this get `BUSY` and are closed.
const MAX_CONNECTIONS: usize = 256;

impl Default for Options {
    fn default() -> Self {
        let idle = std::env::var("ARCHAGENT_IDLE_SECS").ok().and_then(|s| s.parse().ok()).unwrap_or(1800);
        let workers = thread::available_parallelism().map_or(4, |n| n.get());
        let quiescence = Duration::from_millis(300);
        Self { idle: Duration::from_secs(idle), quiescence, workers, queue: workers * 4, wait: Duration::from_secs(30) }
    }
}

#[derive(Debug, thiserror::Error)]
pub enum DaemonError {
    #[error("a daemon already runs on {0}")]
    AlreadyRunning(PathBuf),
    #[error(transparent)]
    Client(#[from] ClientError),
    #[error(transparent)]
    Snapshot(#[from] SnapshotError),
    #[error(transparent)]
    Io(#[from] std::io::Error),
    #[error("watch: {0}")]
    Watch(#[from] notify::Error),
}

/// Runs the daemon of the repository that contains `dir` until it is stopped or idle.
pub fn serve(dir: &Path, opts: Options) -> Result<(), DaemonError> {
    let (socket, common) = locate(dir)?;
    if let Some(parent) = socket.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let lock = crate::open_lock(&crate::lock_path(&common))?;
    match lock.try_lock() {
        Ok(()) => {}
        Err(TryLockError::WouldBlock) => return Err(DaemonError::AlreadyRunning(socket)),
        Err(TryLockError::Error(e)) => return Err(e.into()),
    }
    // The lock holder owns the socket, so one left behind is stale.
    match std::fs::remove_file(&socket) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(e.into()),
        _ => {}
    }
    let listener = UnixListener::bind(&socket)?;
    let state = State::new(common, socket.clone(), opts);
    headroom::apply(&state);
    let s = state.clone();
    thread::spawn(move || headroom::control(&s));
    watch::start(&state)?;
    state.rediscover()?.iter().for_each(|r| state.request_recheck(r));
    let s = state.clone();
    thread::spawn(move || idle_stop(&s));
    eprintln!("archagent daemon {} pid {} on {}", crate::build_id(), std::process::id(), socket.display());

    for stream in listener.incoming() {
        if state.is_stopping() {
            break;
        }
        let Ok(mut stream) = stream else { continue };
        if state.connections.fetch_add(1, Ordering::SeqCst) >= MAX_CONNECTIONS {
            state.connections.fetch_sub(1, Ordering::SeqCst);
            reply(&mut stream, Value::Null, Err(rpc_error(BUSY, "too many connections")));
            continue;
        }
        let s = state.clone();
        thread::spawn(move || {
            connection(&s, stream);
            s.connections.fetch_sub(1, Ordering::SeqCst);
        });
    }
    state.pool.close();
    state.subscribers.close_all();
    *crate::state::lock(&state.watcher) = None;
    let _ = std::fs::remove_file(&socket);
    drop(lock);
    eprintln!("archagent daemon stopped");
    Ok(())
}

fn idle_stop(state: &State) {
    let tick = (state.opts.idle / 10).clamp(Duration::from_millis(50), Duration::from_secs(30));
    while !state.is_stopping() {
        thread::sleep(tick);
        if state.subscribers.count() == 0 && state.idle() >= state.opts.idle {
            eprintln!("archagent daemon idle for {:?}", state.opts.idle);
            state.stop();
        }
    }
}

fn rpc_error(code: i64, e: impl std::fmt::Display) -> RpcError {
    RpcError { code, message: e.to_string() }
}

fn reply(out: &mut UnixStream, id: Value, result: Result<Value, RpcError>) -> bool {
    let (result, error) = match result {
        Ok(v) => (Some(v), None),
        Err(e) => (None, Some(e)),
    };
    let resp = Response { jsonrpc: "2.0".into(), id, result, error };
    let Ok(mut line) = serde_json::to_string(&resp) else { return false };
    line.push('\n');
    out.write_all(line.as_bytes()).is_ok()
}

fn connection(state: &Arc<State>, stream: UnixStream) {
    let Ok(read) = stream.try_clone() else { return };
    let mut out = stream;
    let mut subscription = None;
    for line in BufReader::new(read).lines() {
        let Ok(line) = line else { break };
        if line.trim().is_empty() {
            continue;
        }
        state.touch();
        let msg: Message = match serde_json::from_str(&line) {
            Ok(m) => m,
            Err(e) => {
                reply(&mut out, Value::Null, Err(rpc_error(PARSE_ERROR, e)));
                continue;
            }
        };
        let id = msg.id.clone().unwrap_or(Value::Null);
        if msg.method == "events.watch" {
            let params: Result<WatchParams, _> = params(msg.params);
            let root = params.as_ref().ok().and_then(|p| p.dir.as_deref()).map(|d| state.resolve_root(d));
            let result = match (params, root.transpose()) {
                (Ok(p), Ok(root)) => Ok((p, root)),
                (Err(e), _) => Err(e),
                (_, Err(e)) => Err(rpc_error(ENGINE_ERROR, e)),
            };
            let ok = result.as_ref().map(|_| Value::Bool(true)).map_err(Clone::clone);
            if !reply(&mut out, id, ok) {
                break;
            }
            if let (Ok((p, root)), Ok(stream)) = (result, out.try_clone()) {
                subscription = Some(state.subscribers.add(stream, root, p.budget));
            }
            continue;
        }
        let result = dispatch(state, &msg.method, msg.params);
        if msg.id.is_some() && !reply(&mut out, id, result) {
            break;
        }
        if msg.method == "daemon.stop" {
            state.stop();
        }
    }
    if let Some(id) = subscription {
        state.subscribers.remove(id);
    }
}

fn params<T: DeserializeOwned>(v: Value) -> Result<T, RpcError> {
    serde_json::from_value(v).map_err(|e| rpc_error(INVALID_PARAMS, e))
}

fn ok<T: Serialize>(v: T) -> Result<Value, RpcError> {
    serde_json::to_value(v).map_err(|e| rpc_error(ENGINE_ERROR, e))
}

fn engine_for(state: &State, dir: &Path) -> Result<Arc<Engine>, RpcError> {
    let engine = state.resolve_root(dir).and_then(|root| state.engine(&root));
    engine.map_err(|e: EngineError| rpc_error(ENGINE_ERROR, e))
}

/// The dispatcher: control methods answer on the connection thread; checks go to the worker pool.
fn dispatch(state: &Arc<State>, method: &str, p: Value) -> Result<Value, RpcError> {
    if matches!(method, "check.run" | "module.list" | "view.show") {
        let h = *crate::state::lock(&state.headroom);
        if h.critical() {
            return Err(rpc_error(BUSY, format!("memory is low ({}% free); try again", h.mem_free_pct.unwrap_or(0))));
        }
        let (s, m) = (state.clone(), method.to_string());
        return state.pool.run(move || work(&s, &m, p)).map_err(|e| match e {
            PoolError::Busy => rpc_error(BUSY, format!("{e}: {} checks queued", state.pool.queued())),
            _ => rpc_error(ENGINE_ERROR, e),
        })?;
    }
    match method {
        "daemon.status" => ok(state.status()),
        "daemon.stop" => Ok(Value::Null),
        "worktree.list" => {
            state.rediscover().map_err(|e| rpc_error(ENGINE_ERROR, e))?;
            ok(state.worktree_states())
        }
        _ => Err(rpc_error(METHOD_NOT_FOUND, format!("unknown method {method}"))),
    }
}

fn work(state: &State, method: &str, p: Value) -> Result<Value, RpcError> {
    match method {
        "check.run" => {
            let p: CheckParams = params(p)?;
            let out = engine_for(state, &p.dir)?.run(&p.range, p.extent, p.budget, p.page);
            ok(out.map_err(|e| rpc_error(ENGINE_ERROR, e))?)
        }
        "module.list" => ok(engine_for(state, &params::<DirParams>(p)?.dir)?.modules()),
        "view.show" => {
            let p: ViewParams = params(p)?;
            ok(engine_for(state, &p.dir)?.view_show(&p.path))
        }
        _ => Err(rpc_error(METHOD_NOT_FOUND, format!("unknown method {method}"))),
    }
}
