//! The end of a turn: every worktree the session works in is checked. Findings that must pass keep the agent working;
//! new warnings and claims it met are told to it once. The user gets a line per worktree whose files changed.

use std::fmt::Write;
use std::path::{Path, PathBuf};

use archagent_core::Compared;
use archagent_core::config::FILE_NAME;
use archagent_engine::{CheckOutput, Hidden};
use serde_json::{Value, json};

use crate::text::{count, finding, findings, wrong};
use crate::{Port, clash, root, rules};

/// The user's note names this many findings.
const LISTED: usize = 5;

/// One worktree to check at the end of a turn.
struct Place {
    root: PathBuf,
    /// Its directory, when it is not the one the session runs in.
    name: Option<String>,
    /// The turn went on only because this hook blocked its end.
    again: bool,
}

/// For the user, and for the agent.
#[derive(Default)]
struct Outcome {
    notes: Vec<String>,
    reasons: Vec<String>,
    /// Told to the agent once; nothing here must pass.
    advice: Vec<String>,
}

pub(crate) fn stop(cwd: &Path, again: bool, port: &mut dyn Port) -> Option<Value> {
    let root = root(cwd)?;
    let others = port.worktrees(&root);
    let session_root = root.clone();
    let mut out = Outcome::default();
    let mut places = vec![Place { root, name: None, again }];
    match others {
        Ok(dirs) => places.extend(dirs.into_iter().map(|root| {
            let name = root.file_name().map(|n| n.to_string_lossy().into_owned());
            Place { root, name, again }
        })),
        Err(e) => out.notes.push(format!("other worktrees were not checked: {e:#}")),
    }
    places.iter().for_each(|p| p.check(port, &mut out));
    if !again {
        elsewhere(port, &session_root, &mut out);
    }
    let mut answer = serde_json::Map::new();
    if !out.reasons.is_empty() {
        out.reasons.append(&mut out.advice);
        answer.extend([("decision".into(), json!("block")), ("reason".into(), json!(out.reasons.join("\n")))]);
    } else if !out.advice.is_empty() {
        let context = json!({ "hookEventName": "Stop", "additionalContext": out.advice.join("\n") });
        answer.insert("hookSpecificOutput".into(), context);
    }
    if !out.notes.is_empty() {
        answer.insert("systemMessage".into(), json!(format!("archagent: {}", out.notes.join("\n"))));
    }
    (!answer.is_empty()).then_some(Value::Object(answer))
}

/// Worktrees changed by no edit of the session, such as through the shell. Who made the change is not known, so
/// their new findings go to the user alone.
fn elsewhere(port: &mut dyn Port, root: &Path, out: &mut Outcome) {
    let dirs = port.elsewhere(root).unwrap_or_else(|e| {
        out.notes.push(format!("changes in other worktrees were not looked for: {e:#}"));
        vec![]
    });
    for dir in dirs.iter().filter(|d| rules(d).is_some()) {
        let name = dir.file_name().map_or_else(|| dir.to_string_lossy(), |n| n.to_string_lossy());
        match port.engine(dir).and_then(|e| crate::run(&e)) {
            Ok(found) => out.notes.extend(unattributed(&found, dir).map(|t| format!("{name}: {t}"))),
            Err(e) => out.notes.push(format!("{name}: the rules were not checked: {e:#}")),
        }
    }
}

/// The note on a worktree that changed outside the session's edits. None without new findings.
fn unattributed(out: &CheckOutput, dir: &Path) -> Option<String> {
    let found: Vec<&Compared> = out.selection.groups.iter().flat_map(|g| &g.findings).filter(open).collect();
    if found.is_empty() {
        return None;
    }
    let mut text = String::from("changed, though not by an edit of this session; not sent to the agent:");
    for c in found.iter().take(LISTED) {
        let _ = write!(text, "\n  {}:{}  {}", c.finding.path, c.finding.line, wrong(&c.finding));
    }
    if found.len() > LISTED || out.selection.remaining > 0 {
        let _ = write!(text, "\n  and more: archagent -C {} check run", dir.display());
    }
    Some(text)
}

impl Place {
    fn check(&self, port: &mut dyn Port, out: &mut Outcome) {
        match port.hidden(&self.root, self.again) {
            Ok(found) => found.iter().for_each(|h| self.changed_rules(h, out)),
            Err(e) => self.note(&format!("changes to {FILE_NAME} were not checked: {e:#}"), out),
        }
        if rules(&self.root).is_none() {
            return;
        }
        match port.next(&self.root, self.again) {
            Ok(None) => {}
            Ok(Some(found)) => {
                // Without marks a warning would be told at every turn end, so it goes to the user alone.
                let tells = port.remembers();
                if found.failing() > 0 {
                    self.reason(&next_reason(&found), out);
                } else if let Some(text) = advice(&found).filter(|_| tells) {
                    self.advise(&text, out);
                }
                result(&found, self.again, tells, &self.command()).iter().for_each(|n| self.note(n, out));
            }
            Err(e) => self.note(&format!("the rules were not checked: {e:#}"), out),
        }
        if !self.again {
            self.merges(port, out);
        }
    }

    /// Sent once, and not while the agent is held at the end already: the other session may have to move.
    fn merges(&self, port: &mut dyn Port, out: &mut Outcome) {
        match port.trial_turn(&self.root) {
            Ok(clashes) if clashes.is_empty() => {}
            Ok(clashes) => {
                self.reason(&clash::at_end(&clashes), out);
                clashes.iter().for_each(|c| self.note(&format!("{}, sent back to the agent", clash::line(c)), out));
            }
            Err(e) => self.note(&format!("the merge with other sessions was not tried: {e:#}"), out),
        }
    }

    fn note(&self, text: &str, out: &mut Outcome) {
        let name = self.name.as_ref().map(|n| format!("{n}: ")).unwrap_or_default();
        out.notes.push(format!("{name}{text}"));
    }

    fn reason(&self, text: &str, out: &mut Outcome) {
        out.reasons.push(self.placed(text));
    }

    fn advise(&self, text: &str, out: &mut Outcome) {
        out.advice.push(self.placed(text));
    }

    /// `text` for the agent, which must know the worktree when it is not the session's directory.
    fn placed(&self, text: &str) -> String {
        let place = self.name.as_ref().map(|_| format!("In the worktree {}:\n", self.root.display()));
        place.unwrap_or_default() + text
    }

    fn command(&self) -> String {
        match &self.name {
            Some(_) => format!("archagent -C {} check run", self.root.display()),
            None => "archagent check run".into(),
        }
    }

    fn changed_rules(&self, Hidden { old, new, out: found }: &Hidden, out: &mut Outcome) {
        let change = format!("{old} → {}", new.as_deref().unwrap_or("deleted"));
        let hides = found.selection.summary.new + found.selection.summary.worsened;
        let hides = if hides > 0 { format!(" and hides {hides} findings that must pass") } else { String::new() };
        self.note(&format!("{FILE_NAME} differs from the rules this work began with ({change}){hides}"), out);
        if found.failing() > 0 {
            self.reason(&hidden_reason(found, &change), out);
        }
    }
}

fn next_reason(out: &CheckOutput) -> String {
    format!(
        "{}\nThe findings marked enforce must pass before this work is done. The fix belongs in the code, not in \
         {FILE_NAME}. A finding that this work did not cause is for the user to decide: name it in the answer.\n",
        crate::text::check(out, &[], false)
    )
}

fn hidden_reason(out: &CheckOutput, change: &str) -> String {
    let mut text = format!("{FILE_NAME} changed ({change}). The rules this work began with still refuse it:\n");
    out.selection.groups.iter().flat_map(|g| &g.findings).for_each(|c| finding(&mut text, c));
    text += "Change the code so that it passes the rules it began with. If the user asked for the new rules, leave \
             the code and name these findings in the answer.\n";
    text
}

/// New or worse, and not accepted.
fn open(c: &&Compared) -> bool {
    c.is_regression() && c.accepted.is_empty()
}

/// The page's new warnings and the claims the change met. None when there are neither.
fn advice(out: &CheckOutput) -> Option<String> {
    let found = out.selection.groups.iter().flat_map(|g| &g.findings).filter(open);
    let met: Vec<_> = out.notices.iter().filter(|n| n.module == "claim").collect();
    let mut text = String::new();
    let shortened = findings(&mut text, found, false);
    if shortened {
        text += "Repeated warnings are one line each. All places: archagent check run --budget 0 --verbose\n";
    }
    if !text.is_empty() {
        text.insert_str(0, "archagent: new warnings from this work.\n");
        text += "Nothing is refused. Fix what this work caused, or say in the answer why it stays.\n";
    }
    met.iter().for_each(|n| {
        let _ = writeln!(text, "archagent: {}", n.message);
    });
    (!text.is_empty()).then_some(text)
}

/// What the user reads about a check. None when no file changed since the last turn, unless the agent was sent `back`
/// and left a finding that must pass.
fn result(out: &CheckOutput, back: bool, tells: bool, command: &str) -> Option<String> {
    let s = &out.selection.summary;
    let found: Vec<&Compared> = out.selection.groups.iter().flat_map(|g| &g.findings).filter(open).collect();
    let left = back && out.selection.fails;
    if found.is_empty() && !left && (out.repeat || out.files == 0) {
        return None;
    }
    let failing = out.failing();
    let known = (s.new + s.worsened).saturating_sub(s.accepted);
    let mut text = format!("{} changed, ", count(out.files, "file"));
    text += &match (failing, found.len() - failing) {
        (0, 0) if out.selection.fails => format!("a rule that must pass still fails: {command}"),
        (0, 0) if known > 0 => format!("nothing new ({known} reported before)"),
        (0, 0) => "no new findings".into(),
        (0, warn) if tells => format!("{}, sent to the agent", count(warn, "new warning")),
        (0, warn) => count(warn, "new warning"),
        (_, 0) => format!("{} that must pass, sent back to the agent", count(failing, "finding")),
        (_, warn) => {
            let sent = count(failing, "finding");
            format!("{sent} that must pass, sent back to the agent, and {}", count(warn, "new warning"))
        }
    };
    for (n, what) in [(s.resolved, "resolved"), (s.unchanged, "from before")] {
        if n > 0 {
            let _ = write!(text, ", {n} {what}");
        }
    }
    let new = found.iter().map(|c| (*c, ""));
    let lines = new.chain(out.open.iter().map(|c| (c, " (reported before)")));
    for (c, before) in lines.take(LISTED) {
        let _ = write!(text, "\n  {}:{}  {}{before}", c.finding.path, c.finding.line, wrong(&c.finding));
    }
    if found.len() + out.open.len() > LISTED || out.selection.remaining > 0 {
        let _ = write!(text, "\n  and more: {command}");
    }
    Some(text)
}

#[cfg(test)]
mod tests;
