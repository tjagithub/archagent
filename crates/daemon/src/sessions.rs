//! `session.*` methods: register, end and list agent sessions (ADR 7).

use std::path::Path;

use archagent_store::{EndReason, NewSession, StoreError};
use serde_json::Value;

use crate::protocol::{
    ENGINE_ERROR, INVALID_PARAMS, METHOD_NOT_FOUND, RegisterParams, RpcError, SessionListParams, SessionParams,
};
use crate::rpc::{ok, params, rpc_error};
use crate::state::State;

fn store_error(e: StoreError) -> RpcError {
    match e {
        StoreError::UnknownSession(_) | StoreError::Ended(_) => rpc_error(INVALID_PARAMS, e),
        _ => rpc_error(ENGINE_ERROR, e),
    }
}

fn worktree(state: &State, dir: &Path) -> Result<std::path::PathBuf, RpcError> {
    let dir = std::fs::canonicalize(dir).map_err(|e| rpc_error(INVALID_PARAMS, format!("{}: {e}", dir.display())))?;
    state.resolve_root(&dir).map_err(|e| rpc_error(INVALID_PARAMS, e))
}

pub(crate) fn handle(state: &State, method: &str, p: Value) -> Result<Value, RpcError> {
    match method {
        "session.register" => {
            let RegisterParams { dir, parent, client, label, harness, pid, pid_start } = params(p)?;
            let pid_start = pid_start.or_else(|| pid.and_then(crate::agent::start_time));
            let worktree = worktree(state, &dir)?;
            let new = NewSession { worktree, parent, client, label, harness, pid, pid_start };
            let session = state.store.register(&new).map_err(store_error)?;
            if session.pid.is_some() {
                state.agents.note();
            }
            ok(session)
        }
        "session.end" => {
            ok(state.store.end(&params::<SessionParams>(p)?.id, EndReason::Request).map_err(store_error)?)
        }
        "session.list" => ok(state.store.sessions(params::<SessionListParams>(p)?.all).map_err(store_error)?),
        _ => Err(rpc_error(METHOD_NOT_FOUND, format!("unknown method {method}"))),
    }
}
