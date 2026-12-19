//! `claim.*` methods (ADR 7): sessions reserve a context, a layer, a path glob or a symbol. Checks add a notice when
//! the change touches what another session claims, or uses a symbol that it claims in another worktree.

use std::cell::OnceCell;
use std::collections::BTreeSet;

use archagent_core::claims::files;
use archagent_core::runtime::Resolved;
use archagent_core::symbols;
use archagent_engine::{Changes, Engine, Notice, Report};
use archagent_snapshot::Spec;
use archagent_store::{Claim, NewClaim};
use serde_json::Value;

use crate::protocol::{
    ClaimParams, Claimed, Conflict, ENGINE_ERROR, INVALID_PARAMS, IdsParams, ListParams, METHOD_NOT_FOUND, RpcError,
};
use crate::rpc::{engine_for, ok, params, rpc_error, store_error, worktree};
use crate::state::State;

/// The session and its ancestors.
pub(crate) fn lineage(state: &State, id: &str) -> Result<BTreeSet<String>, RpcError> {
    let mut out = BTreeSet::new();
    let mut next = Some(id.to_string());
    while let Some(id) = next.filter(|id| out.insert(id.clone())) {
        next = state.store.session(&id).map_err(store_error)?.parent;
    }
    Ok(out)
}

/// Live claims of other sessions, but for those shared with the caller. A session and its subagents share claims.
pub(crate) fn others(state: &State, session: Option<&str>) -> Result<Vec<Claim>, RpcError> {
    let claims = state.store.claims(false).map_err(store_error)?;
    let Some(session) = session else { return Ok(claims) };
    let mine = lineage(state, session)?;
    let mut out = Vec::new();
    for claim in claims {
        let shared = claim.shared.iter().any(|s| mine.contains(&s.session));
        if !shared && !mine.contains(&claim.session) && !lineage(state, &claim.session)?.contains(session) {
            out.push(claim);
        }
    }
    Ok(out)
}

/// The session a check runs for: the caller's if it exists, else the view's.
pub(crate) fn caller(state: &State, session: Option<&str>, view: Option<&str>) -> Option<String> {
    let known = session.filter(|s| state.store.session(s).is_ok()).map(str::to_string);
    known.or_else(|| state.store.view(view?).ok()?.session)
}

/// Files named in one notice.
const SHOWN: usize = 5;

/// One notice per claim of another session that the change touches or uses; it never fails a check.
/// Without a session, the claims made in this worktree count as the caller's own.
pub(crate) fn notices(
    state: &State,
    session: Option<&str>,
    engine: &Engine,
    report: &Report,
    view: Option<&Resolved>,
) -> Result<Vec<Notice>, RpcError> {
    let mut out = Vec::new();
    if !report.current || report.touched.is_empty() {
        return Ok(out);
    }
    let changes = OnceCell::new();
    for claim in others(state, session)? {
        let here = claim.worktree == engine.repo.root;
        if here && session.is_none() {
            continue;
        }
        let (verb, mut hit) = met(&claim, engine, report, &changes)?;
        hit.retain(|p| view.is_none_or(|v| v.contains(p)));
        if !hit.is_empty() {
            out.push(Notice { module: "claim".into(), message: message(&claim, verb, &hit, here) });
        }
    }
    Ok(out)
}

/// How the change meets a claim, and in which files. A symbol claim is met in the symbol's lines, else where new
/// lines use it. In one worktree both sessions see the same text, so a use there is no news.
fn met(
    claim: &Claim,
    engine: &Engine,
    report: &Report,
    changes: &OnceCell<Changes>,
) -> Result<(&'static str, Vec<String>), RpcError> {
    // Touched paths include deleted files, which the changed side no longer has.
    let paths = report.after.files.keys().chain(&report.touched).map(String::as_str);
    let covered = files(&claim.scope, &engine.policy.config, paths).unwrap_or_default();
    let hit = covered.intersection(&report.touched).cloned().collect();
    let Some((path, name)) = symbols::scope(&claim.scope) else { return Ok(("touches", hit)) };
    let changes = match changes.get() {
        Some(c) => c,
        None => {
            let read = engine.changes(report).map_err(|e| rpc_error(ENGINE_ERROR, e))?;
            changes.get_or_init(|| read)
        }
    };
    if changes.edits(path, name) {
        return Ok(("touches", hit));
    }
    let here = claim.worktree == engine.repo.root;
    let uses = if here { vec![] } else { changes.uses(path, name) };
    Ok(("uses it in", uses.into_iter().map(str::to_string).collect()))
}

fn message(claim: &Claim, verb: &str, hit: &[String], here: bool) -> String {
    let reason = claim.reason.as_deref().map(|r| format!(": {r}")).unwrap_or_default();
    let shown = hit.iter().take(SHOWN).map(String::as_str).collect::<Vec<_>>().join(", ");
    let more = match hit.len().saturating_sub(SHOWN) {
        0 => String::new(),
        n => format!(" and {n} more"),
    };
    let own = if here { "; it uses this worktree too, so the edit may be its own" } else { "" };
    let Claim { id, session, scope, .. } = claim;
    format!("session {session} claims {scope} ({id}{reason}), and this change {verb} {shown}{more}{own}")
}

/// Runs in the pool: resolves the scope on the worktree's files and compares it with other sessions' claims.
pub(crate) fn acquire(state: &State, p: Value) -> Result<Value, RpcError> {
    let p: ClaimParams = params(p)?;
    let session = p.session.filter(|s| !s.is_empty());
    let session = session.ok_or_else(|| rpc_error(INVALID_PARAMS, "a claim belongs to a session; give one"))?;
    let others = others(state, Some(&session))?;
    let worktree = worktree(state, &p.dir)?;
    let engine = engine_for(state, &worktree)?;
    let _permit = crate::machine::hold();
    let snap = engine.snapshot(&Spec::Worktree).map_err(|e| rpc_error(ENGINE_ERROR, e))?;
    let config = &engine.policy.config;
    let paths = || snap.files.keys().map(String::as_str);
    let covered = files(&p.scope, config, paths()).map_err(|e| rpc_error(INVALID_PARAMS, e))?;
    let target = symbols::scope(&p.scope);
    let parsed = OnceCell::new();
    let symbols_of = |path: &str| {
        let text = std::fs::read_to_string(worktree.join(path)).unwrap_or_default();
        parsed.get_or_init(|| archagent_engine::facts(path, &text).symbols).clone()
    };
    if let Some((path, name)) = target
        && symbols::spans(&symbols_of(path), name).is_empty()
    {
        return Err(rpc_error(INVALID_PARAMS, format!("no symbol {name} in {path}")));
    }

    let mut conflicts = Vec::new();
    for claim in others {
        let theirs = files(&claim.scope, config, paths()).unwrap_or_default();
        let shared: Vec<String> = covered.intersection(&theirs).cloned().collect();
        // Two symbols of one file overlap only when their lines do.
        if let (Some((path, mine)), Some((_, other))) = (target, symbols::scope(&claim.scope))
            && !shared.is_empty()
            && !symbols::overlap(&symbols_of(path), mine, other)
        {
            continue;
        }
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
    state.changed();
    ok(Claimed { claim, files: covered.len(), conflicts })
}

pub(crate) fn handle(state: &State, method: &str, p: Value) -> Result<Value, RpcError> {
    match method {
        "claim.release" => {
            let ids = params::<IdsParams>(p)?.ids;
            let released: Result<Vec<_>, _> = ids.iter().map(|id| state.store.release(id)).collect();
            state.changed();
            ok(released.map_err(store_error)?)
        }
        "claim.list" => ok(state.store.claims(params::<ListParams>(p)?.all).map_err(store_error)?),
        _ => Err(rpc_error(METHOD_NOT_FOUND, format!("unknown method {method}"))),
    }
}
