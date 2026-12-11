//! `hook claude`: passes what the engine finds to Claude Code's hooks. No rule lives here (ADR 2).

use std::path::{Path, PathBuf};
use std::process::ExitCode;

use anyhow::Context;
use archagent_core::Compared;
use archagent_core::config::FILE_NAME;
use archagent_daemon::Client;
use archagent_daemon::protocol::{EditParams, FindingsParams};
use archagent_engine::{Agreed, Cache, CheckOutput, Engine, Hidden, Request, policy_sha};
use archagent_snapshot::Repo;
use serde::Deserialize;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};

use crate::{call, connect_as, intro, render};

/// Findings under the worktree's rules, and those that only the rules the work began with report.
const NEXT: &str = "findings.next";
const HIDDEN: &str = "findings.hidden";

#[derive(Deserialize)]
struct Input {
    hook_event_name: String,
    cwd: PathBuf,
    #[serde(default)]
    source: String,
    /// This turn goes on only because a Stop hook blocked its end.
    #[serde(default)]
    stop_hook_active: bool,
    #[serde(default)]
    tool_input: ToolInput,
}

#[derive(Default, Deserialize)]
struct ToolInput {
    file_path: Option<PathBuf>,
    content: Option<String>,
    old_string: Option<String>,
    new_string: Option<String>,
    #[serde(default)]
    replace_all: bool,
}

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

fn answer(no_daemon: bool) -> anyhow::Result<Option<Value>> {
    let input: Input = serde_json::from_reader(std::io::stdin()).context("stdin is not a Claude Code hook event")?;
    match input.hook_event_name.as_str() {
        "SessionStart" | "SubagentStart" => start(&input, no_daemon),
        "PreToolUse" => edit(&input.tool_input, no_daemon),
        "Stop" => stop(&input, no_daemon),
        _ => Ok(None),
    }
}

/// The worktree root of `dir`, or none outside a repository.
fn root(dir: &Path) -> Option<PathBuf> {
    Repo::discover(dir, "main").ok()?.root.canonicalize().ok()
}

fn rules(root: &Path) -> Option<String> {
    std::fs::read_to_string(root.join(FILE_NAME)).ok()
}

/// What `method` has for this session and did not send yet. Marks it sent.
fn unsent<T: DeserializeOwned>(root: &Path, method: &str, budget: Option<usize>) -> anyhow::Result<T> {
    let (mut client, session) = connect_as(root)?;
    anyhow::ensure!(session.is_some(), "no Claude Code session in the environment");
    Ok(client.call(method, &FindingsParams { dir: root.into(), budget, session, ..Default::default() })?)
}

fn failing(out: &CheckOutput) -> usize {
    out.selection.groups.iter().flat_map(|g| &g.findings).filter(|c| c.fails()).count()
}

/// Marks what was open before the session as sent, so the end of a turn does not hold it against the agent.
fn settle(root: &Path) -> anyhow::Result<usize> {
    let mut open = 0;
    if Agreed::open(root, Cache::default(), None)?.is_some()
        && let Some(hidden) = unsent::<Option<Hidden>>(root, HIDDEN, Some(0))?
    {
        open += failing(&hidden.out);
    }
    if rules(root).is_some() {
        open += failing(&unsent(root, NEXT, Some(0))?);
    }
    Ok(open)
}

fn start(input: &Input, no_daemon: bool) -> anyhow::Result<Option<Value>> {
    let Some(root) = root(&input.cwd) else { return Ok(None) };
    let mut open = 0;
    if !no_daemon && matches!(input.source.as_str(), "startup" | "clear") {
        open = settle(&root).unwrap_or_else(|e| {
            eprintln!("archagent: {e:#}");
            0
        });
    }
    let Some(rules) = rules(&root) else { return Ok(None) };
    // Registers the session, which records the commit its work begins at.
    if !no_daemon && let Err(e) = connect_as(&root) {
        eprintln!("archagent: {e:#}");
    }
    let engine = Engine::open(&root)?;
    let mut text = intro::text(&engine.policy.config, &engine.modules(), &policy_sha(&rules));
    if open > 0 {
        text += &format!("{open} findings that must pass were on this branch before the session started.\n");
    }
    let event = &input.hook_event_name;
    Ok(Some(json!({ "hookSpecificOutput": { "hookEventName": event, "additionalContext": text } })))
}

/// `file` with its existing part resolved, as a new file's directory may not exist yet.
fn real(file: &Path) -> Option<PathBuf> {
    let found = file.ancestors().find(|a| a.exists())?;
    Some(found.canonicalize().ok()?.components().chain(file.strip_prefix(found).ok()?.components()).collect())
}

/// The text the file would have; none when the edit does not apply, which Claude Code reports itself.
fn proposed(file: &Path, t: &ToolInput) -> Option<String> {
    if let Some(content) = &t.content {
        return Some(content.clone());
    }
    let (old, new) = (t.old_string.as_deref()?, t.new_string.as_deref()?);
    if old.is_empty() {
        return Some(new.into());
    }
    let text = std::fs::read_to_string(file).ok()?;
    text.contains(old).then(|| if t.replace_all { text.replace(old, new) } else { text.replacen(old, new, 1) })
}

fn decide(decision: &str, reason: &str) -> Option<Value> {
    Some(json!({ "hookSpecificOutput": {
        "hookEventName": "PreToolUse", "permissionDecision": decision, "permissionDecisionReason": reason,
    } }))
}

fn edit(tool: &ToolInput, no_daemon: bool) -> anyhow::Result<Option<Value>> {
    let Some(file) = tool.file_path.as_deref().and_then(real) else { return Ok(None) };
    let Some(root) = file.ancestors().skip(1).find(|a| a.is_dir()).and_then(root) else { return Ok(None) };
    let (Some(rules), Ok(path)) = (rules(&root), file.strip_prefix(&root)) else { return Ok(None) };
    let Some(text) = proposed(&file, tool) else { return Ok(None) };
    if path == Path::new(FILE_NAME) {
        let (old, new) = (policy_sha(&rules), policy_sha(&text));
        let reason =
            format!("{FILE_NAME} holds the architecture rules, so the user decides on this change ({old} → {new}).");
        return Ok((old != new).then(|| decide("ask", &reason)).flatten());
    }
    let path = path.to_string_lossy().into_owned();
    let params = |_| EditParams { dir: root.clone(), path: path.clone(), text: text.clone() };
    let found: Vec<Compared> = call(&root, no_daemon, "edit.check", params, |e| Ok(e.check_edit(&path, &text)?))?;
    if found.is_empty() {
        return Ok(None);
    }
    let mut reason = String::from("archagent refused this edit. Nothing was written.\n");
    found.iter().for_each(|c| render::finding(&mut reason, c));
    reason += "The task can go on: apply the fix, then make this edit without the import.\n";
    Ok(decide("deny", &reason))
}

fn stop(input: &Input, no_daemon: bool) -> anyhow::Result<Option<Value>> {
    let Some(root) = root(&input.cwd) else { return Ok(None) };
    let (mut notes, mut reasons) = (Vec::new(), Vec::new());
    let ruled = rules(&root).is_some();
    // The rules may be gone from the branch too; only a daemon that already runs can know. Others start none.
    let daemon = !no_daemon && (ruled || Client::for_dir(&root).is_ok());
    if let Some(Hidden { old, new, out }) =
        finished(&root, HIDDEN, input.stop_hook_active, daemon, || hidden(&root))?.flatten()
    {
        let change = format!("{old} → {}", new.as_deref().unwrap_or("deleted"));
        let hides = out.selection.summary.new + out.selection.summary.worsened;
        let hides = if hides > 0 { format!(" and hides {hides} findings that must pass") } else { String::new() };
        notes.push(format!("{FILE_NAME} differs from the rules this work began with ({change}){hides}"));
        if failing(&out) > 0 {
            reasons.push(hidden_reason(&out, &change));
        }
    }
    if ruled {
        let run = || Ok(Engine::open(&root)?.run(&Request { page: 1, ..Request::default() }, None)?);
        match finished::<CheckOutput>(&root, NEXT, input.stop_hook_active, daemon, run) {
            Ok(None) => {}
            Ok(Some(out)) if failing(&out) > 0 => reasons.push(next_reason(&out)),
            Ok(Some(out)) => notes.extend(next_note(&out)),
            Err(e) => notes.push(format!("the rules were not checked: {e:#}")),
        }
    }
    let mut answer = serde_json::Map::new();
    if !reasons.is_empty() {
        answer.extend([("decision".into(), json!("block")), ("reason".into(), json!(reasons.join("\n")))]);
    }
    if !notes.is_empty() {
        answer.insert("systemMessage".into(), json!(format!("archagent: {}", notes.join("; "))));
    }
    Ok((!answer.is_empty()).then_some(Value::Object(answer)))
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

fn next_note(out: &CheckOutput) -> Option<String> {
    let sent: usize = out.selection.groups.iter().map(|g| g.findings.len()).sum();
    if out.selection.fails {
        return Some("a rule that must pass still fails: archagent check run".into());
    }
    (sent > 0).then(|| format!("{sent} new warnings: archagent check run"))
}

fn hidden_reason(out: &CheckOutput, change: &str) -> String {
    let mut text = format!("{FILE_NAME} changed ({change}). The rules this work began with still refuse it:\n");
    out.selection.groups.iter().flat_map(|g| &g.findings).for_each(|c| render::finding(&mut text, c));
    text += "Change the code so that it passes the rules it began with. If the user asked for the new rules, leave \
             the code and name these findings in the answer.\n";
    text
}

/// A check of the finished change. Without the daemon nothing records what was sent, so only the first stop has one.
fn finished<T: DeserializeOwned>(
    root: &Path,
    method: &str,
    again: bool,
    daemon: bool,
    local: impl FnOnce() -> anyhow::Result<T>,
) -> anyhow::Result<Option<T>> {
    if daemon {
        match unsent(root, method, None) {
            Ok(out) => return Ok(Some(out)),
            Err(e) => eprintln!("archagent: {e:#}; running in-process"),
        }
    }
    if again {
        return Ok(None);
    }
    let _permit = archagent_daemon::machine::hold();
    local().map(Some)
}
