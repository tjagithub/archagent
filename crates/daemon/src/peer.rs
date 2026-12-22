//! The name Claude Code gives a session, which `SendMessage` takes (ADR 18).
//! Its files are no documented interface, so whatever cannot be read is left out.

use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};

use serde_json::Value;

use crate::state::State;

/// The end of a transcript that is searched for a title.
const TAIL: u64 = 64 * 1024;

/// How to address `session`: Claude Code's name for it, else the title a hook reported. A subagent is reached
/// through its top session.
pub(crate) fn name(state: &State, session: &str) -> Option<String> {
    let top = session.split('.').next()?;
    let s = state.store.session(top).ok()?;
    let claude = s.client.as_deref().and_then(|c| c.strip_prefix("claude:"));
    claude.and_then(|id| lookup(&config_dir()?, id)).or(s.title)
}

fn config_dir() -> Option<PathBuf> {
    let set = std::env::var_os("CLAUDE_CONFIG_DIR").map(PathBuf::from);
    set.or_else(|| Some(PathBuf::from(std::env::var_os("HOME")?).join(".claude")))
}

fn lookup(dir: &Path, id: &str) -> Option<String> {
    let name = running(dir, id).or_else(|| transcript(dir, id))?;
    let name: String = name.chars().filter(|c| !c.is_control()).take(300).collect();
    (!name.is_empty()).then_some(name)
}

/// From `sessions/<pid>.json`, the list of running sessions.
fn running(dir: &Path, id: &str) -> Option<String> {
    let files = std::fs::read_dir(dir.join("sessions")).ok()?.flatten().map(|f| f.path());
    files.filter(|p| p.extension().is_some_and(|e| e == "json")).find_map(|p| {
        let v: Value = serde_json::from_slice(&std::fs::read(p).ok()?).ok()?;
        (v["sessionId"] == id).then(|| v["name"].as_str().map(String::from))?
    })
}

/// The last title in the session's transcript, one the user gave before a generated one.
fn transcript(dir: &Path, id: &str) -> Option<String> {
    let projects = std::fs::read_dir(dir.join("projects")).ok()?.flatten();
    let mut file = projects.map(|p| p.path().join(format!("{id}.jsonl"))).find_map(|p| File::open(p).ok())?;
    let start = file.metadata().ok()?.len().saturating_sub(TAIL);
    file.seek(SeekFrom::Start(start)).ok()?;
    let mut tail = Vec::new();
    file.read_to_end(&mut tail).ok()?;
    let text = String::from_utf8_lossy(&tail);
    let last = |kind: &str, field: &str| {
        text.lines().rev().filter(|l| l.contains(kind)).find_map(|l| {
            let v: Value = serde_json::from_str(l).ok()?;
            (v["type"] == kind).then(|| v[field].as_str().map(String::from))?
        })
    };
    last("custom-title", "customTitle").or_else(|| last("ai-title", "aiTitle"))
}

#[cfg(test)]
mod tests;
