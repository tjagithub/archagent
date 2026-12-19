//! The trial merge (ADR 18, milestone 5 step 4): sessions in two worktrees stay mergeable.

mod common;

use std::path::{Path, PathBuf};

use common::*;
use serde_json::{Value, json};

const PLAN: &str = "src/export/plan.ts";

fn plan(start: &str, stop: &str) -> String {
    format!("export function start() {{\n  return {start};\n}}\n\nexport function stop() {{\n  return {stop};\n}}\n")
}

/// A repository with `PLAN`, and a second worktree where session `b` works.
fn pair() -> (Repo, tempfile::TempDir, PathBuf) {
    let r = Repo::new();
    put(r.path(), PLAN, &plan("1", "2"));
    git(r.path(), &["add", "src"]);
    git(r.path(), &["commit", "-q", "-m", "plan"]);
    let tmp = tempfile::tempdir().unwrap();
    let side = tmp.path().join("side");
    git(r.path(), &["worktree", "add", "-q", "-b", "side", side.to_str().unwrap()]);
    hook_as(r.path(), "a", "SessionStart", json!({ "source": "startup" }));
    hook_as(&side, "b", "SessionStart", json!({ "source": "startup", "session_title": "stop it" }));
    (r, tmp, side)
}

fn edit(dir: &Path, agent: &str, text: &str) -> Value {
    hook_as(dir, agent, "PreToolUse", write_call(dir, PLAN, text))
}

fn stop(dir: &Path, agent: &str) -> Value {
    hook_as(dir, agent, "Stop", json!({ "stop_hook_active": false }))
}

#[test]
fn an_edit_that_would_conflict_at_the_merge_is_refused() {
    let (r, _tmp, side) = pair();
    let d = r.path();
    assert!(edit(&side, "b", &plan("1", "3")).is_null());
    put(&side, PLAN, &plan("1", "3"));
    assert!(edit(d, "a", &plan("5", "2")).is_null(), "another function merges");
    put(d, PLAN, &plan("5", "2"));

    let refused = edit(d, "a", &plan("5", "4"));
    let (verdict, reason) = decision(&refused);
    assert_eq!(verdict, "deny");
    assert!(reason.contains("session 2 (\"stop it\")"), "{reason}");
    assert!(reason.contains("  here:\n      return 4;\n  there:\n      return 3;\n"), "{reason}");
    assert_eq!(decision(&edit(&side, "b", &plan("6", "3"))).0, "deny", "the other way round");
    assert!(stop(d, "a")["decision"].is_null());
}

#[test]
fn a_change_through_the_shell_is_found_at_the_stop_and_can_be_resolved_in_steps() {
    let (r, _tmp, side) = pair();
    let d = r.path();
    put(&side, PLAN, &plan("8", "9"));
    put(d, PLAN, &plan("3", "4"));
    let held = stop(d, "a");
    assert_eq!(held["decision"], "block", "{held}");
    let reason = held["reason"].as_str().unwrap();
    assert!(reason.contains("return 4;") && reason.contains("return 8;"), "{reason}");
    assert!(stop(d, "a")["decision"].is_null(), "sent once");
    let step = edit(d, "a", &plan("8", "4"));
    assert!(step.is_null() || decision(&step).0 != "deny", "one of the two is resolved: {step}");
    put(d, PLAN, &plan("8", "9"));
    assert!(stop(d, "a")["decision"].is_null());
}

#[test]
fn only_live_sessions_elsewhere_that_changed_the_file_count() {
    let (r, _tmp, side) = pair();
    let d = r.path();
    put(d, PLAN, &plan("3", "2"));
    git(d, &["commit", "-q", "-am", "three"]);
    assert!(edit(&side, "b", &plan("1", "9")).is_null(), "other lines of what main gained");
    put(&side, PLAN, &plan("7", "2"));
    assert_eq!(stop(&side, "b")["decision"], "block", "what session a committed counts");

    let ended = archagent(d, &["session", "end", "2"], "");
    assert!(ended.status.success(), "{ended:?}");
    assert!(edit(d, "a", &plan("5", "2")).is_null(), "an ended session does not count");
    put(d, PLAN, &plan("5", "2"));
    assert_eq!(decision(&edit(d, "c", &plan("4", "2"))).0, "ask", "one worktree never merges; its claims apply");
}
