//! A worktree changed by no edit of the session, such as through the shell, is told to the user at the stop.

mod common;

use std::path::PathBuf;

use common::*;
use serde_json::{Value, json};

/// A repository and a second worktree that is there when session `a` starts.
fn started() -> (Repo, tempfile::TempDir, PathBuf) {
    let r = Repo::new();
    let tmp = tempfile::tempdir().unwrap();
    let side = tmp.path().join("side");
    git(r.path(), &["worktree", "add", "-q", "-b", "side", side.to_str().unwrap()]);
    hook_as(r.path(), "a", "SessionStart", json!({ "source": "startup" }));
    (r, tmp, side)
}

fn stop(r: &Repo) -> Value {
    hook_as(r.path(), "a", "Stop", json!({ "stop_hook_active": false }))
}

#[test]
fn a_break_written_through_the_shell_is_told_to_the_user_once() {
    let (r, _tmp, side) = started();
    assert!(stop(&r).is_null());
    put(&side, "src/export/track.ts", LEAK);
    let told = stop(&r);
    let note = told["systemMessage"].as_str().unwrap_or_default();
    assert!(note.contains("side: changed") && note.contains("src/export/track.ts:1"), "{told}");
    assert!(told.get("decision").is_none() && told.get("hookSpecificOutput").is_none(), "{told}");
    assert!(stop(&r).is_null(), "told once");
}

#[test]
fn a_worktree_of_another_open_session_is_left_to_it() {
    let (r, _tmp, side) = started();
    hook_as(&side, "b", "SessionStart", json!({ "source": "startup" }));
    put(&side, "src/export/track.ts", LEAK);
    assert!(stop(&r).is_null());
}
