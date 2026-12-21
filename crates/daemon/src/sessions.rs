//! `session.*` methods: register, end and list agent sessions (ADR 7).

use archagent_snapshot::{Repo, Spec};
use archagent_store::{EndReason, NewSession};
use serde_json::Value;

use crate::protocol::{ENGINE_ERROR, ListParams, METHOD_NOT_FOUND, RegisterParams, RpcError, SessionParams};
use crate::rpc::{ok, params, rpc_error, store_error, worktree};
use crate::state::State;

/// Ends a session on request: its open views close and its claims are no longer live.
pub(crate) fn end(state: &State, id: &str) -> Result<Vec<String>, RpcError> {
    let ended = state.store.end(id, EndReason::Request).map_err(store_error)?;
    crate::views::abandon(state, &ended);
    state.changed();
    crate::liveness::recount(state);
    Ok(ended)
}

/// A process holds one conversation at a time, so an older open session of it was left by `/clear` or
/// `/resume` without a `SessionEnd`, as a process that started before the hook did. Its claims lapse.
fn supersede(state: &State, current: &archagent_store::Session) -> Result<(), RpcError> {
    let open = state.store.sessions(false).map_err(store_error)?;
    let same = |s: &&archagent_store::Session| {
        s.id != current.id && s.parent.is_none() && s.pid == current.pid && s.pid_start == current.pid_start
    };
    for old in open.iter().filter(same) {
        end(state, &old.id)?;
    }
    Ok(())
}

pub(crate) fn handle(state: &State, method: &str, p: Value) -> Result<Value, RpcError> {
    match method {
        "session.register" => {
            let RegisterParams { dir, parent, client, label, harness, pid, pid_start } = params(p)?;
            let pid_start = pid_start.or_else(|| pid.and_then(crate::agent::start_time));
            let worktree = worktree(state, &dir)?;
            let head = Repo::discover(&worktree, "main").and_then(|r| r.resolve(&Spec::Head));
            let start_commit = head.map_err(|e| rpc_error(ENGINE_ERROR, e))?.map(|(sha, _)| sha);
            let new = NewSession { worktree, parent, client, label, harness, pid, pid_start, start_commit };
            let session = state.store.register(&new).map_err(store_error)?;
            if let Some(pid) = session.pid {
                crate::liveness::track(state, pid);
                if session.parent.is_none() {
                    supersede(state, &session)?;
                }
            }
            ok(session)
        }
        "session.end" => ok(end(state, &params::<SessionParams>(p)?.id)?),
        "session.show" => ok(state.store.session(&params::<SessionParams>(p)?.id).map_err(store_error)?),
        "session.list" => ok(state.store.sessions(params::<ListParams>(p)?.all).map_err(store_error)?),
        _ => Err(rpc_error(METHOD_NOT_FOUND, format!("unknown method {method}"))),
    }
}
