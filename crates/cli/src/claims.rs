//! `claim acquire|release|list` through the daemon (ADR 7).

use std::path::Path;
use std::process::ExitCode;

use archagent_daemon::Client;
use archagent_daemon::protocol::{Claim, ClaimParams, Claimed, IdsParams, ListParams};

use crate::print;
use crate::verbs::ClaimVerb;
use crate::views::agent_session;

const SHOWN: usize = 5;

fn line(c: &Claim) -> String {
    let reason = c.reason.as_deref().map(|r| format!("  ({r})")).unwrap_or_default();
    let released = if c.released.is_some() { "  released" } else { "" };
    let ended = if c.ended { "  session ended" } else { "" };
    format!("{}  {}  session {}{reason}{released}{ended}\n", c.id, c.scope, c.session)
}

fn claimed(o: &Claimed, scope: &str) -> String {
    let mut out = match &o.claim {
        Some(c) if o.files == 0 => format!("claimed {} {scope}: no files yet, so no overlap is found\n", c.id),
        Some(c) => format!("claimed {} {scope}: {} file{}\n", c.id, o.files, if o.files == 1 { "" } else { "s" }),
        None => format!("not claimed: {scope} overlaps another session's claim\n"),
    };
    for c in &o.conflicts {
        let more = c.files.len().saturating_sub(SHOWN);
        let more = if more > 0 { format!(" and {more} more") } else { String::new() };
        let shown = c.files.iter().take(SHOWN).cloned().collect::<Vec<_>>().join(", ");
        out += &format!("  {} {} (session {}): {shown}{more}\n", c.claim.id, c.claim.scope, c.claim.session);
    }
    out
}

pub(crate) fn claim(dir: &Path, verb: ClaimVerb, json: bool) -> anyhow::Result<ExitCode> {
    let mut client = Client::ensure(dir, &std::env::current_exe()?)?;
    match verb {
        ClaimVerb::Acquire { scope, reason, force, session } => {
            let session = match session.filter(|s| !s.is_empty()) {
                Some(s) => Some(s),
                None => agent_session(dir, &mut client)?,
            };
            anyhow::ensure!(session.is_some(), "a claim belongs to a session: set --session or ARCHAGENT_SESSION");
            let params = ClaimParams { dir: dir.to_path_buf(), session, scope: scope.clone(), reason, force };
            let out: Claimed = client.call("claim.acquire", &params)?;
            print(json, &out, |o| claimed(o, &scope))?;
            Ok(if out.claim.is_some() { ExitCode::SUCCESS } else { ExitCode::from(1) })
        }
        ClaimVerb::Release { ids } => {
            let out: Vec<Claim> = client.call("claim.release", &IdsParams { ids })?;
            print(json, &out, |o| o.iter().map(|c| format!("released {}\n", c.id)).collect())?;
            Ok(ExitCode::SUCCESS)
        }
        ClaimVerb::List { all } => {
            let out: Vec<Claim> = client.call("claim.list", &ListParams { all })?;
            print(json, &out, |o| if o.is_empty() { "no claims\n".into() } else { o.iter().map(line).collect() })?;
            Ok(ExitCode::SUCCESS)
        }
    }
}

#[cfg(test)]
mod tests;
