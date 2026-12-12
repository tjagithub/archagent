//! Claims an edit meets (ADR 18). The first edit in a context claims it; an edit in another session's claim is
//! asked about or refused. When the asked edit was written, the user allowed it, and both sessions share the scope.

use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::Path;

use archagent_core::claims::{Holder, Joined, files};
use archagent_core::config::OnConflict;
use archagent_core::contexts::Contexts;
use archagent_snapshot::Spec;
use archagent_store::NewClaim;

use crate::claims::{lineage, others};
use crate::lock;
use crate::protocol::{ENGINE_ERROR, RpcError};
use crate::rpc::{engine_for, rpc_error, store_error};
use crate::state::{Asked, State};

fn digest(bytes: &[u8]) -> u64 {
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

/// Runs in the pool: other sessions' claims that cover `path`, which would get `text`. With none, and no claim
/// of the session or shared with it there, the session claims the path's context.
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
    let covers = |scope: &str| files(scope, config, paths.iter().copied()).is_ok_and(|f| f.contains(path));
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
            let file = root.join(path);
            let mut asked = lock(&state.asked);
            for h in &holders {
                let ask = Asked { before: hash(&file), after: digest(text.as_bytes()), file: file.clone() };
                asked.insert((session.into(), h.claim.clone()), ask);
            }
        }
        return Ok(holders);
    }
    let live = state.store.claims(false).map_err(store_error)?;
    if live.iter().any(|c| !others.iter().any(|o| o.id == c.id) && covers(&c.scope)) {
        return Ok(vec![]);
    }
    let contexts = Contexts::new(paths.iter().copied(), &config.contexts).map_err(|e| rpc_error(ENGINE_ERROR, e))?;
    let Some(context) = contexts.of(path) else { return Ok(vec![]) };
    let (scope, reason) = (format!("context:{context}"), Some(format!("first edit: {path}")));
    let new = NewClaim { session: session.into(), worktree: engine.repo.root.clone(), scope, reason };
    state.store.claim(&new).map_err(store_error)?;
    state.changed();
    Ok(vec![])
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
