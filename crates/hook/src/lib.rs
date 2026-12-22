//! What a Claude Code hook event is answered, made from what the engine finds. No rule lives here (ADR 2).
//! The daemon answers through its state; without a daemon the CLI answers in-process. Both are a [`Port`].

mod claims;
mod clash;
mod finish;
mod intro;
pub mod text;

use std::path::{Path, PathBuf};
use std::sync::Arc;

use anyhow::Context;
use archagent_core::Compared;
use archagent_core::claims::{Holder, Joined};
use archagent_core::clash::Clash;
use archagent_core::config::FILE_NAME;
use archagent_engine::{Agreed, Cache, CheckOutput, Engine, Hidden, Request, policy_sha};
use archagent_snapshot::Repo;
use serde::Deserialize;
use serde_json::{Value, json};

pub use text::count;

/// What an answer needs from the daemon, or from the process when no daemon runs.
pub trait Port {
    fn engine(&mut self, root: &Path) -> anyhow::Result<Arc<Engine>>;
    /// The session works in `root` from here on. Returns how many findings that must pass were open there before.
    fn enter(&mut self, root: &Path) -> anyhow::Result<usize>;
    /// What `text` at `path`, relative to `root`, would break. Nothing is written.
    fn check_edit(&mut self, root: &Path, path: &str, text: &str) -> anyhow::Result<Vec<Compared>>;
    /// The other worktrees the session works in.
    fn worktrees(&mut self, root: &Path) -> anyhow::Result<Vec<PathBuf>>;
    /// The check at the end of a turn, without what the session was sent before. None when that cannot be known
    /// and the turn goes on `again` only because a check blocked its end.
    fn next(&mut self, root: &Path, again: bool) -> anyhow::Result<Option<CheckOutput>>;
    /// What a changed `archagent.toml` hides and the session was not sent; as `next` for `again`.
    fn hidden(&mut self, root: &Path, again: bool) -> anyhow::Result<Option<Hidden>>;
    /// Other sessions' claims that cover `path`, which would get `text`. With none, the session claims its context.
    fn claim_edit(&mut self, _root: &Path, _path: &str, _text: &str) -> anyhow::Result<Vec<Holder>> {
        Ok(vec![])
    }
    /// Where `text` at `path` would not merge with what another session made of the file in its worktree.
    fn trial_edit(&mut self, _root: &Path, _path: &str, _text: &str) -> anyhow::Result<Vec<Clash>> {
        Ok(vec![])
    }
    /// The same for every file the session changed in `root`, without what it was sent before.
    fn trial_turn(&mut self, _root: &Path) -> anyhow::Result<Vec<Clash>> {
        Ok(vec![])
    }
    /// Sessions the user let into this session's claims since it was last told.
    fn joined(&mut self) -> anyhow::Result<Vec<Joined>> {
        Ok(vec![])
    }
    /// Whether `next` leaves out what it returned before.
    fn remembers(&self) -> bool {
        true
    }
    /// The conversation `id` was left while its process goes on, so its session and claims end.
    fn leave(&mut self, _id: &str) -> anyhow::Result<()> {
        Ok(())
    }
    /// Keeps the title the user gave the session.
    fn titled(&mut self, _title: &str) -> anyhow::Result<()> {
        Ok(())
    }
}

#[derive(Deserialize)]
struct Input {
    hook_event_name: String,
    cwd: PathBuf,
    #[serde(default)]
    source: String,
    #[serde(default)]
    session_id: String,
    /// Why the conversation ended, on SessionEnd.
    #[serde(default)]
    reason: String,
    /// The custom title, on SessionStart and UserPromptSubmit.
    #[serde(default)]
    session_title: Option<String>,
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

/// The worktree root of `dir`, or none outside a repository.
pub fn root(dir: &Path) -> Option<PathBuf> {
    Repo::discover(dir, "main").ok()?.root.canonicalize().ok()
}

pub fn rules(root: &Path) -> Option<String> {
    std::fs::read_to_string(root.join(FILE_NAME)).ok()
}

/// The base branch has rules, so a change may have hidden them. Without a daemon no session start is known.
pub fn ruled_at_base(root: &Path) -> bool {
    Agreed::open(root, Cache::default(), None).is_ok_and(|a| a.is_some())
}

/// The check at the end of a turn without a session: the whole change.
pub fn run(engine: &Engine) -> anyhow::Result<CheckOutput> {
    Ok(engine.run(&Request { page: 1, ..Request::default() }, None)?)
}

/// What a changed `archagent.toml` hides, against the base branch.
pub fn hidden_at_base(root: &Path) -> anyhow::Result<Option<Hidden>> {
    let Some(agreed) = Agreed::open(root, Cache::default(), None)? else { return Ok(None) };
    let p = agreed.hidden()?;
    Ok(Some(Hidden { old: agreed.old, new: agreed.new, out: p.report.output(p.extent, p.budget, 1) }))
}

/// The worktree whose daemon answers `event`: the edited file's, else the session's. None for events that get no answer.
pub fn route(event: &Value) -> Option<PathBuf> {
    let input = Input::deserialize(event).ok()?;
    match input.hook_event_name.as_str() {
        "SessionStart" | "SubagentStart" | "UserPromptSubmit" | "Stop" => root(&input.cwd),
        "PreToolUse" => edited(&input.tool_input).map(|(_, root)| root),
        "SessionEnd" if left(&input.reason) => root(&input.cwd),
        _ => None,
    }
}

pub fn answer(event: &Value, port: &mut dyn Port) -> anyhow::Result<Option<Value>> {
    let input = Input::deserialize(event).context("not a Claude Code hook event")?;
    if let Some(title) = &input.session_title
        && let Err(e) = port.titled(title)
    {
        eprintln!("archagent: {e:#}");
    }
    let event = input.hook_event_name.as_str();
    let answer = match event {
        "SessionStart" | "SubagentStart" => start(&input, port)?,
        "PreToolUse" => edit(&input.tool_input, port)?,
        "UserPromptSubmit" => None,
        "SessionEnd" if left(&input.reason) => return port.leave(&input.session_id).map(|()| None),
        "Stop" => return Ok(finish::stop(&input.cwd, input.stop_hook_active, port)),
        _ => return Ok(None),
    };
    Ok(told(answer, event, port))
}

/// `/clear` and `/resume` leave a conversation; any other end stops the process, which the daemon sees.
fn left(reason: &str) -> bool {
    matches!(reason, "clear" | "resume")
}

/// The answer with what the session's claims gained added for the agent.
fn told(answer: Option<Value>, event: &str, port: &mut dyn Port) -> Option<Value> {
    let joined = port.joined().unwrap_or_else(|e| {
        eprintln!("archagent: {e:#}");
        vec![]
    });
    if joined.is_empty() {
        return answer;
    }
    let mut answer = answer.unwrap_or_else(|| json!({ "hookSpecificOutput": { "hookEventName": event } }));
    let out = &mut answer["hookSpecificOutput"];
    let before = out["additionalContext"].as_str().map(|t| format!("{t}\n")).unwrap_or_default();
    out["additionalContext"] = json!(before + &claims::joined(&joined));
    Some(answer)
}

/// One line for the user at session start in a repository that has no rules, unless the user file turns it off.
fn suggest(input: &Input) -> Option<Value> {
    let quiet = archagent_core::config::user_file().ok()?.setup.suggest_init == Some(false);
    if quiet || input.hook_event_name != "SessionStart" || input.source == "compact" {
        return None;
    }
    Some(json!({ "systemMessage": "archagent: no rules here; archagent init --dry-run proposes some" }))
}

fn start(input: &Input, port: &mut dyn Port) -> anyhow::Result<Option<Value>> {
    let Some(root) = root(&input.cwd) else { return Ok(None) };
    let rules = rules(&root);
    let mut open = 0;
    let at_base = rules.is_none() && ruled_at_base(&root);
    if rules.is_some() || at_base {
        open = port.enter(&root).unwrap_or_else(|e| {
            eprintln!("archagent: {e:#}");
            0
        });
    }
    if rules.is_none() {
        return Ok((!at_base).then(|| suggest(input)).flatten());
    }
    let engine = port.engine(&root)?;
    let (config, modules, sha) = (&engine.policy.config, engine.modules(), engine.rules_sha());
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

/// The edited file and its worktree root.
fn edited(t: &ToolInput) -> Option<(PathBuf, PathBuf)> {
    let file = t.file_path.as_deref().and_then(real)?;
    let root = file.ancestors().skip(1).find(|a| a.is_dir()).and_then(root)?;
    Some((file, root))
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

fn decide(decision: &str, reason: &str) -> Value {
    json!({ "hookSpecificOutput": {
        "hookEventName": "PreToolUse", "permissionDecision": decision, "permissionDecisionReason": reason,
    } })
}

fn edit(tool: &ToolInput, port: &mut dyn Port) -> anyhow::Result<Option<Value>> {
    let Some((file, root)) = edited(tool) else { return Ok(None) };
    let (Some(rules), Ok(path)) = (rules(&root), file.strip_prefix(&root)) else { return Ok(None) };
    let Some(text) = proposed(&file, tool) else { return Ok(None) };
    if path.file_name().is_some_and(|n| n == FILE_NAME) {
        let before =
            if path == Path::new(FILE_NAME) { rules } else { std::fs::read_to_string(&file).unwrap_or_default() };
        let (old, new) = (policy_sha(&before), policy_sha(&text));
        let reason = format!("{path:?} holds architecture rules, so the user decides on this change ({old} → {new}).");
        return Ok((old != new).then(|| decide("ask", &reason)));
    }
    let path = path.to_string_lossy().into_owned();
    let found = port.check_edit(&root, &path, &text)?;
    let Some(first) = found.first() else {
        let clashes = port.trial_edit(&root, &path, &text).unwrap_or_else(|e| {
            eprintln!("archagent: no trial merge of {path}: {e:#}");
            vec![]
        });
        if let Some(first) = clashes.first() {
            let mut answer = decide("deny", &clash::refusal(&clashes, &path));
            answer["systemMessage"] = json!(format!("archagent refused an edit: {}", clash::for_user(first)));
            return Ok(Some(answer));
        }
        let holders = port.claim_edit(&root, &path, &text)?;
        if holders.is_empty() {
            return Ok(None);
        }
        let on = port.engine(&root)?.policy.config.on_conflict().value;
        let (decision, reason) = claims::conflict(&holders, &path, on);
        return Ok(Some(decide(decision, &reason)));
    };
    let mut reason = String::from("archagent refused this edit. Nothing was written.\n");
    found.iter().for_each(|c| text::finding(&mut reason, c));
    reason += if first.finding.module.starts_with("markdown:") {
        "The task can go on: apply the fix, then make this edit again.\n"
    } else {
        "The task can go on: apply the fix, then make this edit without the import.\n"
    };
    let mut answer = decide("deny", &reason);
    answer["systemMessage"] =
        json!(format!("archagent refused an edit: {path}:{}  {}", first.finding.line, first.finding.message));
    Ok(Some(answer))
}

#[cfg(test)]
mod tests;
