//! Helpers to read params, build results and errors, and find a worktree's engine.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use archagent_broker::Headroom;
use archagent_engine::{Engine, EngineError};
use archagent_store::StoreError;
use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::Value;

use crate::protocol::{BUSY, ENGINE_ERROR, INVALID_PARAMS, RpcError};
use crate::state::State;

pub(crate) fn rpc_error(code: i64, e: impl std::fmt::Display) -> RpcError {
    RpcError { code, message: e.to_string() }
}

pub(crate) fn params<T: DeserializeOwned>(v: Value) -> Result<T, RpcError> {
    serde_json::from_value(v).map_err(|e| rpc_error(INVALID_PARAMS, e))
}

pub(crate) fn ok<T: Serialize>(v: T) -> Result<Value, RpcError> {
    serde_json::to_value(v).map_err(|e| rpc_error(ENGINE_ERROR, e))
}

pub(crate) fn engine_for(state: &State, dir: &Path) -> Result<Arc<Engine>, RpcError> {
    let engine = state.resolve_root(dir).and_then(|root| state.engine(&root));
    engine.map_err(|e: EngineError| rpc_error(ENGINE_ERROR, e))
}

/// Refuses work that needs memory while the machine is nearly out of it.
pub(crate) fn room(h: &Headroom) -> Result<(), RpcError> {
    if h.critical() {
        return Err(rpc_error(BUSY, format!("memory is low ({}% free); try again", h.mem_free_pct.unwrap_or(0))));
    }
    Ok(())
}

/// The worktree that contains `dir`.
pub(crate) fn worktree(state: &State, dir: &Path) -> Result<PathBuf, RpcError> {
    let dir = std::fs::canonicalize(dir).map_err(|e| rpc_error(INVALID_PARAMS, format!("{}: {e}", dir.display())))?;
    state.resolve_root(&dir).map_err(|e| rpc_error(INVALID_PARAMS, e))
}

pub(crate) fn store_error(e: StoreError) -> RpcError {
    match e {
        StoreError::UnknownSession(_)
        | StoreError::Ended(_)
        | StoreError::UnknownView(_)
        | StoreError::ViewClosed(_)
        | StoreError::UnknownClaim(_)
        | StoreError::OtherWorktree { .. } => rpc_error(INVALID_PARAMS, e),
        _ => rpc_error(ENGINE_ERROR, e),
    }
}
