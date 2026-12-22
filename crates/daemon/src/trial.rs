//! The trial merge between sessions (ADR 18): a file that sessions in two worktrees changed must still merge.

use std::collections::{BTreeMap, BTreeSet};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use archagent_core::claims::files;
use archagent_core::clash::{Clash, Hunk};
use archagent_engine::Engine;
use archagent_snapshot::{Repo, SnapshotError, Trial};
use archagent_store::Session;

use crate::claims::lineage;
use crate::lock;
use crate::protocol::{ENGINE_ERROR, RpcError};
use crate::rpc::{engine_for, rpc_error, store_error};
use crate::state::State;

fn git(e: SnapshotError) -> RpcError {
    rpc_error(ENGINE_ERROR, e)
}

/// Another worktree, and the sessions that work in it.
struct Other {
    repo: Repo,
    trial: Trial,
    sessions: Vec<Session>,
}

struct Others<'a> {
    state: &'a State,
    engine: Arc<Engine>,
    list: Vec<Other>,
}

impl<'a> Others<'a> {
    /// The worktrees but `root` where other live sessions work. A session, its ancestors and its subagents are one.
    fn open(state: &'a State, session: &str, root: &Path) -> Result<Self, RpcError> {
        let engine = engine_for(state, root)?;
        let root = &engine.repo.root;
        let mine = lineage(state, session)?;
        let mut found: BTreeMap<PathBuf, Vec<Session>> = BTreeMap::new();
        for s in state.store.sessions(false).map_err(store_error)? {
            if mine.contains(&s.id) || lineage(state, &s.id)?.contains(session) {
                continue;
            }
            let places: BTreeSet<&PathBuf> = s.worktrees.keys().chain([&s.worktree]).collect();
            for w in places.into_iter().filter(|w| *w != root && w.is_dir()) {
                found.entry(w.clone()).or_default().push(s.clone());
            }
        }
        let mut list = Vec::new();
        for (root, sessions) in found {
            let repo = Repo { root, target: engine.repo.target.clone() };
            match engine.repo.trial(&repo) {
                Ok(Some(trial)) => list.push(Other { repo, trial, sessions }),
                Ok(None) => {}
                Err(e) => eprintln!("archagent daemon: no trial merge with {}: {e}", repo.root.display()),
            }
        }
        Ok(Self { state, engine, list })
    }

    /// Where `text` for `path` does not merge with what another session made of it.
    fn clashes(&self, path: &str, text: &[u8]) -> Result<Vec<Clash>, RpcError> {
        let mut out = Vec::new();
        for other in &self.list {
            let Some(hunks) = other.trial.clash(path, text).map_err(git)? else { continue };
            if let Some(s) = self.author(other, path)? {
                let (session, worktree) = (s.id.clone(), other.repo.root.clone());
                let title = crate::peer::name(self.state, &s.id);
                out.push(Clash { path: path.into(), session, title, worktree, hunks });
            }
        }
        Ok(out)
    }

    /// The session whose change of `path` is in that worktree, one that claims it first. None when the file is as it
    /// was when each of them began.
    fn author<'o>(&self, other: &'o Other, path: &str) -> Result<Option<&'o Session>, RpcError> {
        let config = &self.engine.policy.config;
        let claims = self.state.store.claims(false).map_err(store_error)?;
        let holds = |s: &Session| {
            let mut own = claims.iter().filter(|c| c.session == s.id && c.worktree == other.repo.root);
            own.any(|c| files(&c.scope, config, [path]).is_ok_and(|f| !f.is_empty()))
        };
        let (holders, rest): (Vec<_>, Vec<_>) = other.sessions.iter().partition(|s| holds(s));
        for s in holders.into_iter().chain(rest) {
            if other.repo.differs(s.start_commit.as_deref(), path).map_err(git)? {
                return Ok(Some(s));
            }
        }
        Ok(None)
    }
}

/// Runs in the pool: the clashes that `text` for `path` adds. One that the file has already does not count, so that
/// it can be resolved in steps.
pub(crate) fn edit(state: &State, session: &str, root: &Path, path: &str, text: &str) -> Result<Vec<Clash>, RpcError> {
    let others = Others::open(state, session, root)?;
    let _permit = crate::machine::hold();
    let mut found = others.clashes(path, text.as_bytes())?;
    if found.is_empty() {
        return Ok(found);
    }
    let before = std::fs::read(root.join(path)).ok().map(|b| others.clashes(path, &b)).transpose()?;
    let before = before.unwrap_or_default();
    found.retain_mut(|c| {
        let Some(old) = before.iter().find(|b| b.worktree == c.worktree) else { return true };
        // Git joins clashes a few lines apart, so one that is left can be a part of one from before.
        let known = |h: &Hunk, o: &Hunk| o.theirs == h.theirs || !h.theirs.is_empty() && o.theirs.contains(&h.theirs);
        c.hunks.retain(|h| !old.hunks.iter().any(|o| known(h, o)));
        !c.hunks.is_empty()
    });
    Ok(found)
}

fn digest(c: &Clash) -> u64 {
    let mut h = DefaultHasher::new();
    (&c.path, &c.worktree, &c.hunks).hash(&mut h);
    h.finish()
}

/// Runs in the pool: the clashes of every file the session's work changed in `root`, without those sent before.
pub(crate) fn turn_end(state: &State, session: &str, root: &Path) -> Result<Vec<Clash>, RpcError> {
    let others = Others::open(state, session, root)?;
    if others.list.is_empty() {
        return Ok(vec![]);
    }
    let start = state.store.session(session).map_err(store_error)?.start_commit;
    let repo = &others.engine.repo;
    let _permit = crate::machine::hold();
    let Some(since) = repo.base_since(start.as_deref()).map_err(git)? else { return Ok(vec![]) };
    let mut found = Vec::new();
    for path in repo.changed(&since).map_err(git)? {
        let file = repo.root.join(&path);
        if file.symlink_metadata().is_ok_and(|m| m.is_file())
            && let Ok(text) = std::fs::read(&file)
        {
            found.extend(others.clashes(&path, &text)?);
        }
    }
    let now = found.iter().map(digest).collect();
    let before = lock(&state.clashes).insert((session.into(), repo.root.clone()), now).unwrap_or_default();
    found.retain(|c| !before.contains(&digest(c)));
    Ok(found)
}
