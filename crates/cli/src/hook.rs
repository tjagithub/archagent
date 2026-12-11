//! `hook claude`: passes what the engine finds to Claude Code's hooks. No rule lives here (ADR 2).

use std::path::{Path, PathBuf};
use std::process::ExitCode;

use anyhow::Context;
use archagent_core::Compared;
use archagent_core::config::FILE_NAME;
use archagent_daemon::protocol::{EditParams, EnterParams};
use archagent_engine::{Agreed, Cache, Engine, policy_sha};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::finish::{root, rules};
use crate::{call, connect_as, finish, intro, render};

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
        "Stop" => Ok(finish::stop(&input.cwd, input.stop_hook_active, no_daemon)),
        _ => Ok(None),
    }
}

/// The session works in this worktree from here on. Returns how many findings that must pass were open before.
fn enter(root: &Path) -> anyhow::Result<usize> {
    if rules(root).is_none() && Agreed::open(root, Cache::default(), None)?.is_none() {
        return Ok(0);
    }
    let (mut client, session) = connect_as(root)?;
    let session = session.context("no Claude Code session in the environment")?;
    Ok(client.call("session.enter", &EnterParams { dir: root.into(), session })?)
}

fn start(input: &Input, no_daemon: bool) -> anyhow::Result<Option<Value>> {
    let Some(root) = root(&input.cwd) else { return Ok(None) };
    let mut open = 0;
    if !no_daemon {
        open = enter(&root).unwrap_or_else(|e| {
            eprintln!("archagent: {e:#}");
            0
        });
    }
    let Some(rules) = rules(&root) else { return Ok(None) };
    let engine = Engine::open(&root)?;
    let (config, modules, sha) = (&engine.policy.config, engine.modules(), policy_sha(&rules));
    let mut text = intro::text(config, &modules, &sha);
    let mut line = intro::line(config, &modules, &sha);
    if open > 0 {
        text += &format!("{open} findings that must pass were on this branch before the session started.\n");
        line += &format!("; {open} open from before");
    }
    let event = &input.hook_event_name;
    let mut answer = json!({ "hookSpecificOutput": { "hookEventName": event, "additionalContext": text } });
    if event == "SessionStart" && input.source != "compact" {
        answer["systemMessage"] = json!(line);
    }
    Ok(Some(answer))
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
    let params = |session| EditParams { dir: root.clone(), session, path: path.clone(), text: text.clone() };
    let found: Vec<Compared> = call(&root, no_daemon, "edit.check", params, |e| Ok(e.check_edit(&path, &text)?))?;
    let Some(first) = found.first() else { return Ok(None) };
    let mut reason = String::from("archagent refused this edit. Nothing was written.\n");
    found.iter().for_each(|c| render::finding(&mut reason, c));
    reason += "The task can go on: apply the fix, then make this edit without the import.\n";
    let note = format!("archagent refused an edit: {path}:{}  {}", first.finding.line, first.finding.message);
    Ok(decide("deny", &reason).map(|mut answer| {
        answer["systemMessage"] = json!(note);
        answer
    }))
}
