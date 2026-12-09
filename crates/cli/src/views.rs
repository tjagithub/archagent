//! `view open|close|tree`: runtime views through the daemon (ADR 12).

use std::fmt::Write;
use std::path::Path;
use std::process::ExitCode;

use archagent_core::runtime::{Rollup, ViewSettings};
use archagent_daemon::Client;
use archagent_daemon::agent::Agent;
use archagent_daemon::protocol::{ListParams, Session, View, ViewIdParams, ViewOpenParams};

use crate::verbs::{OpenArgs, ViewVerb};
use crate::{print, register_params, render};

pub(crate) fn view(dir: &Path, verb: ViewVerb, json: bool) -> anyhow::Result<ExitCode> {
    let mut client = Client::ensure(dir, &std::env::current_exe()?)?;
    match verb {
        ViewVerb::Open(args) => {
            let params = open_params(dir, &mut client, args)?;
            let v: View = client.call("view.open", &params)?;
            print(json, &v, |v| {
                format!(
                    "{}
",
                    v.id
                )
            })?;
        }
        ViewVerb::Close { id } => {
            let closed: Vec<View> = client.call("view.close", &ViewIdParams { id })?;
            print(json, &closed, |c| c.iter().map(closed_line).collect())?;
            return Ok(if closed.last().and_then(|v| v.rollup.as_ref()).is_some_and(|r| r.fails) {
                ExitCode::from(1)
            } else {
                ExitCode::SUCCESS
            });
        }
        ViewVerb::Tree { all } => {
            let list: Vec<View> = client.call("view.list", &ListParams { all })?;
            print(json, &list, |l| tree(l))?;
        }
        ViewVerb::Show { .. } => unreachable!("view show runs in main"),
    }
    Ok(ExitCode::SUCCESS)
}

/// The calling agent's session, registered if needed; none outside an agent.
pub(crate) fn agent_session(dir: &Path, client: &mut Client) -> anyhow::Result<Option<String>> {
    let Some(agent) = Agent::from_env() else { return Ok(None) };
    let s: Session = client.call("session.register", &register_params(dir, Some(&agent), None, None, None))?;
    Ok(Some(s.id))
}

/// A top-level view belongs to the calling agent's session, so it closes when the agent ends.
fn open_params(dir: &Path, client: &mut Client, a: OpenArgs) -> anyhow::Result<ViewOpenParams> {
    let (mut session, parent) = (a.session.filter(|s| !s.is_empty()), a.parent.filter(|p| !p.is_empty()));
    if session.is_none() && parent.is_none() {
        session = agent_session(dir, client)?;
    }
    let settings = ViewSettings {
        name: a.name,
        paths: a.paths,
        base: a.base,
        extent: a.extent.map(Into::into),
        budget: a.budget,
        raise: a.raise.into_iter().collect(),
    };
    Ok(ViewOpenParams { dir: dir.to_path_buf(), parent, session, settings })
}

fn rollup(r: &Rollup) -> String {
    if let Some(e) = &r.error {
        return format!("not checked: {e}");
    }
    let modules: Vec<String> = r.modules.iter().map(|(m, n)| format!("{m} {n}")).collect();
    let fails = if r.fails { ", fails" } else { "" };
    let by = if modules.is_empty() { String::new() } else { format!(" ({})", modules.join(", ")) };
    format!("{}{fails}{by}", render::summary(&r.summary))
}

fn closed_line(v: &View) -> String {
    format!(
        "closed {}: {}
",
        v.id,
        v.rollup.as_ref().map(rollup).unwrap_or_default()
    )
}

fn line(v: &View) -> String {
    let s = &v.settings;
    let mut out = v.id.clone();
    if let Some(n) = &s.name {
        let _ = write!(out, " {n}");
    }
    if !s.paths.is_empty() {
        let _ = write!(out, " [{}]", s.paths.join(", "));
    }
    let raised: Vec<String> = s.raise.iter().map(|(m, l)| format!("{m}={}", l.as_str())).collect();
    if !raised.is_empty() {
        let _ = write!(out, " raise {}", raised.join(", "));
    }
    if let Some(session) = &v.session {
        let _ = write!(out, " session {session}");
    }
    if let Some(r) = &v.rollup {
        let _ = write!(out, " closed: {}", rollup(r));
    }
    out
}

fn tree(list: &[View]) -> String {
    fn walk(out: &mut String, list: &[View], v: &View, depth: usize) {
        let pad = "  ".repeat(depth);
        let _ = writeln!(out, "{pad}{}", line(v));
        for c in list.iter().filter(|c| c.parent.as_deref() == Some(v.id.as_str())) {
            walk(out, list, c, depth + 1);
        }
        for c in v.children.iter().filter(|c| !list.iter().any(|l| l.id == c.id)) {
            let _ = writeln!(out, "{pad}  {} closed: {}", c.id, rollup(&c.rollup));
        }
    }
    let mut out = String::new();
    let listed = |id: &Option<String>| id.as_ref().is_some_and(|p| list.iter().any(|v| &v.id == p));
    for root in list.iter().filter(|v| !listed(&v.parent)) {
        walk(&mut out, list, root, 0);
    }
    if out.is_empty() {
        "no views
"
        .into()
    } else {
        out
    }
}
