//! Claims an edit meets (ADR 18). An edit claims the symbols or lines it changes; one in another session's claim
//! is asked about or refused. When the asked edit was written, the user allowed it, and both sessions share the scope.

use std::cell::OnceCell;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::Path;

use archagent_core::claims::{Holder, Joined, file, files};
use archagent_core::config::OnConflict;
use archagent_core::facts::Symbol;
use archagent_core::lines;
use archagent_core::symbols::{self, Change};
use archagent_engine::is_source;
use archagent_snapshot::{Repo, Spec, line_changes, line_moves};
use archagent_store::{Claim, NewClaim};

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

/// A claim covers an edit of its file; one on a symbol or lines only when the changed lines fall inside them.
fn hits(repo: &Repo, claim: &Claim, old: &str, changes: &[Change], before: &dyn Fn() -> Vec<Symbol>) -> bool {
    if let Some((_, name)) = symbols::scope(&claim.scope) {
        return symbols::spans(&before(), name).into_iter().any(|s| changes.iter().any(|c| c.hits(s)));
    }
    if lines::scope(&claim.scope).is_none() {
        return true;
    }
    // Lines that cannot be placed count as the whole file.
    crate::placed::span(repo, claim, old).is_none_or(|held| changes.iter().any(|c| lines::hits(*c, held)))
}

/// Runs in the pool: other sessions' claims that cover `path`, which would get `text`. Without any, the session
/// claims what it changes and does not hold yet: symbols of source, lines of another committed file, else the file.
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
    let changes = line_changes(&old, text);
    let parsed = OnceCell::new();
    let before = || parsed.get_or_init(|| archagent_engine::facts(path, &old).symbols).clone();
    let covers = |c: &Claim| {
        files(&c.scope, config, paths.iter().copied()).is_ok_and(|f| f.contains(path))
            && hits(&engine.repo, c, &old, &changes, &before)
    };
    let others = others(state, Some(session))?;
    let mut holders = Vec::new();
    for c in others.iter().filter(|c| covers(c)) {
        let title = crate::peer::name(state, &c.session);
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
        if config.on_conflict().value == OnConflict::Ask {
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
    let mine: Vec<&Claim> = live.iter().filter(|c| !others.iter().any(|o| o.id == c.id)).collect();
    let whole = |c: &&Claim| symbols::scope(&c.scope).is_none() && lines::scope(&c.scope).is_none();
    if mine.iter().copied().filter(whole).any(covers) {
        return Ok(vec![]);
    }
    let edit =
        Edit { path, old: &old, text, changes: &changes, listed: is_source(path) && snap.files.contains_key(path) };
    let (scopes, blob) = wanted(&engine.repo, &edit, &mine)?;
    for scope in &scopes {
        let reason = Some(format!("first edit: {path}"));
        let (session, worktree) = (session.into(), engine.repo.root.clone());
        let new = NewClaim { session, worktree, scope: scope.clone(), blob: blob.clone(), reason };
        state.store.claim(&new).map_err(store_error)?;
    }
    if !scopes.is_empty() {
        state.changed();
    }
    Ok(vec![])
}

#[derive(Clone, Copy)]
struct Edit<'a> {
    path: &'a str,
    old: &'a str,
    text: &'a str,
    changes: &'a [Change],
    /// Among the source files of the snapshot.
    listed: bool,
}

/// The scopes an edit claims beyond those in `mine`, and the blob that `lines:` scopes count in.
fn wanted(repo: &Repo, edit: &Edit, mine: &[&Claim]) -> Result<(Vec<String>, Option<String>), RpcError> {
    let Edit { path, old, text, changes, listed } = *edit;
    let committed = if is_source(path) { Ok(None) } else { repo.committed(path) };
    if let Some((blob, base)) = committed.map_err(|e| rpc_error(ENGINE_ERROR, e))? {
        let here = |c: &&&Claim| lines::scope(&c.scope).is_some_and(|(p, _)| p == path);
        let held = |span| {
            let mut spans = mine.iter().filter(here).filter_map(|c| crate::placed::span(repo, c, old));
            spans.any(|h| lines::holds(h, span))
        };
        let moves = line_moves(&base, old);
        let free = changes.iter().filter(|c| !held(**c));
        let mut scopes: Vec<String> = free.map(|c| lines::claim(path, lines::back(*c, &moves))).collect();
        // Two changes inside lines the worktree already changed go back to the same committed lines.
        scopes.dedup();
        return Ok((scopes, Some(blob)));
    }
    if !listed {
        return Ok((vec![file(path)], None));
    }
    let (before, after) = (archagent_engine::facts(path, old).symbols, archagent_engine::facts(path, text).symbols);
    Ok((unheld(path, symbols::to_claim(&before, &after, changes), mine), None))
}

/// Scopes for the `names` in `path` that no symbol claim in `mine` covers.
fn unheld(path: &str, names: Vec<String>, mine: &[&Claim]) -> Vec<String> {
    let scopes = mine.iter().filter_map(|c| symbols::scope(&c.scope));
    let held: Vec<&str> = scopes.filter(|(p, _)| *p == path).map(|(_, name)| name).collect();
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
            let scope = claim.scope.clone();
            let title = crate::peer::name(state, &s.session).or_else(|| s.title.clone());
            out.push(Joined { claim: claim.id.clone(), scope, session: s.session.clone(), title });
        }
    }
    Ok(out)
}
