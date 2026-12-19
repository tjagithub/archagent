//! What a change that does not merge with another session's is answered (ADR 18).

use std::fmt::Write;

use archagent_core::clash::Clash;

use crate::claims::who;

/// Places shown per file, and lines per side of one.
const PLACES: usize = 3;
const LINES: usize = 12;

const WAYS: &str = "Ways on: make this change in other lines; or put the same lines here as the other session has; or \
                    agree with it who changes them (ListAgents finds it by its title, SendMessage asks it).\n";

/// One clash in one line.
pub(crate) fn line(c: &Clash) -> String {
    let other = who(&c.session, c.title.as_deref());
    format!("{} would not merge with the change of {other} in {}", c.path, c.worktree.display())
}

/// For the user of a refused edit, who alone decides that the other session is over.
pub(crate) fn for_user(c: &Clash) -> String {
    format!("{}. If that session is no longer needed: archagent session end {}", line(c), c.session)
}

pub(crate) fn refusal(clashes: &[Clash], path: &str) -> String {
    let mut text = format!("archagent refused this edit of {path}. Nothing was written.\n");
    clashes.iter().for_each(|c| places(&mut text, c));
    text + WAYS
}

/// For the agent at the end of a turn.
pub(crate) fn at_end(clashes: &[Clash]) -> String {
    let mut text = String::from("Changed files do not merge with another session's work:\n");
    clashes.iter().for_each(|c| places(&mut text, c));
    text + WAYS + "If neither is possible, name these files in the answer.\n"
}

fn places(text: &mut String, c: &Clash) {
    let _ = writeln!(text, "{}:", line(c));
    if c.hunks.is_empty() {
        text.push_str("  git does not merge this file by lines\n");
    }
    for h in c.hunks.iter().take(PLACES) {
        side(text, "here", &h.ours);
        side(text, "there", &h.theirs);
    }
    if let more @ 1.. = c.hunks.len().saturating_sub(PLACES) {
        let _ = writeln!(text, "  and {more} more");
    }
}

fn side(text: &mut String, name: &str, lines: &str) {
    if lines.is_empty() {
        let _ = writeln!(text, "  {name}: these lines are removed");
        return;
    }
    let _ = writeln!(text, "  {name}:");
    for l in lines.lines().take(LINES) {
        let _ = writeln!(text, "    {}", l.trim_end());
    }
    if let more @ 1.. = lines.lines().count().saturating_sub(LINES) {
        let _ = writeln!(text, "    ({more} more lines)");
    }
}

#[cfg(test)]
mod tests;
