//! `findings.*` methods: deliver the next findings once per recipient, and ack or defer them (ADR 13).

use archagent_core::delivery;
use archagent_core::inbox::{Mark, Marked, fingerprint, pending, recipient};
use archagent_engine::{CheckOutput, Prepared, Request};
use serde_json::Value;

use crate::protocol::{ENGINE_ERROR, FindingsParams, INVALID_PARAMS, METHOD_NOT_FOUND, MarkParams, RpcError};
use crate::rpc::{engine_for, ok, params, rpc_error, store_error};
use crate::state::State;

/// The recipient key, after checking that its view or session exists.
fn to(state: &State, view: Option<&str>, session: Option<&str>) -> Result<String, RpcError> {
    match (view, session) {
        (Some(v), _) => state.store.view(v).map(|_| ()),
        (None, Some(s)) => state.store.session(s).map(|_| ()),
        (None, None) => return Err(rpc_error(INVALID_PARAMS, "findings go to a view or a session; give one")),
    }
    .map_err(store_error)?;
    Ok(recipient(view, session).unwrap_or_default())
}

/// Runs in the pool: checks, leaves out what the recipient was sent, and marks this page sent.
pub(crate) fn next(state: &State, p: Value) -> Result<Value, RpcError> {
    let p: FindingsParams = params(p)?;
    let to = to(state, p.view.as_deref(), p.session.as_deref())?;
    let (dir, view) = match &p.view {
        Some(id) => crate::views::resolve(state, id).map(|(w, v)| (w, Some(v)))?,
        None => (p.dir.clone(), None),
    };
    let engine = engine_for(state, &dir)?;
    let _permit = crate::machine::hold();
    let req = Request { range: p.range, extent: p.extent, budget: p.budget, page: 1, accept: vec![] };
    let Prepared { report, extent, budget } =
        engine.prepare(&req, view.as_ref()).map_err(|e| rpc_error(ENGINE_ERROR, e))?;
    let marks = state.store.marks(&to).map_err(store_error)?;
    let (unsent, changed) = pending(&report.compared, &marks);
    let full = report.select(extent, 0, 1);
    let mut selection = delivery::select(&unsent, extent, &report.touched, budget, 1);
    (selection.summary, selection.fails) = (full.summary, full.fails);

    let sent: Vec<&_> = selection.groups.iter().flat_map(|g| &g.findings).collect();
    let mut write: Vec<(String, Marked)> = sent
        .iter()
        .map(|c| (c.finding.key.clone(), Marked::new(Mark::Delivered, Some(fingerprint(c)), None)))
        .collect();
    for c in &report.compared {
        if let Some(m) = marks.get(&c.finding.key).filter(|m| m.fingerprint.is_none()) {
            write.push((c.finding.key.clone(), Marked { fingerprint: Some(fingerprint(c)), ..m.clone() }));
        }
    }
    state.store.mark(&to, &write).map_err(store_error)?;
    let redelivered = changed.into_iter().filter(|k| sent.iter().any(|c| &c.finding.key == k)).collect();
    let caller = crate::claims::caller(state, p.session.as_deref(), p.view.as_deref());
    let claimed = crate::claims::notices(state, caller.as_deref(), &engine, &report, view.as_ref())?;
    let (original, changed, mut notices) = (report.original, report.changed, report.notices);
    notices.extend(claimed);
    ok(CheckOutput { original, changed, extent, selection, notices, redelivered })
}

pub(crate) fn handle(state: &State, method: &str, p: Value) -> Result<Value, RpcError> {
    let mark = match method {
        "findings.ack" => Mark::Acked,
        "findings.defer" => Mark::Deferred,
        _ => return Err(rpc_error(METHOD_NOT_FOUND, format!("unknown method {method}"))),
    };
    let p: MarkParams = params(p)?;
    if p.keys.is_empty() {
        return Err(rpc_error(INVALID_PARAMS, "no finding keys"));
    }
    let to = to(state, p.view.as_deref(), p.session.as_deref())?;
    let known = state.store.marks(&to).map_err(store_error)?;
    let marks: Vec<(String, Marked)> = p
        .keys
        .iter()
        .map(|k| (k.clone(), Marked::new(mark, known.get(k).and_then(|m| m.fingerprint.clone()), p.reason.clone())))
        .collect();
    state.store.mark(&to, &marks).map_err(store_error)?;
    ok(marks.len())
}
