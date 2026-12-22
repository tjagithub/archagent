//! Claims between sessions (ADR 18), end to end: an edit claims the symbols it changes, an edit of another
//! session there is asked about or refused, a written edit shares the scope, and the holder is told.

mod common;

use common::*;
use serde_json::{Value, json};

const TRACK: &str = "symbol:src/export/track.ts#track";
const MINE: &str = "export const track = 2;\n";
const THEIRS: &str = "export const track = 3;\n";

fn claims(dir: &std::path::Path) -> Vec<Value> {
    let out = archagent(dir, &["--json", "claim", "list"], "");
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    serde_json::from_slice(&out.stdout).unwrap()
}

fn context(answer: &Value) -> &str {
    answer["hookSpecificOutput"]["additionalContext"].as_str().unwrap_or_default()
}

#[test]
fn an_edit_in_another_session_s_claim_is_asked_about_then_shared() {
    let tmp = repo();
    let d = tmp.path();
    let other = tempfile::tempdir().unwrap();
    let side = other.path().join("side");
    git(d, &["worktree", "add", "-q", "-b", "side", side.to_str().unwrap()]);

    assert!(hook_as(d, "a", "UserPromptSubmit", json!({ "session_title": "billing" })).is_null());
    assert!(hook_as(d, "a", "PreToolUse", write_call(d, "src/export/track.ts", MINE)).is_null());
    assert!(hook_as(d, "a", "PreToolUse", write_call(d, "src/export/track.ts", THEIRS)).is_null(), "its own claim");
    let held = claims(d);
    assert_eq!(held.len(), 1, "{held:?}");
    assert_eq!(
        (held[0]["scope"].as_str(), held[0]["reason"].as_str()),
        (Some(TRACK), Some("first edit: src/export/track.ts"))
    );

    let asked = hook_as(d, "b", "PreToolUse", write_call(&side, "src/export/track.ts", THEIRS));
    let (verdict, reason) = decision(&asked);
    assert_eq!(verdict, "ask");
    assert!(
        reason.contains(&format!("session 1 (\"billing\") claims {TRACK} (c1, first edit: src/export/track.ts")),
        "{reason}"
    );
    let again = hook_as(d, "b", "PreToolUse", write_call(&side, "src/export/track.ts", THEIRS));
    assert_eq!(decision(&again).0, "ask", "not written: the user did not allow it yet");

    put(&side, "src/export/track.ts", THEIRS);
    assert!(hook_as(d, "b", "PreToolUse", write_call(&side, "src/export/track.ts", MINE)).is_null(), "shared now");
    let held = claims(d);
    assert_eq!((held.len(), held[0]["shared"][0]["session"].as_str()), (1, Some("2")), "no claim of its own: {held:?}");
    let time = write_call(&side, "src/ui/time.ts", "export const time = 2;\n");
    assert!(hook_as(d, "b", "PreToolUse", time).is_null(), "other code of the same context is free");

    let told = hook_as(d, "a", "UserPromptSubmit", json!({}));
    assert!(context(&told).contains(&format!("the user let session 2 edit in your claim {TRACK} (c1)")), "{told}");
    assert!(hook_as(d, "a", "UserPromptSubmit", json!({})).is_null(), "told once");
    archagent(d, &["daemon", "stop"], "");
}

#[test]
fn with_deny_the_edit_is_refused_and_names_the_way_to_agree() {
    let tmp = repo();
    let d = tmp.path();
    put(d, "archagent.toml", &format!("{CONFIG}\n[claims]\non_conflict = \"deny\"\n"));
    git(d, &["commit", "-q", "-am", "deny"]);

    assert!(hook_as(d, "a", "PreToolUse", write_call(d, "src/export/track.ts", MINE)).is_null());
    put(d, ".git/claude/sessions/1.json", r#"{"sessionId":"a","name":"Billing work"}"#);
    let refused = hook_as(d, "b", "PreToolUse", write_call(d, "src/export/track.ts", THEIRS));
    let (verdict, reason) = decision(&refused);
    assert_eq!(verdict, "deny");
    assert!(
        reason.contains(&format!("session 1 (\"Billing work\") claims {TRACK}")) && reason.contains("SendMessage"),
        "{reason}"
    );
    put(d, "src/export/track.ts", THEIRS);
    let still = hook_as(d, "b", "PreToolUse", write_call(d, "src/export/track.ts", MINE));
    assert_eq!(decision(&still).0, "deny", "a refusal shares nothing");
    archagent(d, &["daemon", "stop"], "");
}

#[test]
fn a_claim_met_at_the_end_of_a_turn_is_told_once() {
    let tmp = repo();
    let d = tmp.path();
    assert!(hook_as(d, "a", "PreToolUse", write_call(d, "src/export/track.ts", MINE)).is_null());
    let other = tempfile::tempdir().unwrap();
    let side = other.path().join("side");
    git(d, &["worktree", "add", "-q", "-b", "side", side.to_str().unwrap()]);
    hook_as(&side, "b", "SessionStart", json!({ "source": "startup" }));
    put(&side, "src/export/track.ts", THEIRS);
    let first = hook_as(&side, "b", "Stop", json!({}));
    assert!(context(&first).contains(TRACK), "{first}");
    put(&side, "src/ui/time.ts", "export const time = 2;\n");
    let next = hook_as(&side, "b", "Stop", json!({}));
    assert!(!context(&next).contains(TRACK), "{next}");
    archagent(d, &["daemon", "stop"], "");
}

#[test]
fn a_cleared_conversation_holds_no_claim_until_it_is_resumed() {
    let tmp = repo();
    let d = tmp.path();
    assert!(hook_as(d, "a", "PreToolUse", write_call(d, "src/export/track.ts", MINE)).is_null());
    assert!(hook_as(d, "a", "SessionEnd", json!({ "reason": "other" })).is_null());
    assert_eq!(claims(d).len(), 1, "an exit is left to the daemon, which watches the process");

    assert!(hook_as(d, "a", "SessionEnd", json!({ "reason": "clear" })).is_null());
    assert!(claims(d).is_empty(), "{:?}", claims(d));
    assert!(hook_as(d, "a", "UserPromptSubmit", json!({})).is_null());
    assert_eq!(claims(d).len(), 1, "resumed, the session and its claim are back");

    assert!(hook_as(d, "a", "SessionEnd", json!({ "reason": "resume" })).is_null());
    assert!(hook_as(d, "b", "PreToolUse", write_call(d, "src/export/track.ts", THEIRS)).is_null());
    archagent(d, &["daemon", "stop"], "");
}
