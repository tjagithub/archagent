//! `hook.claude`: answers a Claude Code hook event in the pool. What the answer says is made in `archagent_hook`;
//! this is its port to the daemon's sessions, marks and engines.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use anyhow::{Context, anyhow};
use archagent_core::Compared;
use archagent_core::claims::{Holder, Joined};
use archagent_core::clash::Clash;
use archagent_engine::{CheckOutput, Engine, Hidden};
use archagent_hook::Port;
use serde_json::Value;

use crate::protocol::{ENGINE_ERROR, EditParams, FindingsParams, HookParams, RpcError};
use crate::rpc::{engine_for, ok, params, rpc_error, store_error};
use crate::state::State;

pub(crate) fn claude(state: &State, p: Value) -> Result<Value, RpcError> {
    let HookParams { session, event, .. } = params(p)?;
    if let Some(s) = &session
        && let Err(e) = crate::conflicts::settle(state, s)
    {
        eprintln!("archagent daemon: {}", e.message);
    }
    let answer = archagent_hook::answer(&event, &mut Daemon { state, session });
    ok(answer.map_err(|e| rpc_error(ENGINE_ERROR, format!("{e:#}")))?)
}

/// Runs in the pool: what an edit would break. The session then works in that worktree too.
pub(crate) fn edit(state: &State, p: &EditParams) -> Result<Vec<Compared>, RpcError> {
    if let Some(Err(e)) = p.session.as_deref().map(|s| crate::findings::enter(state, s, &p.dir)) {
        eprintln!("archagent daemon: {}: {}", p.dir.display(), e.message);
    }
    let engine = engine_for(state, &p.dir)?;
    let _permit = crate::machine::hold();
    engine.check_edit(&p.path, &p.text).map_err(|e| rpc_error(ENGINE_ERROR, e))
}

struct Daemon<'a> {
    state: &'a State,
    session: Option<String>,
}

fn fail(e: RpcError) -> anyhow::Error {
    anyhow!(e.message)
}

impl Daemon<'_> {
    fn params(&self, root: &Path) -> FindingsParams {
        FindingsParams { dir: root.into(), session: self.session.clone(), turn_end: true, ..FindingsParams::default() }
    }

    /// What the session was not sent yet, marked sent; else the whole check, once per turn.
    fn unsent<T>(
        &self,
        again: bool,
        sent: impl FnOnce() -> Result<T, RpcError>,
        whole: impl FnOnce() -> anyhow::Result<Option<T>>,
    ) -> anyhow::Result<Option<T>> {
        if self.session.is_some() {
            match sent() {
                Ok(out) => return Ok(Some(out)),
                Err(e) => eprintln!("archagent daemon: {}; checking without the session", e.message),
            }
        }
        if again {
            return Ok(None);
        }
        let _permit = crate::machine::hold();
        whole()
    }
}

impl Port for Daemon<'_> {
    fn engine(&mut self, root: &Path) -> anyhow::Result<Arc<Engine>> {
        engine_for(self.state, root).map_err(fail)
    }

    fn enter(&mut self, root: &Path) -> anyhow::Result<usize> {
        let session = self.session.as_deref().context("no Claude Code session in the environment")?;
        crate::findings::enter(self.state, session, root).map_err(fail)
    }

    fn check_edit(&mut self, root: &Path, path: &str, text: &str) -> anyhow::Result<Vec<Compared>> {
        let p = EditParams { dir: root.into(), session: self.session.clone(), path: path.into(), text: text.into() };
        edit(self.state, &p).map_err(fail)
    }

    fn worktrees(&mut self, root: &Path) -> anyhow::Result<Vec<PathBuf>> {
        let Some(id) = &self.session else { return Ok(vec![]) };
        let session = self.state.store.session(id).map_err(|e| fail(store_error(e)))?;
        Ok(session.worktrees.into_keys().filter(|w| w != root && w.is_dir()).collect())
    }

    fn mark_elsewhere(&mut self, root: &Path) -> anyhow::Result<()> {
        let Some(session) = &self.session else { return Ok(()) };
        crate::elsewhere::mark(self.state, session, root).map_err(fail)
    }

    fn elsewhere(&mut self, root: &Path) -> anyhow::Result<Vec<PathBuf>> {
        let Some(session) = &self.session else { return Ok(vec![]) };
        crate::elsewhere::changed(self.state, session, root).map_err(fail)
    }

    fn next(&mut self, root: &Path, again: bool) -> anyhow::Result<Option<CheckOutput>> {
        let whole = || {
            let engine: Arc<Engine> = engine_for(self.state, root).map_err(fail)?;
            archagent_hook::run(&engine).map(Some)
        };
        let sent = || {
            let mut out = crate::findings::next(self.state, self.params(root))?;
            if let Some(s) = &self.session {
                crate::findings::untold(self.state, s, &mut out.notices)?;
            }
            Ok(out)
        };
        self.unsent(again, sent, whole)
    }

    fn hidden(&mut self, root: &Path, again: bool) -> anyhow::Result<Option<Hidden>> {
        let sent = || crate::findings::hidden(self.state, self.params(root));
        Ok(self.unsent(again, sent, || Ok(Some(archagent_hook::hidden_at_base(root)?)))?.flatten())
    }

    fn claim_edit(&mut self, root: &Path, path: &str, text: &str) -> anyhow::Result<Vec<Holder>> {
        let Some(session) = &self.session else { return Ok(vec![]) };
        crate::conflicts::edit(self.state, session, root, path, text).map_err(fail)
    }

    fn trial_edit(&mut self, root: &Path, path: &str, text: &str) -> anyhow::Result<Vec<Clash>> {
        let Some(session) = &self.session else { return Ok(vec![]) };
        crate::trial::edit(self.state, session, root, path, text).map_err(fail)
    }

    fn trial_turn(&mut self, root: &Path) -> anyhow::Result<Vec<Clash>> {
        let Some(session) = &self.session else { return Ok(vec![]) };
        crate::trial::turn_end(self.state, session, root).map_err(fail)
    }

    fn joined(&mut self) -> anyhow::Result<Vec<Joined>> {
        let Some(session) = &self.session else { return Ok(vec![]) };
        crate::conflicts::joined(self.state, session).map_err(fail)
    }

    fn leave(&mut self, id: &str) -> anyhow::Result<()> {
        let client = format!("claude:{id}");
        let found = self.state.store.client_session(&client).map_err(|e| fail(store_error(e)))?;
        let Some(open) = found.filter(|s| s.ended.is_none()) else { return Ok(()) };
        crate::sessions::end(self.state, &open.id).map_err(fail)?;
        Ok(())
    }

    fn titled(&mut self, title: &str) -> anyhow::Result<()> {
        let Some(session) = &self.session else { return Ok(()) };
        if self.state.store.title(session, title).map_err(|e| fail(store_error(e)))? {
            self.state.changed();
        }
        Ok(())
    }
}
