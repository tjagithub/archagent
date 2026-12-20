//! `findings.*` methods: deliver the next findings once per recipient, and ack or defer them (ADR 13).

use std::path::Path;

use archagent_core::config::FILE_NAME;
use archagent_core::inbox::{Mark, Marked, fingerprint, pending, recipient};
use archagent_core::{Compared, delivery};
use archagent_engine::{Agreed, CheckOutput, Hidden, Notice, Prepared, Request};
use serde_json::Value;

use crate::protocol::{ENGINE_ERROR, FindingsParams, INVALID_PARAMS, METHOD_NOT_FOUND, MarkParams, RpcError};
use crate::rpc::{engine_for, ok, params, rpc_error, store_error, worktree};
use crate::state::State;

/// Keeps the marks of `findings.hidden` apart: the same finding can also be sent under the worktree's rules.
const AGREED: &str = "agreed:";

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

/// The commit the recipient session began at.
fn start(state: &State, p: &FindingsParams) -> Option<String> {
    state.store.session(p.session.as_deref()?).ok()?.start_commit
}

/// Runs in the pool: `dir` joins the worktrees of the session. What is open there already is marked sent, so the end of
/// a turn does not hold it against the agent. Returns how many of those findings must pass.
pub(crate) fn enter(state: &State, session: &str, dir: &Path) -> Result<usize, RpcError> {
    let dir = worktree(state, dir)?;
    if !state.store.enter(session, &dir).map_err(store_error)? {
        return Ok(0);
    }
    state.changed();
    let all = || FindingsParams {
        dir: dir.clone(),
        budget: Some(0),
        session: Some(session.into()),
        turn_end: true,
        ..FindingsParams::default()
    };
    let hidden = hidden(state, all())?.map_or(0, |h| h.out.failing());
    let ruled = dir.join(FILE_NAME).exists();
    Ok(hidden + if ruled { next(state, all())?.failing() } else { 0 })
}

/// Runs in the pool: checks, leaves out what the recipient was sent, and marks this page sent.
pub(crate) fn next(state: &State, p: FindingsParams) -> Result<CheckOutput, RpcError> {
    let to = to(state, p.view.as_deref(), p.session.as_deref())?;
    let (dir, view) = match &p.view {
        Some(id) => crate::views::resolve(state, id).map(|(w, v)| (w, Some(v)))?,
        None => (p.dir.clone(), None),
    };
    let engine = engine_for(state, &dir)?;
    let _permit = crate::machine::hold();
    let range = match start(state, &p) {
        Some(s) if view.is_none() && p.range.is_empty() => engine.since(&s).map_err(|e| rpc_error(ENGINE_ERROR, e))?,
        _ => p.range.clone(),
    };
    let req = Request { range, extent: p.extent, budget: p.budget, page: 1, accept: vec![] };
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
    let open = report.compared.iter().filter(|c| {
        c.is_regression()
            && c.accepted.is_empty()
            && c.finding.level.delivers()
            && marks.get(&c.finding.key).is_some_and(|m| m.mark == Mark::Delivered)
            && !sent.iter().any(|s| s.finding.key == c.finding.key)
    });
    let open = open.cloned().collect();
    let redelivered = changed.into_iter().filter(|k| sent.iter().any(|c| &c.finding.key == k)).collect();
    let caller = crate::claims::caller(state, p.session.as_deref(), p.view.as_deref());
    let claimed = crate::claims::notices(state, caller.as_deref(), &engine, &report, view.as_ref())?;
    let repeat = match &p.session {
        Some(s) if p.turn_end => {
            !state.store.turn_ended(s, &worktree(state, &dir)?, &report.work()).map_err(store_error)?
        }
        _ => false,
    };
    let files = report.touched.len();
    let (original, changed, mut notices) = (report.original, report.changed, report.notices);
    notices.extend(claimed);
    Ok(CheckOutput { original, changed, extent, selection, files, notices, redelivered, repeat, open })
}

/// Runs in the pool: what a changed `archagent.toml` hides and the recipient was not sent. Marks it sent.
/// None when the rules are those that the work began from.
pub(crate) fn hidden(state: &State, p: FindingsParams) -> Result<Option<Hidden>, RpcError> {
    let to = to(state, p.view.as_deref(), p.session.as_deref())?;
    let _permit = crate::machine::hold();
    let engine_error = |e| rpc_error(ENGINE_ERROR, e);
    let start = start(state, &p);
    let Some(agreed) = Agreed::open(&p.dir, state.cache.clone(), start.as_deref()).map_err(engine_error)? else {
        return Ok(None);
    };
    let Prepared { mut report, extent, budget } = agreed.hidden().map_err(engine_error)?;
    let mut marks = state.store.marks(&to).map_err(store_error)?;
    marks = marks.into_iter().filter_map(|(k, m)| Some((k.strip_prefix(AGREED)?.to_string(), m))).collect();
    let all = report.select(extent, 0, 1);
    report.compared = pending(&report.compared, &marks).0;
    let mut out = report.output(extent, p.budget.unwrap_or(budget), 1);
    (out.selection.summary, out.selection.fails) = (all.summary, all.fails);

    let sent = out.selection.groups.iter().flat_map(|g| &g.findings);
    let mark = |c: &Compared| Marked::new(Mark::Delivered, Some(fingerprint(c)), None);
    let write: Vec<(String, Marked)> = sent.map(|c| (format!("{AGREED}{}", c.finding.key), mark(c))).collect();
    state.store.mark(&to, &write).map_err(store_error)?;
    Ok(Some(Hidden { old: agreed.old, new: agreed.new, out }))
}

/// Leaves out the claim notices the session was told at an earlier turn end, and marks the rest told.
pub(crate) fn untold(state: &State, session: &str, notices: &mut Vec<Notice>) -> Result<(), RpcError> {
    let to = to(state, None, Some(session))?;
    let marks = state.store.marks(&to).map_err(store_error)?;
    let mut write = Vec::new();
    notices.retain(|n| {
        let key = format!("notice:{}", n.message);
        let new = n.module != "claim" || !marks.contains_key(&key);
        if new && n.module == "claim" {
            write.push((key, Marked::new(Mark::Delivered, None, None)));
        }
        new
    });
    state.store.mark(&to, &write).map_err(store_error)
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
