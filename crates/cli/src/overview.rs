//! `session watch`: the state of a session, whole after each change.

use std::fmt::Write as _;
use std::io::Write;
use std::path::Path;
use std::process::ExitCode;

use anyhow::anyhow;
use archagent_core::config::FILE_NAME;
use archagent_daemon::Client;
use archagent_daemon::protocol::{Change, Overview, Place};

use archagent_hook::{count, root, rules};

/// Nothing to watch: no rules and no daemon. Told apart from an error, so that a display stays silent.
const NOTHING: u8 = 3;

pub(crate) fn watch(dir: &Path, id: Option<String>, json: bool) -> anyhow::Result<ExitCode> {
    let ruled = root(dir).is_some_and(|r| rules(&r).is_some() || Client::for_dir(&r).is_ok());
    if !ruled {
        eprintln!("archagent: no {FILE_NAME} here, and no daemon runs for this repository");
        return Ok(ExitCode::from(NOTHING));
    }
    let (client, own) = crate::connect_as(dir)?;
    let id = id.or(own).ok_or_else(|| anyhow!("no session: give its ID, or set ARCHAGENT_SESSION"))?;
    let mut stdout = std::io::stdout();
    client.watch_session(&id, |now| {
        let text = if json { serde_json::to_string(&now).unwrap_or_default() + "\n" } else { text(&now) };
        stdout.write_all(text.as_bytes()).and_then(|()| stdout.flush()).is_ok()
    })?;
    Ok(ExitCode::SUCCESS)
}

fn text(now: &Overview) -> String {
    let mut out = String::new();
    for place in &now.worktrees {
        let _ = writeln!(out, "{}: {}", place.root.display(), state(place));
        for f in place.change.iter().flat_map(|c| &c.open) {
            let _ = writeln!(out, "  {}:{}  {}", f.path, f.line, f.message);
        }
    }
    for c in &now.claims {
        let _ = writeln!(out, "claim {} by {}: {}", c.id, c.session, c.scope);
    }
    out + "\n"
}

fn state(place: &Place) -> String {
    match place {
        Place { error: Some(e), .. } => format!("not checked: {e}"),
        Place { rules: None, .. } => format!("no {FILE_NAME}"),
        Place { change: None, .. } => "first check runs".into(),
        Place { change: Some(Change { files, enforce, warn, summary, .. }), .. } => format!(
            "{} changed, {enforce} must be fixed, {}, {} from before",
            count(*files, "source file"),
            count(*warn, "warning"),
            summary.unchanged
        ),
    }
}

#[cfg(test)]
mod tests;
