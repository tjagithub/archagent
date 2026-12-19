//! Claims an edit meets (ADR 18). An edit claims the symbols it changes; one in another session's claim is
//! asked about or refused. When the asked edit was written, the user allowed it, and both sessions share the scope.

use std::cell::OnceCell;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::Path;

use archagent_core::claims::{Holder, Joined, file, files};
use archagent_core::config::OnConflict;
use archagent_core::facts::Symbol;
use archagent_core::symbols::{self, Change};
use archagent_snapshot::Spec;
use archagent_store::NewClaim;

use crate::claims::{lineage, others};
use crate::lock;
use crate::protocol::{ENGINE_ERROR, RpcError};
use crate::rpc::{engine_for, rpc_error, store_error};
use crate::state::{Asked, State};

pub(crate) fn digest(bytes: &[u8]) -> u64 {
    let mut h = DefaultHasher::new();
    bytes.hash(&mut h);
    h.finish()
}

fn hash(file: &Path) -> Option<u64> {
    std::fs::read(file).ok().map(|b| digest(&b))
}

/// Shares each claim whose asked edit was written. An edit overwritten since is forgotten.
pub(crate) fn settle(state: &State, session: &str) -> Result<(), RpcError> {
    let allowed: Vec<String> = {
        let mut asked = lock(&state.asked);
        let mut allowed = Vec::new();
        asked.retain(|(s, claim), a| {
            let now = hash(&a.file);
            if s != session || now == a.before {
                return true;
            }
            if now == Some(a.after) {
                allowed.push(claim.clone());
            }
            false
        });
        allowed
    };
    if allowed.is_empty() {
        return Ok(());
    }
    let title = state.store.session(session).map_err(store_error)?.title;
    for claim in &allowed {
        state.store.share(claim, session, title.clone()).map_err(store_error)?;
    }
    state.changed();
    Ok(())
}

/// A claim covers an edit of its file; a symbol claim only when the changed lines fall inside the symbol.
fn hits(scope: &str, change: Option<Change>, before: &dyn Fn() -> Vec<Symbol>) -> bool {
    let Some((_, name)) = symbols::scope(scope) else { return true };
    change.is_some_and(|c| symbols::spans(&before(), name).into_iter().any(|s| c.hits(s)))
}

/// Runs in the pool: other sessions' claims that cover `path`, which would get `text`. Without any, the
/// session claims the symbols it changes and does not hold yet, or the whole file when it is new or not source.
pub(crate) fn edit(state: &State, session: &str, root: &Path, path: &str, text: &str) -> Result<Vec<Holder>, RpcError> {
    let engine = engine_for(state, root)?;
    let snap = {
        let _permit = crate::machine::hold();
        engine.snapshot(&Spec::Worktree).map_err(|e| rpc_error(ENGINE_ERROR, e))?
    };
    let ignored = || engine.repo.ignored(&[path].into()).map_or(true, |i| !i.is_empty());
    if !snap.files.contains_key(path) && ignored() {
        return Ok(vec![]);
    }
    let config = &engine.policy.config;
    let paths: Vec<&str> = snap.files.keys().map(String::as_str).chain([path]).collect();
    let old = std::fs::read_to_string(root.join(path)).unwrap_or_default();
    let change = symbols::change(&old, text);
    let parsed = OnceCell::new();
    let before = || parsed.get_or_init(|| archagent_engine::facts(path, &old).symbols).clone();
    let covers = |scope: &str| {
        files(scope, config, paths.iter().copied()).is_ok_and(|f| f.contains(path)) && hits(scope, change, &before)
    };
    let others = others(state, Some(session))?;
    let mut holders = Vec::new();
    for c in others.iter().filter(|c| covers(&c.scope)) {
        let title = state.store.session(&c.session).ok().and_then(|s| s.title);
        let (claim, scope, worktree) = (c.id.clone(), c.scope.clone(), c.worktree.clone());
        holders.push(Holder {
            claim,
            scope,
            session: c.session.clone(),
            title,
            worktree,
            since: c.at,
            reason: c.reason.clone(),
        });
    }
    if !holders.is_empty() {
        if config.claims.on_conflict == OnConflict::Ask {
            let target = root.join(path);
            let mut asked = lock(&state.asked);
            for h in &holders {
                let ask = Asked { before: hash(&target), after: digest(text.as_bytes()), file: target.clone() };
                asked.insert((session.into(), h.claim.clone()), ask);
            }
        }
        return Ok(holders);
    }
    let live = state.store.claims(false).map_err(store_error)?;
    let mine: Vec<&str> =
        live.iter().filter(|c| !others.iter().any(|o| o.id == c.id)).map(|c| c.scope.as_str()).collect();
    if mine.iter().any(|scope| symbols::scope(scope).is_none() && covers(scope)) {
        return Ok(vec![]);
    }
    let scopes = if snap.files.contains_key(path) {
        let after = archagent_engine::facts(path, text).symbols;
        let names = change.map(|c| symbols::to_claim(&before(), &after, c)).unwrap_or_default();
        unheld(path, names, &mine)
    } else {
        vec![file(path)]
    };
    for scope in &scopes {
        let reason = Some(format!("first edit: {path}"));
        let new =
            NewClaim { session: session.into(), worktree: engine.repo.root.clone(), scope: scope.clone(), reason };
        state.store.claim(&new).map_err(store_error)?;
    }
    if !scopes.is_empty() {
        state.changed();
    }
    Ok(vec![])
}

/// Scopes for the `names` in `path` that no symbol claim in `mine` covers.
fn unheld(path: &str, names: Vec<String>, mine: &[&str]) -> Vec<String> {
    let held: Vec<&str> =
        mine.iter().filter_map(|s| symbols::scope(s)).filter(|(p, _)| *p == path).map(|(_, name)| name).collect();
    let free = names.iter().filter(|n| !held.iter().any(|h| symbols::within(n, h)));
    free.map(|n| symbols::claim(path, n)).collect()
}

/// Sessions let into the claims of `session` that it was not told about; marked told.
pub(crate) fn joined(state: &State, session: &str) -> Result<Vec<Joined>, RpcError> {
    let mine = lineage(state, session)?;
    let mut out = Vec::new();
    for claim in state.store.claims(false).map_err(store_error)?.into_iter().filter(|c| mine.contains(&c.session)) {
        for s in claim.shared.iter().filter(|s| !s.told) {
            state.store.told(&claim.id, &s.session).map_err(store_error)?;
            let (scope, title) = (claim.scope.clone(), s.title.clone());
            out.push(Joined { claim: claim.id.clone(), scope, session: s.session.clone(), title });
        }
    }
    Ok(out)
}
