use std::fs::TryLockError;
use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::thread;

use archagent_broker::PoolError;
use archagent_engine::{Prepared, Request};
use archagent_snapshot::SnapshotError;
use serde_json::Value;

use crate::client::{ClientError, locate};
use crate::options::Options;
use crate::protocol::*;
use crate::rpc::{engine_for, ok, params, rpc_error, store_error};
use crate::state::State;
use crate::{liveness, sessions, watch};

/// Connections beyond this get `BUSY` and are closed.
const MAX_CONNECTIONS: usize = 256;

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
    #[error(transparent)]
    Store(#[from] archagent_store::StoreError),
}

/// Runs the daemon of the repository that contains `dir` until it is stopped or idle.
pub fn serve(dir: &Path, opts: Options) -> Result<(), DaemonError> {
    crate::build_id();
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
    let store = archagent_store::Store::open(&common.join("archagent").join("store.redb"))?;
    let listener = UnixListener::bind(&socket)?;
    let state = State::new(common, socket, opts, store)?;
    let socket = state.socket.clone();
    // The client that started this daemon waits for this line; nobody may read it.
    let _ = writeln!(std::io::stdout(), "ready");
    watch::start(&state)?;
    state.rediscover()?.iter().for_each(|r| state.request_recheck(r));
    liveness::resume(&state);
    let (s, exits) = (Arc::downgrade(&state), state.exits.clone());
    thread::spawn(move || liveness::follow(&s, &exits));
    let s = state.clone();
    thread::spawn(move || s.live());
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
    *crate::lock(&state.watcher) = None;
    state.store.close();
    let _ = std::fs::remove_file(&socket);
    drop(lock);
    eprintln!("archagent daemon stopped");
    Ok(())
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

/// What a connection receives besides replies.
enum Subscription {
    Events(u64),
    Session(u64),
}

fn connection(state: &Arc<State>, stream: UnixStream) {
    let Ok(read) = stream.try_clone() else { return };
    let mut out = stream;
    let mut subscription = None;
    for line in BufReader::new(read).lines() {
        let Ok(line) = line else { break };
        if !line.trim().is_empty() && !message(state, &mut out, &line, &mut subscription) {
            break;
        }
    }
    match subscription {
        Some(Subscription::Events(id)) => {
            state.subscribers.remove(id);
            state.unsubscribed();
        }
        Some(Subscription::Session(id)) => state.leave(id),
        None => {}
    }
}

/// Answers one request line. `false` when the connection is gone.
fn message(state: &Arc<State>, out: &mut UnixStream, line: &str, subscription: &mut Option<Subscription>) -> bool {
    state.touch();
    let msg: Message = match serde_json::from_str(line) {
        Ok(m) => m,
        Err(e) => {
            reply(out, Value::Null, Err(rpc_error(PARSE_ERROR, e)));
            return true;
        }
    };
    if msg.method == "events.watch" {
        return subscribe(state, out, msg, subscription);
    }
    if msg.method == "session.watch" {
        return watch_session(state, out, msg, subscription);
    }
    let id = msg.id.clone().unwrap_or(Value::Null);
    let result = dispatch(state, &msg.method, msg.params);
    if msg.id.is_some() && !reply(out, id, result) {
        return false;
    }
    if msg.method == "daemon.stop" {
        state.stop();
    }
    true
}

/// `events.watch`: replies, then this connection receives events.
fn subscribe(state: &State, out: &mut UnixStream, msg: Message, subscription: &mut Option<Subscription>) -> bool {
    let watch = |raw| -> Result<(WatchParams, Option<PathBuf>), RpcError> {
        let p: WatchParams = params(raw)?;
        let root = p.dir.as_deref().map(|d| state.resolve_root(d)).transpose();
        Ok((p, root.map_err(|e| rpc_error(ENGINE_ERROR, e))?))
    };
    let result = watch(msg.params);
    let ok = result.as_ref().map(|_| Value::Bool(true)).map_err(Clone::clone);
    if !reply(out, msg.id.unwrap_or(Value::Null), ok) {
        return false;
    }
    if let (Ok((p, root)), Ok(stream)) = (result, out.try_clone()) {
        let filter = crate::outbox::Filter { root, budget: p.budget };
        *subscription = Some(Subscription::Events(state.subscribers.add(stream, filter, p.since, &state.store)));
    }
    true
}

/// `session.watch`: replies, then this connection receives the session's state.
fn watch_session(
    state: &Arc<State>,
    out: &mut UnixStream,
    msg: Message,
    subscription: &mut Option<Subscription>,
) -> bool {
    let known = params::<SessionParams>(msg.params).and_then(|p| state.store.session(&p.id).map_err(store_error));
    let ok = known.as_ref().map(|_| Value::Bool(true)).map_err(Clone::clone);
    if !reply(out, msg.id.unwrap_or(Value::Null), ok) {
        return false;
    }
    if let (Ok(session), Ok(stream)) = (known, out.try_clone()) {
        *subscription = Some(Subscription::Session(crate::overview::watch(state, stream, session.id)));
    }
    true
}

/// The dispatcher: control methods answer on the connection thread; checks go to the worker pool.
fn dispatch(state: &Arc<State>, method: &str, p: Value) -> Result<Value, RpcError> {
    if matches!(
        method,
        "check.run"
            | "claim.acquire"
            | "edit.check"
            | "findings.hidden"
            | "findings.next"
            | "module.list"
            | "session.enter"
            | "view.show"
            | "view.close"
    ) {
        let h = state.sample_headroom();
        if h.critical() {
            return Err(rpc_error(BUSY, format!("memory is low ({}% free); try again", h.mem_free_pct.unwrap_or(0))));
        }
        let (s, m) = (state.clone(), method.to_string());
        let job = move || {
            let _job = s.job();
            work(&s, &m, p)
        };
        return state.pool.run(job).map_err(|e| match e {
            PoolError::Busy => rpc_error(BUSY, format!("{e}: {} checks queued", state.pool.queued())),
            _ => rpc_error(ENGINE_ERROR, e),
        })?;
    }
    match method {
        "daemon.status" => ok(state.status()),
        "daemon.stop" => Ok(Value::Null),
        m if m.starts_with("session.") => sessions::handle(state, m, p),
        m if m.starts_with("view.") => crate::views::handle(state, m, p),
        m if m.starts_with("findings.") => crate::findings::handle(state, m, p),
        m if m.starts_with("claim.") => crate::claims::handle(state, m, p),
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
            let (dir, view) = match &p.view {
                Some(id) => crate::views::resolve(state, id).map(|(w, v)| (w, Some(v)))?,
                None => (p.dir.clone(), None),
            };
            let engine = engine_for(state, &dir)?;
            let _permit = crate::machine::hold();
            let req = Request { range: p.range, extent: p.extent, budget: p.budget, page: p.page, accept: p.accept };
            let Prepared { mut report, extent, budget } =
                engine.prepare(&req, view.as_ref()).map_err(|e| rpc_error(ENGINE_ERROR, e))?;
            let caller = crate::claims::caller(state, p.session.as_deref(), p.view.as_deref());
            report.notices.extend(crate::claims::notices(state, caller.as_deref(), &engine, &report, view.as_ref())?);
            ok(report.output(extent, budget, req.page))
        }
        "edit.check" => {
            let p: EditParams = params(p)?;
            if let Some(Err(e)) = p.session.as_deref().map(|s| crate::findings::enter(state, s, &p.dir)) {
                eprintln!("archagent daemon: {}: {}", p.dir.display(), e.message);
            }
            let engine = engine_for(state, &p.dir)?;
            let _permit = crate::machine::hold();
            ok(engine.check_edit(&p.path, &p.text).map_err(|e| rpc_error(ENGINE_ERROR, e))?)
        }
        "module.list" => ok(engine_for(state, &params::<DirParams>(p)?.dir)?.modules()),
        "view.close" => crate::views::close(state, p),
        "findings.hidden" => ok(crate::findings::hidden(state, params(p)?)?),
        "findings.next" => ok(crate::findings::next(state, params(p)?)?),
        "session.enter" => {
            let p: EnterParams = params(p)?;
            ok(crate::findings::enter(state, &p.session, &p.dir)?)
        }
        "claim.acquire" => crate::claims::acquire(state, p),
        "view.show" => {
            let p: ViewParams = params(p)?;
            ok(engine_for(state, &p.dir)?.view_show(&p.path))
        }
        _ => Err(rpc_error(METHOD_NOT_FOUND, format!("unknown method {method}"))),
    }
}
