//! What an edit in another session's claim is answered (ADR 18), and what the claim's holder is told.

use std::fmt::Write;
use std::time::{SystemTime, UNIX_EPOCH};

use archagent_core::claims::{Holder, Joined};
use archagent_core::config::OnConflict;

pub(crate) fn who(session: &str, title: Option<&str>) -> String {
    title.map_or_else(|| format!("session {session}"), |t| format!("session {session} (\"{t}\")"))
}

fn ago(since: i64) -> String {
    let now = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs());
    let minutes = now.saturating_sub(u64::try_from(since).unwrap_or(0)) / 60;
    match minutes {
        0 => "under a minute".into(),
        m if m < 120 => format!("{m} min"),
        m => format!("{} h", m / 60),
    }
}

/// The decision on an edit of `path` in the claims of `holders`, and its reason.
pub(crate) fn conflict(holders: &[Holder], path: &str, on: OnConflict) -> (&'static str, String) {
    let mut text = String::new();
    for h in holders {
        let reason = h.reason.as_deref().map(|r| format!(", {r}")).unwrap_or_default();
        let (holder, since, place) = (who(&h.session, h.title.as_deref()), ago(h.since), h.worktree.display());
        let _ = writeln!(text, "{holder} claims {} ({}{reason}, for {since}) in {place}.", h.scope, h.claim);
    }
    match on {
        OnConflict::Ask => (
            "ask",
            format!(
                "archagent: {path} is in another session's claim.\n{text}\
             Allow, and both sessions share the scope from here on; the other session is told."
            ),
        ),
        OnConflict::Deny => (
            "deny",
            format!(
                "archagent refused this edit: {path} is in another session's claim. Nothing was written.\n{text}\
             Agree with that session first: ListAgents finds it by its title, SendMessage asks it. \
             It can release its claim (`archagent claim release <id>`), or the task can go on in other files.\n"
            ),
        ),
    }
}

/// What the holder is told about sessions the user let into its claims.
pub(crate) fn joined(list: &[Joined]) -> String {
    let mut text = String::new();
    for j in list {
        let other = who(&j.session, j.title.as_deref());
        let _ = writeln!(
            text,
            "archagent: the user let {other} edit in your claim {} ({}). \
             Your changes meet at merge; ListAgents and SendMessage reach it.",
            j.scope, j.claim
        );
    }
    text
}

#[cfg(test)]
mod tests;
