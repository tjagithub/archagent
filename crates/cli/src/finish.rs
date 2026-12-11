//! The end of a turn: every worktree the session works in is checked. Findings that must pass go back to the agent;
//! the user gets a line per worktree whose files changed.

use std::fmt::Write;
use std::path::{Path, PathBuf};

use archagent_core::Compared;
use archagent_core::config::FILE_NAME;
use archagent_daemon::Client;
use archagent_daemon::protocol::{FindingsParams, Session, SessionParams};
use archagent_engine::{Agreed, Cache, CheckOutput, Engine, Hidden, Request};
use archagent_snapshot::Repo;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};

use crate::{connect_as, render};

/// Findings under the worktree's rules, and those that only the rules the work began with report.
const NEXT: &str = "findings.next";
const HIDDEN: &str = "findings.hidden";
/// The user's note names this many findings.
const LISTED: usize = 5;

/// The worktree root of `dir`, or none outside a repository.
pub(crate) fn root(dir: &Path) -> Option<PathBuf> {
    Repo::discover(dir, "main").ok()?.root.canonicalize().ok()
}

pub(crate) fn rules(root: &Path) -> Option<String> {
    std::fs::read_to_string(root.join(FILE_NAME)).ok()
}

/// One worktree to check at the end of a turn.
struct Place {
    root: PathBuf,
    /// Its directory, when it is not the one the session runs in.
    name: Option<String>,
    daemon: bool,
    /// The turn went on only because this hook blocked its end.
    again: bool,
}

/// For the user, and for the agent.
#[derive(Default)]
struct Outcome {
    notes: Vec<String>,
    reasons: Vec<String>,
}

pub(crate) fn stop(cwd: &Path, again: bool, no_daemon: bool) -> Option<Value> {
    let root = root(cwd)?;
    // The rules may be gone from the branch too; only a daemon that already runs can know. Others start none.
    let daemon = !no_daemon && (rules(&root).is_some() || Client::for_dir(&root).is_ok());
    let others = if daemon { elsewhere(&root) } else { Ok(vec![]) };
    let mut out = Outcome::default();
    let mut places = vec![Place { root, name: None, daemon, again }];
    match others {
        Ok(dirs) => places.extend(dirs.into_iter().map(|root| {
            let name = root.file_name().map(|n| n.to_string_lossy().into_owned());
            Place { root, name, daemon, again }
        })),
        Err(e) => out.notes.push(format!("other worktrees were not checked: {e:#}")),
    }
    places.iter().for_each(|p| p.check(&mut out));
    let mut answer = serde_json::Map::new();
    if !out.reasons.is_empty() {
        answer.extend([("decision".into(), json!("block")), ("reason".into(), json!(out.reasons.join("\n")))]);
    }
    if !out.notes.is_empty() {
        answer.insert("systemMessage".into(), json!(format!("archagent: {}", out.notes.join("\n"))));
    }
    (!answer.is_empty()).then_some(Value::Object(answer))
}

/// The other worktrees the session works in.
fn elsewhere(root: &Path) -> anyhow::Result<Vec<PathBuf>> {
    let (mut client, session) = connect_as(root)?;
    let Some(id) = session else { return Ok(vec![]) };
    let session: Session = client.call("session.show", &SessionParams { id })?;
    Ok(session.worktrees.into_keys().filter(|w| w != root && w.is_dir()).collect())
}

impl Place {
    fn check(&self, out: &mut Outcome) {
        match self.finished(HIDDEN, || hidden(&self.root)) {
            Ok(found) => found.flatten().iter().for_each(|h| self.changed_rules(h, out)),
            Err(e) => self.note(&format!("changes to {FILE_NAME} were not checked: {e:#}"), out),
        }
        if rules(&self.root).is_none() {
            return;
        }
        let run = || Ok(Engine::open(&self.root)?.run(&Request { page: 1, ..Request::default() }, None)?);
        match self.finished::<CheckOutput>(NEXT, run) {
            Ok(None) => {}
            Ok(Some(found)) => {
                if found.failing() > 0 {
                    self.reason(&next_reason(&found), out);
                }
                result(&found, self.again, &self.command()).iter().for_each(|n| self.note(n, out));
            }
            Err(e) => self.note(&format!("the rules were not checked: {e:#}"), out),
        }
    }

    fn note(&self, text: &str, out: &mut Outcome) {
        let name = self.name.as_ref().map(|n| format!("{n}: ")).unwrap_or_default();
        out.notes.push(format!("{name}{text}"));
    }

    fn reason(&self, text: &str, out: &mut Outcome) {
        let place = self.name.as_ref().map(|_| format!("In the worktree {}:\n", self.root.display()));
        out.reasons.push(place.unwrap_or_default() + text);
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

    /// A check of the finished change. Without the daemon nothing records what was sent, so only the first stop has one.
    fn finished<T: DeserializeOwned>(
        &self,
        method: &str,
        local: impl FnOnce() -> anyhow::Result<T>,
    ) -> anyhow::Result<Option<T>> {
        if self.daemon {
            match self.unsent(method) {
                Ok(out) => return Ok(Some(out)),
                Err(e) => eprintln!("archagent: {e:#}; running in-process"),
            }
        }
        if self.again {
            return Ok(None);
        }
        let _permit = archagent_daemon::machine::hold();
        local().map(Some)
    }

    /// What `method` has for this session and did not send yet. Marks it sent.
    fn unsent<T: DeserializeOwned>(&self, method: &str) -> anyhow::Result<T> {
        let (mut client, session) = connect_as(&self.root)?;
        anyhow::ensure!(session.is_some(), "no Claude Code session in the environment");
        let params = FindingsParams { dir: self.root.clone(), session, turn_end: true, ..Default::default() };
        Ok(client.call(method, &params)?)
    }
}

/// Without the daemon no session start is known, so the base branch is the base.
fn hidden(root: &Path) -> anyhow::Result<Option<Hidden>> {
    let Some(agreed) = Agreed::open(root, Cache::default(), None)? else { return Ok(None) };
    let p = agreed.hidden()?;
    Ok(Some(Hidden { old: agreed.old, new: agreed.new, out: p.report.output(p.extent, p.budget, 1) }))
}

fn next_reason(out: &CheckOutput) -> String {
    format!(
        "{}\nThe findings marked enforce must pass before this work is done. The fix belongs in the code, not in \
         {FILE_NAME}. A finding that this work did not cause is for the user to decide: name it in the answer.\n",
        render::check(out, &[])
    )
}

fn hidden_reason(out: &CheckOutput, change: &str) -> String {
    let mut text = format!("{FILE_NAME} changed ({change}). The rules this work began with still refuse it:\n");
    out.selection.groups.iter().flat_map(|g| &g.findings).for_each(|c| render::finding(&mut text, c));
    text += "Change the code so that it passes the rules it began with. If the user asked for the new rules, leave \
             the code and name these findings in the answer.\n";
    text
}

pub(crate) fn count(n: usize, what: &str) -> String {
    format!("{n} {what}{}", if n == 1 { "" } else { "s" })
}

/// What the user reads about a check. None when no file changed since the last turn, unless the agent was sent `back`
/// and left a finding that must pass.
fn result(out: &CheckOutput, back: bool, command: &str) -> Option<String> {
    let s = &out.selection.summary;
    let open = |c: &&Compared| c.is_regression() && c.accepted.is_empty();
    let found: Vec<&Compared> = out.selection.groups.iter().flat_map(|g| &g.findings).filter(open).collect();
    let left = back && out.selection.fails;
    if found.is_empty() && !left && (out.repeat || out.files == 0) {
        return None;
    }
    let failing = out.failing();
    let known = (s.new + s.worsened).saturating_sub(s.accepted);
    let mut text = format!("{} changed, ", count(out.files, "source file"));
    text += &match (failing, found.len() - failing) {
        (0, 0) if out.selection.fails => format!("a rule that must pass still fails: {command}"),
        (0, 0) if known > 0 => format!("nothing new ({known} reported before)"),
        (0, 0) => "no new findings".into(),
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
    for c in found.iter().take(LISTED) {
        let _ = write!(text, "\n  {}:{}  {}", c.finding.path, c.finding.line, c.finding.message);
    }
    if found.len() > LISTED || out.selection.remaining > 0 {
        let _ = write!(text, "\n  and more: {command}");
    }
    Some(text)
}
