//! `hook claude`: one entry for Claude Code's hooks. It hands the event to the daemon of the worktree it concerns
//! and prints the answer. Without a daemon the same answer is made here, in-process (`archagent_hook`).

use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::Arc;

use anyhow::Context;
use archagent_core::Compared;
use archagent_daemon::protocol::HookParams;
use archagent_daemon::{Client, ClientError};
use archagent_engine::{CheckOutput, Engine, Hidden};
use archagent_hook::{Port, route, ruled_at_base, rules};
use serde_json::Value;

use crate::connect_as;

/// Exit 2 would block the agent, so an error of archagent itself exits 1: Claude Code shows it and goes on.
pub(crate) fn claude(no_daemon: bool) -> ExitCode {
    match answer(no_daemon) {
        Ok(out) => {
            out.iter().for_each(|v| println!("{v}"));
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("archagent: {e:#}");
            ExitCode::from(1)
        }
    }
}

/// A worktree without rules, here or on the base branch, starts no daemon; one that already runs still answers.
fn wanted(root: &Path) -> bool {
    rules(root).is_some() || Client::for_dir(root).is_ok() || ruled_at_base(root)
}

fn answer(no_daemon: bool) -> anyhow::Result<Option<Value>> {
    let event: Value = serde_json::from_reader(std::io::stdin()).context("stdin is not a Claude Code hook event")?;
    let Some(root) = route(&event) else { return Ok(None) };
    if !no_daemon && wanted(&root) {
        let ask = |(mut client, session): (Client, Option<String>)| {
            client.call("hook.claude", &HookParams { dir: root.clone(), session, event: event.clone() })
        };
        match connect_as(&root).and_then(ask) {
            Ok(answer) => return Ok(answer),
            Err(ClientError::Rpc { message, .. }) => anyhow::bail!(message),
            // A daemon may still be starting; a second engine here would only add load.
            Err(e @ (ClientError::StartTimeout(..) | ClientError::LowMemory(_))) => return Err(e.into()),
            Err(e) => eprintln!("archagent: daemon unavailable ({e}); running in-process"),
        }
    }
    archagent_hook::answer(&event, &mut Local)
}

/// No daemon records sessions or what they were sent, so only the first stop of a turn has a check.
struct Local;

impl Port for Local {
    fn remembers(&self) -> bool {
        false
    }

    fn engine(&mut self, root: &Path) -> anyhow::Result<Arc<Engine>> {
        Ok(Arc::new(Engine::open(root)?))
    }

    fn enter(&mut self, _: &Path) -> anyhow::Result<usize> {
        Ok(0)
    }

    fn check_edit(&mut self, root: &Path, path: &str, text: &str) -> anyhow::Result<Vec<Compared>> {
        Ok(Engine::open(root)?.check_edit(path, text)?)
    }

    fn worktrees(&mut self, _: &Path) -> anyhow::Result<Vec<PathBuf>> {
        Ok(vec![])
    }

    fn next(&mut self, root: &Path, again: bool) -> anyhow::Result<Option<CheckOutput>> {
        if again {
            return Ok(None);
        }
        let engine = Engine::open(root)?;
        let _permit = archagent_daemon::machine::hold();
        archagent_hook::run(&engine).map(Some)
    }

    fn hidden(&mut self, root: &Path, again: bool) -> anyhow::Result<Option<Hidden>> {
        if again {
            return Ok(None);
        }
        let _permit = archagent_daemon::machine::hold();
        archagent_hook::hidden_at_base(root)
    }
}
