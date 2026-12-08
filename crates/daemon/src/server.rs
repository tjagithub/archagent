use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::thread;
use std::time::Duration;

use archagent_engine::{Engine, EngineError};
use archagent_snapshot::SnapshotError;
use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::Value;

use crate::client::{ClientError, locate};
use crate::protocol::*;
use crate::state::State;
use crate::watch;

#[derive(Debug, Clone)]
pub struct Options {
    /// Stop after this long without requests or subscribers.
    pub idle: Duration,
    /// Wait for this long without file changes before a recheck.
    pub quiescence: Duration,
}

impl Default for Options {
    fn default() -> Self {
        let idle = std::env::var("ARCHAGENT_IDLE_SECS").ok().and_then(|s| s.parse().ok()).unwrap_or(1800);
        Self { idle: Duration::from_secs(idle), quiescence: Duration::from_millis(300) }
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
    if socket.exists() {
        if UnixStream::connect(&socket).is_ok() {
            return Err(DaemonError::AlreadyRunning(socket));
        }
        std::fs::remove_file(&socket)?;
    }
    let listener = UnixListener::bind(&socket)?;
    let state = Arc::new(State::new(common, socket.clone(), opts));
    watch::start(&state)?;
    let roots = state.rediscover()?;
    let s = state.clone();
    thread::spawn(move || roots.iter().for_each(|r| s.recheck(r, false)));
    let s = state.clone();
    thread::spawn(move || idle_stop(&s));
    eprintln!("archagent daemon {} pid {} on {}", crate::build_id(), std::process::id(), socket.display());

    for stream in listener.incoming() {
        if state.is_stopping() {
            break;
        }
        if let Ok(stream) = stream {
            let s = state.clone();
            thread::spawn(move || connection(&s, stream));
        }
    }
    let _ = std::fs::remove_file(&socket);
    eprintln!("archagent daemon stopped");
    Ok(())
}

fn idle_stop(state: &State) {
    let tick = (state.opts.idle / 10).clamp(Duration::from_millis(50), Duration::from_secs(30));
    while !state.is_stopping() {
        thread::sleep(tick);
        if state.subscriber_count() == 0 && state.idle() >= state.opts.idle {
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

fn connection(state: &State, stream: UnixStream) {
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
                subscription = Some(state.subscribe(stream, root, p.budget));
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
        state.unsubscribe(id);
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

fn dispatch(state: &State, method: &str, p: Value) -> Result<Value, RpcError> {
    match method {
        "daemon.status" => ok(state.status()),
        "daemon.stop" => Ok(Value::Null),
        "worktree.list" => {
            state.rediscover().map_err(|e| rpc_error(ENGINE_ERROR, e))?;
            ok(state.worktree_states())
        }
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
