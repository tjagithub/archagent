//! `hook claude` end to end: hook events on stdin, over a temporary git repository.

use std::io::Write;
use std::path::Path;
use std::process::{Command, Stdio};

use serde_json::{Value, json};

const CONFIG: &str = r#"
[[layer]]
name = "shared"
paths = ["src/shared/**"]

[[layer]]
name = "export"
paths = ["src/export/**"]
may_import = ["shared"]

[[layer]]
name = "ui"
paths = ["src/ui/**"]
may_import = ["shared", "export"]
"#;
const LEAK: &str = "import { time } from '../ui/time';\nexport const track = time;\n";
const CLEAN: &str = "export const track = 1;\n";

fn git(dir: &Path, args: &[&str]) {
    let user = ["-c", "user.name=t", "-c", "user.email=t@example.invalid", "-c", "commit.gpgsign=false"];
    let out = Command::new("git").current_dir(dir).args(user).args(args).output().unwrap();
    assert!(out.status.success(), "git {args:?}: {}", String::from_utf8_lossy(&out.stderr));
}

fn put(dir: &Path, path: &str, text: &str) {
    let p = dir.join(path);
    std::fs::create_dir_all(p.parent().unwrap()).unwrap();
    std::fs::write(p, text).unwrap();
}

fn repo() -> tempfile::TempDir {
    let tmp = tempfile::tempdir().unwrap();
    let d = tmp.path();
    git(d, &["init", "-q", "-b", "main"]);
    put(d, "archagent.toml", CONFIG);
    put(d, "src/ui/time.ts", "export const time = 1;\n");
    put(d, "src/export/track.ts", CLEAN);
    git(d, &["add", "archagent.toml", "src"]);
    git(d, &["commit", "-q", "-m", "base"]);
    tmp
}

fn archagent(dir: &Path, args: &[&str], stdin: &str) -> std::process::Output {
    let mut child = Command::new(env!("CARGO_BIN_EXE_archagent"))
        .args(args)
        .current_dir(dir)
        .env_remove("ARCHAGENT_SESSION")
        .env_remove("ARCHAGENT_NO_DAEMON")
        .env("CLAUDE_CODE_SESSION_ID", "hook-test")
        .env("CLAUDE_PID", std::process::id().to_string())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child.stdin.take().unwrap().write_all(stdin.as_bytes()).unwrap();
    child.wait_with_output().unwrap()
}

/// The hook's answer; null when it prints nothing.
fn hook(dir: &Path, daemon: bool, event: &str, more: Value) -> Value {
    let mut input = json!({ "hook_event_name": event, "session_id": "hook-test", "cwd": dir });
    input.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
    let args: &[&str] = if daemon { &["hook", "claude"] } else { &["--no-daemon", "hook", "claude"] };
    let out = archagent(dir, args, &input.to_string());
    assert_eq!(out.status.code(), Some(0), "{}", String::from_utf8_lossy(&out.stderr));
    if out.stdout.is_empty() { Value::Null } else { serde_json::from_slice(&out.stdout).unwrap() }
}

fn write_call(dir: &Path, path: &str, text: &str) -> Value {
    json!({ "tool_name": "Write", "tool_input": { "file_path": dir.join(path), "content": text } })
}

fn decision(answer: &Value) -> (&str, &str) {
    let out = &answer["hookSpecificOutput"];
    (out["permissionDecision"].as_str().unwrap(), out["permissionDecisionReason"].as_str().unwrap())
}

#[test]
fn the_intro_is_small_and_tells_layers_rules_and_messages() {
    let tmp = repo();
    for event in ["SessionStart", "SubagentStart"] {
        let answer = hook(tmp.path(), false, event, json!({ "source": "startup" }));
        assert_eq!(answer["hookSpecificOutput"]["hookEventName"], event);
        let text = answer["hookSpecificOutput"]["additionalContext"].as_str().unwrap();
        for part in ["- export (src/export/**): shared\n", "- shared (src/shared/**): nothing\n", "- layers: ", "`fix`"]
        {
            assert!(text.contains(part), "{part:?} is missing from:\n{text}");
        }
        assert!(text.find("- cycles").unwrap() < text.find("only warn").unwrap(), "import rules must pass by default");
        assert!(text.len() < 2500, "{} bytes", text.len());
    }
}

#[test]
fn an_edit_that_breaks_a_layer_is_refused_with_a_fix() {
    let tmp = repo();
    let d = tmp.path();
    let answer =
        hook(d, false, "PreToolUse", write_call(d, "src/export/new/list.ts", &LEAK.replace("../ui", "../../ui")));
    let (verdict, reason) = decision(&answer);
    assert_eq!(verdict, "deny");
    assert!(
        reason.contains("src/export/new/list.ts:1") && reason.contains("may both import (export, shared)"),
        "{reason}"
    );

    let replace = |old: &str| {
        let input = json!({ "file_path": d.join("src/export/track.ts"), "old_string": old, "new_string": LEAK });
        hook(d, false, "PreToolUse", json!({ "tool_input": input }))
    };
    assert_eq!(decision(&replace(CLEAN)).0, "deny");
    assert!(replace("not in the file").is_null(), "Claude Code reports an edit that does not apply");

    assert!(hook(d, false, "PreToolUse", write_call(d, "src/export/new/list.ts", CLEAN)).is_null());
    assert!(hook(d, false, "PreToolUse", write_call(d, "README.md", LEAK)).is_null());
    put(d, "src/export/track.ts", LEAK);
    let touched = write_call(d, "src/export/track.ts", &format!("{LEAK}export const b = 2;\n"));
    assert!(hook(d, false, "PreToolUse", touched).is_null(), "a file that breaks the rule already can be edited");
}

#[test]
fn the_user_decides_on_changes_to_the_rules() {
    let tmp = repo();
    let d = tmp.path();
    let loose = CONFIG.replace(r#"["shared"]"#, r#"["shared", "ui"]"#);
    let answer = hook(d, false, "PreToolUse", write_call(d, "archagent.toml", &loose));
    let (verdict, reason) = decision(&answer);
    assert_eq!(verdict, "ask");
    assert!(hook(d, false, "PreToolUse", write_call(d, "archagent.toml", CONFIG)).is_null(), "no change, no question");
    let shas = reason[reason.rfind('(').unwrap()..].trim_end_matches('.');

    assert!(hook(d, false, "Stop", json!({})).is_null());
    put(d, "archagent.toml", &loose);
    let note = hook(d, false, "Stop", json!({}));
    assert!(note["systemMessage"].as_str().unwrap().contains(shas), "{note} has not {shas}");
    git(d, &["checkout", "-q", "-b", "work"]);
    git(d, &["commit", "-q", "-am", "loosen"]);
    assert!(!hook(d, false, "Stop", json!({})).is_null(), "a commit on the branch does not hide it");
    std::fs::remove_file(d.join("archagent.toml")).unwrap();
    assert!(hook(d, false, "Stop", json!({}))["systemMessage"].as_str().unwrap().contains("deleted"));
}

#[test]
fn a_finding_stops_the_agent_once() {
    let tmp = repo();
    let d = tmp.path();
    put(d, "src/export/old.ts", LEAK);
    let intro = hook(d, true, "SessionStart", json!({ "source": "startup" }));
    assert!(intro["hookSpecificOutput"]["additionalContext"].as_str().unwrap().contains("1 findings that must pass"));
    let before = hook(d, true, "Stop", json!({}));
    assert!(before["decision"].is_null(), "a finding from before the session: {before}");

    put(d, "src/export/track.ts", "import './gone';\n");
    assert_eq!(decision(&hook(d, true, "PreToolUse", write_call(d, "src/export/a.ts", LEAK))).0, "deny");
    let first = hook(d, true, "Stop", json!({}));
    assert_eq!(first["decision"], "block");
    let reason = first["reason"].as_str().unwrap();
    assert!(reason.contains("unresolved") && !reason.contains("old.ts"), "{reason}");
    let second = hook(d, true, "Stop", json!({ "stop_hook_active": true }));
    assert!(
        second["decision"].is_null() && second["systemMessage"].as_str().unwrap().contains("still fails"),
        "{second}"
    );
    assert!(archagent(d, &["daemon", "stop"], "").status.success());

    assert_eq!(hook(d, false, "Stop", json!({}))["decision"], "block");
    assert!(hook(d, false, "Stop", json!({ "stop_hook_active": true })).is_null(), "without a daemon, once per turn");
}

#[test]
fn rules_that_hide_a_finding_do_not_let_it_pass() {
    let tmp = repo();
    let d = tmp.path();
    let loose = CONFIG.replace(r#"["shared"]"#, r#"["shared", "ui"]"#);
    let own_base = format!("{loose}\n[repo]\ntarget = \"work\"\n");
    let stopped = |daemon| {
        let answer = hook(d, daemon, "Stop", json!({}));
        assert_eq!(answer["decision"], "block", "{answer}");
        (answer["reason"].as_str().unwrap().to_string(), answer["systemMessage"].as_str().unwrap().to_string())
    };
    put(d, "archagent.toml", &loose);
    put(d, "src/export/old.ts", LEAK);
    let intro = hook(d, true, "SessionStart", json!({ "source": "startup" }));
    assert!(intro["hookSpecificOutput"]["additionalContext"].as_str().unwrap().contains("1 findings that must pass"));
    assert!(hook(d, true, "Stop", json!({}))["decision"].is_null(), "hidden before the session");
    put(d, "src/export/track.ts", LEAK);
    let (reason, note) = stopped(true);
    assert!(reason.contains("src/export/track.ts:1") && !reason.contains("old.ts"), "{reason}");
    assert!(note.contains("hides 2 findings"), "{note}");
    let again = hook(d, true, "Stop", json!({ "stop_hook_active": true }));
    assert!(again["decision"].is_null() && again["systemMessage"].as_str().unwrap().contains("hides 2"), "{again}");
    assert!(archagent(d, &["daemon", "stop"], "").status.success());

    git(d, &["checkout", "-q", "-b", "work"]);
    put(d, "archagent.toml", &own_base);
    git(d, &["commit", "-q", "-am", "a target that holds the new rules"]);
    assert!(stopped(false).0.contains("src/export/track.ts:1"), "the new file cannot choose its own base");
    put(d, "archagent.toml", "[[layer");
    let (reason, note) = stopped(false);
    assert!(reason.contains("src/export/track.ts:1") && note.contains("not checked: invalid"), "{reason}\n{note}");
    std::fs::remove_file(d.join("archagent.toml")).unwrap();
    assert!(stopped(false).0.contains("→ deleted"));
    put(d, "archagent.toml", &format!("# a comment\n{CONFIG}"));
    assert!(!stopped(false).0.contains("still refuse"), "the new rules report it themselves");
}

#[test]
fn work_committed_to_the_base_branch_is_still_checked() {
    let tmp = repo();
    let d = tmp.path();
    let blocked = || {
        let answer = hook(d, true, "Stop", json!({}));
        assert_eq!(answer["decision"], "block", "{answer}");
        answer["reason"].as_str().unwrap().to_string()
    };
    hook(d, true, "SessionStart", json!({ "source": "startup" }));
    put(d, "src/export/track.ts", LEAK);
    git(d, &["commit", "-q", "-am", "straight to main"]);
    assert!(blocked().contains("src/export/track.ts:1"));

    git(d, &["checkout", "-q", "-b", "work"]);
    put(d, "archagent.toml", &CONFIG.replace(r#"["shared"]"#, r#"["shared", "ui"]"#));
    put(d, "src/export/list.ts", LEAK);
    git(d, &["add", "archagent.toml", "src"]);
    git(d, &["commit", "-q", "-m", "loosen"]);
    git(d, &["checkout", "-q", "main"]);
    git(d, &["merge", "-q", "--ff-only", "work"]);
    let reason = blocked();
    assert!(reason.contains("still refuse") && reason.contains("src/export/list.ts:1"), "{reason}");

    std::fs::remove_file(d.join("archagent.toml")).unwrap();
    git(d, &["commit", "-q", "-am", "no rules"]);
    let gone = hook(d, true, "Stop", json!({}));
    assert!(gone["systemMessage"].as_str().unwrap().contains("→ deleted"), "{gone}");
    assert!(archagent(d, &["daemon", "stop"], "").status.success());
}

#[test]
fn other_places_and_errors_never_block() {
    let tmp = repo();
    let d = tmp.path();
    let out = archagent(d, &["hook", "claude"], "not json");
    assert_eq!(out.status.code(), Some(1), "exit 2 would block the agent");
    assert!(hook(d, false, "PostToolUse", json!({})).is_null());

    let plain = tempfile::tempdir().unwrap();
    for event in ["SessionStart", "Stop"] {
        assert!(hook(plain.path(), false, event, json!({})).is_null(), "{event} outside a repository");
    }
    git(plain.path(), &["init", "-q", "-b", "main"]);
    for event in ["SessionStart", "Stop"] {
        assert!(hook(plain.path(), true, event, json!({})).is_null(), "{event} without rules");
    }
    assert!(!plain.path().join(".git/archagent").exists(), "a repository without rules gets no daemon");
    assert!(hook(d, false, "PreToolUse", write_call(plain.path(), "src/export/a.ts", LEAK)).is_null());
}
