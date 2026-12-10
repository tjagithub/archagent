//! `claim.*` methods (ADR 7): sessions reserve a context, a layer or a path glob; overlap is checked on files.

use std::collections::BTreeSet;

use archagent_core::claims::files;
use archagent_snapshot::Spec;
use archagent_store::NewClaim;
use serde_json::Value;

use crate::protocol::{
    ClaimParams, Claimed, Conflict, ENGINE_ERROR, INVALID_PARAMS, IdsParams, ListParams, METHOD_NOT_FOUND, RpcError,
};
use crate::rpc::{engine_for, ok, params, rpc_error, store_error, worktree};
use crate::state::State;

/// The session and its ancestors.
fn lineage(state: &State, id: &str) -> Result<BTreeSet<String>, RpcError> {
    let mut out = BTreeSet::new();
    let mut next = Some(id.to_string());
    while let Some(id) = next.filter(|id| out.insert(id.clone())) {
        next = state.store.session(&id).map_err(store_error)?.parent;
    }
    Ok(out)
}

/// Runs in the pool: resolves the scope on the worktree's files and compares it with other sessions' claims.
pub(crate) fn acquire(state: &State, p: Value) -> Result<Value, RpcError> {
    let p: ClaimParams = params(p)?;
    let session = p.session.filter(|s| !s.is_empty());
    let session = session.ok_or_else(|| rpc_error(INVALID_PARAMS, "a claim belongs to a session; give one"))?;
    let mine = lineage(state, &session)?;
    let worktree = worktree(state, &p.dir)?;
    let engine = engine_for(state, &worktree)?;
    let _permit = crate::machine::hold();
    let snap = engine.snapshot(&Spec::Worktree).map_err(|e| rpc_error(ENGINE_ERROR, e))?;
    let config = &engine.policy.config;
    let paths = || snap.files.keys().map(String::as_str);
    let covered = files(&p.scope, config, paths()).map_err(|e| rpc_error(INVALID_PARAMS, e))?;

    let mut conflicts = Vec::new();
    for claim in state.store.claims(false).map_err(store_error)? {
        // A session and its subagents share their claims.
        if mine.contains(&claim.session) || lineage(state, &claim.session)?.contains(&session) {
            continue;
        }
        let theirs = files(&claim.scope, config, paths()).unwrap_or_default();
        let shared: Vec<String> = covered.intersection(&theirs).cloned().collect();
        if !shared.is_empty() {
            conflicts.push(Conflict { claim, files: shared });
        }
    }
    let claim = if conflicts.is_empty() || p.force {
        let new = NewClaim { session, worktree, scope: p.scope, reason: p.reason };
        Some(state.store.claim(&new).map_err(store_error)?)
    } else {
        None
    };
    ok(Claimed { claim, files: covered.len(), conflicts })
}

pub(crate) fn handle(state: &State, method: &str, p: Value) -> Result<Value, RpcError> {
    match method {
        "claim.release" => {
            let ids = params::<IdsParams>(p)?.ids;
            let released: Result<Vec<_>, _> = ids.iter().map(|id| state.store.release(id)).collect();
            ok(released.map_err(store_error)?)
        }
        "claim.list" => ok(state.store.claims(params::<ListParams>(p)?.all).map_err(store_error)?),
        _ => Err(rpc_error(METHOD_NOT_FOUND, format!("unknown method {method}"))),
    }
}
