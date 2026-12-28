//! A session goes on when an update puts a newer archagent under it: claims live on and hooks still answer.
//! `mise run upgrade` names the last release and the release build; without them this build replaces itself.

mod common;

use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use common::*;
use serde_json::{Value, json};

const TRACK: &str = "src/export/track.ts";

fn binary(var: &str) -> PathBuf {
    std::env::var_os(var).map_or_else(|| env!("CARGO_BIN_EXE_archagent").into(), PathBuf::from)
}

/// A repository, and the path that every call runs, as the launcher's `bin/archagent`.
struct Installed {
    repo: tempfile::TempDir,
    home: tempfile::TempDir,
}

impl Installed {
    fn new() -> Self {
        let it = Self { repo: repo(), home: tempfile::tempdir().unwrap() };
        it.install("ARCHAGENT_OLD_BIN", 60);
        it
    }

    fn bin(&self) -> PathBuf {
        self.home.path().join("archagent")
    }

    /// Renames the binary into place as the update does. The build ID counts whole seconds, so `age` tells builds apart.
    fn install(&self, var: &str, age: u64) {
        let next = self.home.path().join("next");
        std::fs::copy(binary(var), &next).unwrap();
        let file = std::fs::OpenOptions::new().append(true).open(&next).unwrap();
        file.set_modified(SystemTime::now() - Duration::from_secs(age)).unwrap();
        drop(file);
        std::fs::rename(&next, self.bin()).unwrap();
    }

    fn json(&self, args: &[&str]) -> Value {
        let out = run(&self.bin(), self.repo.path(), &[&["--json"], args].concat(), "");
        assert!(out.status.success(), "{args:?}: {out:?}");
        serde_json::from_slice(&out.stdout).unwrap_or_else(|e| panic!("{args:?}: {e}: {out:?}"))
    }

    fn hook(&self, agent: &str, event: &str, more: Value) -> Value {
        let mut input = json!({ "hook_event_name": event, "session_id": agent, "cwd": self.repo.path() });
        input.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
        let out = run_as(&self.bin(), self.repo.path(), &["hook", "claude"], &input.to_string(), agent);
        assert!(out.status.success() && out.stderr.is_empty(), "{event}: {out:?}");
        if out.stdout.is_empty() { Value::Null } else { serde_json::from_slice(&out.stdout).unwrap() }
    }
}

impl Drop for Installed {
    fn drop(&mut self) {
        // The old one too: a new binary that does not work cannot stop the old daemon.
        for exe in [self.bin(), binary("ARCHAGENT_OLD_BIN")] {
            let _ = std::process::Command::new(exe).arg("-C").arg(self.repo.path()).args(["daemon", "stop"]).output();
        }
    }
}

fn scopes(claims: &Value) -> Vec<(&str, &str)> {
    claims.as_array().unwrap().iter().map(|c| (c["session"].as_str().unwrap(), c["scope"].as_str().unwrap())).collect()
}

#[test]
fn a_session_and_its_claims_live_through_an_update() {
    let it = Installed::new();
    let d: &Path = it.repo.path();
    let edit = |text: &str| write_call(d, TRACK, text);
    it.hook("a", "SessionStart", json!({ "source": "startup" }));
    assert!(it.hook("a", "PreToolUse", edit("export const track = 2;\n")).is_null());
    let (before, old) = (it.json(&["claim", "list"]), it.json(&["daemon", "status"]));
    assert_eq!(scopes(&before), [("1", "symbol:src/export/track.ts#track")]);

    it.install("ARCHAGENT_NEW_BIN", 0);
    // Read before any edit, which would claim a lost symbol again.
    let (after, new) = (it.json(&["claim", "list"]), it.json(&["daemon", "status"]));
    assert_ne!(old["build"], new["build"], "the new binary's daemon answers");
    assert_eq!((scopes(&after), &after[0]["id"]), (scopes(&before), &before[0]["id"]));
    assert!(it.hook("a", "PreToolUse", edit("export const track = 3;\n")).is_null(), "its own claim");

    it.hook("b", "SessionStart", json!({ "source": "startup" }));
    let asked = it.hook("b", "PreToolUse", edit("export const track = 4;\n"));
    let (verdict, reason) = decision(&asked);
    assert!(verdict == "ask" && reason.contains("claims symbol:src/export/track.ts#track"), "{asked}");
    let refused = it.hook("a", "PreToolUse", write_call(d, "src/export/a.ts", LEAK));
    assert_eq!(decision(&refused).0, "deny", "the rules still hold");
    put(d, TRACK, "import './gone';\n");
    let stop = it.hook("a", "Stop", json!({}));
    assert!(stop["decision"] == "block" && stop["reason"].as_str().unwrap().contains("unresolved"), "{stop}");
}
