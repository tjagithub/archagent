//! `session.watch`: one thread per watcher sends the session's whole state after each change. A slow reader misses
//! only states that a newer one replaced.

use std::io::Write;
use std::net::Shutdown;
use std::os::unix::net::UnixStream;
use std::path::Path;
use std::sync::Arc;
use std::thread;

use archagent_core::config::FILE_NAME;
use archagent_core::{Compared, Level};
use archagent_engine::{Engine, EngineError, policy_sha};
use archagent_snapshot::Spec;
use archagent_store::Session;
use serde_json::json;

use crate::outbox::STALLED;
use crate::protocol::{Change, ENGINE_ERROR, Open, Overview, Place, RpcError, Rules};
use crate::rpc::{rpc_error, store_error};
use crate::state::{LastCheck, State, severe_first};

/// Open findings sent per worktree; the counts cover all.
const LISTED: usize = 20;

pub(crate) fn watch(state: &Arc<State>, stream: UnixStream, session: String) -> u64 {
    let id = state.join();
    let s = state.clone();
    thread::spawn(move || {
        follow(&s, id, &session, &stream);
        // The connection thread then reads the end of the stream and removes the watcher.
        let _ = stream.shutdown(Shutdown::Both);
    });
    id
}

/// Returns when the watcher left, its reader is gone or the session ended.
fn follow(state: &Arc<State>, id: u64, session: &str, mut stream: &UnixStream) {
    let _ = stream.set_write_timeout(Some(STALLED));
    let (mut seen, mut sent) = (None, None);
    while let Some(version) = state.board.wait(|b, _| b.next(id, seen)) {
        seen = Some(version);
        let now = match overview(state, session) {
            Ok(Some(now)) => now,
            Ok(None) => return,
            Err(e) => {
                eprintln!("archagent: session {session}: {}", e.message);
                return;
            }
        };
        if sent.as_ref() == Some(&now) {
            continue;
        }
        let line = format!("{}\n", json!({ "jsonrpc": "2.0", "method": "session.state", "params": now }));
        if stream.write_all(line.as_bytes()).is_err() {
            return;
        }
        sent = Some(now);
    }
}

/// None once the session ended.
fn overview(state: &Arc<State>, id: &str) -> Result<Option<Overview>, RpcError> {
    let session = state.store.session(id).map_err(store_error)?;
    if session.ended.is_some() {
        return Ok(None);
    }
    let others = session.worktrees.keys().filter(|w| **w != session.worktree);
    let roots = std::iter::once(&session.worktree).chain(others).filter(|w| w.is_dir());
    let worktrees = roots.map(|root| place(state, &session, root)).collect();
    let claims = state.store.claims(false).map_err(store_error)?;
    let update = state.update.as_ref().and_then(|u| u.note());
    let version = env!("CARGO_PKG_VERSION").to_owned();
    Ok(Some(Overview { session: session.id.clone(), worktrees, claims, version, update }))
}

fn place(state: &Arc<State>, session: &Session, root: &Path) -> Place {
    let mut place = Place { root: root.into(), rules: None, change: None, error: None };
    let Ok(text) = std::fs::read_to_string(root.join(FILE_NAME)) else { return place };
    match state.engine(root) {
        Ok(engine) => place.rules = Some(rules(&engine, &text)),
        Err(e) => {
            place.error = Some(e.to_string());
            return place;
        }
    }
    match checked(state, session, root) {
        Ok(last) => place.change = last.map(change),
        Err(e) => place.error = Some(e.message),
    }
    place
}

fn rules(engine: &Engine, text: &str) -> Rules {
    let modules = engine.modules();
    let at = |level| modules.iter().filter(|m| m.level == level && m.inactive.is_none()).count();
    Rules { sha: policy_sha(text), enforce: at(Level::Enforce), warn: at(Level::Warn) }
}

/// The last check against the base. Work committed to the base branch is not in it, so that is checked from the
/// commit the session began at, as at the end of a turn.
fn checked(state: &Arc<State>, session: &Session, root: &Path) -> Result<Option<LastCheck>, RpcError> {
    let engine_error = |e: EngineError| rpc_error(ENGINE_ERROR, e);
    let engine = state.engine(root).map_err(engine_error)?;
    let range = session.start_commit.as_deref().map(|s| engine.since(s)).transpose().map_err(engine_error)?;
    let Some(start) = range.unwrap_or_default().pop() else {
        return state.last(root).map_err(|e| rpc_error(ENGINE_ERROR, e));
    };
    let s = state.clone();
    let check = move || {
        let _job = s.job();
        let _permit = crate::machine::hold();
        engine.check(&Spec::Rev(start), &Spec::Worktree, &[]).map(|r| LastCheck::of(&r))
    };
    state.pool.run(check).map_err(|e| rpc_error(ENGINE_ERROR, e))?.map(Some).map_err(engine_error)
}

fn change(last: LastCheck) -> Change {
    let mut open: Vec<Compared> = last.findings.into_values().filter(|c| c.accepted.is_empty()).collect();
    severe_first(&mut open);
    let enforce = open.iter().filter(|c| c.fails()).count();
    let warn = open.len() - enforce;
    open.truncate(LISTED);
    Change { files: last.files, summary: last.summary, enforce, warn, open: open.into_iter().map(listed).collect() }
}

fn listed(c: Compared) -> Open {
    let enforce = c.fails();
    let f = c.finding;
    Open { key: f.key, enforce, path: f.path, line: f.line, message: f.message, fix: f.fix }
}

#[cfg(test)]
mod tests;
