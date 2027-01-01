//! `findings next|ack|defer`: delivery through the daemon, once per view or session (ADR 13).

use std::path::Path;
use std::process::ExitCode;

use archagent_daemon::Client;
use archagent_daemon::protocol::{FindingsParams, MarkParams};
use archagent_engine::CheckOutput;

use crate::verbs::{FindingsVerb, Recipient};
use crate::views::agent_session;
use crate::{print, render};

/// The view, else the session; the calling agent's session when neither is set.
fn recipient(dir: &Path, client: &mut Client, to: Recipient) -> anyhow::Result<(Option<String>, Option<String>)> {
    let (view, session) = (to.view.filter(|v| !v.is_empty()), to.session.filter(|s| !s.is_empty()));
    if view.is_none() && session.is_none() {
        let session = agent_session(dir, client)?;
        anyhow::ensure!(session.is_some(), "findings go to a view or a session: set --view or --session");
        return Ok((None, session));
    }
    Ok((view, session))
}

pub(crate) fn findings(dir: &Path, verb: FindingsVerb, json: bool) -> anyhow::Result<ExitCode> {
    let mut client = Client::ensure(dir, &std::env::current_exe()?)?;
    let (method, keys, reason, to) = match verb {
        FindingsVerb::Next { range, extent, budget, to } => {
            let (view, session) = recipient(dir, &mut client, to)?;
            let extent = extent.map(Into::into);
            let params = FindingsParams {
                dir: dir.to_path_buf(),
                range: range.clone(),
                extent,
                budget,
                view,
                session,
                turn_end: false,
            };
            let out: CheckOutput = client.call("findings.next", &params)?;
            print(json, &out, |o| {
                let mut text = render::check(o, &range, false);
                if !o.redelivered.is_empty() {
                    text += &format!("sent again, changed since: {}\n", o.redelivered.join(", "));
                }
                text
            })?;
            return Ok(if out.selection.fails { ExitCode::from(1) } else { ExitCode::SUCCESS });
        }
        FindingsVerb::Ack { keys, to } => ("ack", keys, None, to),
        FindingsVerb::Defer { keys, reason, to } => ("defer", keys, reason, to),
    };
    let (view, session) = recipient(dir, &mut client, to)?;
    let n: usize = client.call(&format!("findings.{method}"), &MarkParams { keys, view, session, reason })?;
    let verb = if method == "ack" { "acknowledged" } else { "deferred" };
    print(json, &n, |n| format!("{verb} {n}\n"))?;
    Ok(ExitCode::SUCCESS)
}
