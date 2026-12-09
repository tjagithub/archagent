//! `view.*` methods: open, close and list runtime views (ADR 12). Closing a view checks it for its roll-up.

use std::path::PathBuf;

use archagent_core::inbox::Mark;
use archagent_core::runtime::{Resolved, Rollup};
use archagent_engine::Request;
use archagent_store::{NewView, StoreError};
use serde_json::Value;

use crate::protocol::{
    ENGINE_ERROR, INVALID_PARAMS, ListParams, METHOD_NOT_FOUND, Notice, RpcError, View, ViewClosed, ViewIdParams,
    ViewOpenParams,
};
use crate::rpc::{engine_for, ok, params, rpc_error, store_error, worktree};
use crate::state::State;

/// `view.open` and `view.list`; `view.close` runs checks, so it goes to the pool through `close`.
pub(crate) fn handle(state: &State, method: &str, p: Value) -> Result<Value, RpcError> {
    match method {
        "view.open" => {
            let ViewOpenParams { dir, parent, session, settings } = params(p)?;
            Resolved::new([("new", &settings)]).map_err(|e| rpc_error(INVALID_PARAMS, e))?;
            let new = NewView { worktree: worktree(state, &dir)?, parent, session, settings };
            ok(state.store.open_view(&new).map_err(store_error)?)
        }
        "view.list" => ok(state.store.views(params::<ListParams>(p)?.all).map_err(store_error)?),
        _ => Err(rpc_error(METHOD_NOT_FOUND, format!("unknown method {method}"))),
    }
}

/// The worktree of an open view, and its chain of views merged.
pub(crate) fn resolve(state: &State, id: &str) -> Result<(PathBuf, Resolved), RpcError> {
    let chain = state.store.chain(id).map_err(store_error)?;
    let leaf = chain.last().ok_or_else(|| store_error(StoreError::UnknownView(id.into())))?;
    if leaf.closed.is_some() {
        return Err(store_error(StoreError::ViewClosed(id.into())));
    }
    let resolved = Resolved::new(chain.iter().map(|v| (v.id.as_str(), &v.settings)));
    Ok((leaf.worktree.clone(), resolved.map_err(|e| rpc_error(INVALID_PARAMS, e))?))
}

/// Closes a view and its open descendants, innermost first, each with the roll-up of its own check.
pub(crate) fn close(state: &State, p: Value) -> Result<Value, RpcError> {
    let id = params::<ViewIdParams>(p)?.id;
    if state.store.view(&id).map_err(store_error)?.closed.is_some() {
        return Err(store_error(StoreError::ViewClosed(id)));
    }
    let mut closed = Vec::new();
    for v in state.store.open_under(&id).map_err(store_error)? {
        let rollup = rollup(state, &v).unwrap_or_else(|e| Rollup { error: Some(e.message), ..Rollup::default() });
        let view = state.store.close_view(&v, rollup).map_err(store_error)?;
        announce(state, &view);
        closed.push(view);
    }
    ok(closed)
}

fn rollup(state: &State, id: &str) -> Result<Rollup, RpcError> {
    let (worktree, view) = resolve(state, id)?;
    let engine = engine_for(state, &worktree)?;
    let _permit = crate::machine::hold();
    let req = Request { budget: Some(0), page: 1, ..Request::default() };
    let out = engine.run(&req, Some(&view)).map_err(|e| rpc_error(ENGINE_ERROR, e))?;
    let marks = state.store.marks(&format!("view:{id}")).map_err(store_error)?;
    let deferred = marks.into_iter().filter(|(_, m)| m.mark == Mark::Deferred).map(|(k, _)| k).collect();
    Ok(Rollup { deferred, ..Rollup::of(&out.selection) })
}

fn announce(state: &State, view: &View) {
    let notice = Notice::ViewClosed(Box::new(ViewClosed { seq: 0, missed: 0, view: view.clone() }));
    state.subscribers.publish(&state.store, notice, 0);
}

/// Closes the open views of ended sessions without a check; their roll-up says why.
pub(crate) fn abandon(state: &State, sessions: &[String]) {
    let Ok(owned) = state.store.session_views(sessions) else { return };
    for id in owned {
        for v in state.store.open_under(&id).unwrap_or_default() {
            let rollup = Rollup { error: Some("its session ended".into()), ..Rollup::default() };
            match state.store.close_view(&v, rollup) {
                Ok(view) => announce(state, &view),
                Err(e) => eprintln!("archagent: could not close view {v}: {e}"),
            }
        }
    }
}
