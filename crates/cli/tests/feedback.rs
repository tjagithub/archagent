//! What the user reads from `hook claude`, and the worktrees and builds it must not miss.

mod common;

use std::fs::File;
use std::path::Path;
use std::time::{Duration, SystemTime};

use common::*;
use serde_json::{Value, json};

fn note(answer: &Value) -> &str {
    answer["systemMessage"].as_str().unwrap_or_else(|| panic!("no note for the user in {answer}"))
}

fn stop(dir: &Path) -> Value {
    hook(dir, true, "Stop", json!({}))
}

/// A function over the default complexity budget.
fn tangled() -> String {
    let open: String = (0..8).map(|n| format!("if (a > {n}) {{ ")).collect();
    format!("export function tangled(a: number) {{ {open}return 1; {}return 0; }}\n", "} ".repeat(8))
}

#[test]
fn the_user_reads_the_rules_and_the_result_of_each_turn_with_changes() {
    let tmp = repo();
    let d = tmp.path();
    let intro = hook(d, true, "SessionStart", json!({ "source": "startup" }));
    assert!(note(&intro).starts_with("archagent: 3 layers, ") && note(&intro).contains("must pass"), "{intro}");
    for (event, source) in [("SessionStart", "compact"), ("SubagentStart", "")] {
        assert!(hook(d, true, event, json!({ "source": source }))["systemMessage"].is_null(), "{event} {source}");
    }
    assert!(stop(d).is_null(), "nothing changed");

    put(d, "src/shared/a.ts", "export const a = 1;\n");
    assert_eq!(note(&stop(d)), "archagent: 1 file changed, no new findings");
    assert!(stop(d).is_null(), "the same files as at the stop before");

    put(d, "src/shared/b.ts", &tangled());
    let warned = stop(d);
    assert!(warned["decision"].is_null(), "a warning does not block: {warned}");
    assert!(
        note(&warned).contains("2 files changed, 1 new warning, sent to the agent\n  src/shared/b.ts:1  "),
        "{warned}"
    );
    put(d, "src/shared/a.ts", "export const a = 2;\n");
    let after = stop(d);
    assert!(note(&after).contains("nothing new (1 reported before)\n  src/shared/b.ts:1  "), "{after}");

    let refused = hook(d, true, "PreToolUse", write_call(d, "src/export/a.ts", LEAK));
    assert!(note(&refused).contains("refused an edit: src/export/a.ts:1  "), "{refused}");
    put(d, "src/export/track.ts", "import './gone';\n");
    let blocked = stop(d);
    assert_eq!(blocked["decision"], "block");
    assert!(note(&blocked).contains("1 finding that must pass, sent back to the agent\n  src/export/track.ts:1  "));
    assert!(archagent(d, &["daemon", "stop"], "").status.success());
}

#[test]
fn the_stop_checks_every_worktree_the_session_edits() {
    let tmp = repo();
    let d = tmp.path();
    let outside = tempfile::tempdir().unwrap();
    let w = outside.path().join("feature");
    git(d, &["worktree", "add", "-q", "-b", "feature", w.to_str().unwrap()]);
    hook(d, true, "SessionStart", json!({ "source": "startup" }));
    put(&w, "src/export/old.ts", "import './before';\n");
    let outside_edits = stop(d);
    assert!(
        note(&outside_edits).contains("feature: changed, though not by an edit of this session"),
        "{outside_edits}"
    );
    assert!(outside_edits["decision"].is_null(), "not held against the agent: {outside_edits}");

    assert!(hook(d, true, "PreToolUse", write_call(&w, "src/export/new.ts", CLEAN)).is_null());
    assert!(stop(d).is_null(), "nothing changed there since the session came");
    put(&w, "src/export/new.ts", "import './gone';\n");
    let blocked = stop(d);
    let reason = blocked["reason"].as_str().unwrap();
    assert!(reason.contains("feature:\n") && reason.contains("new.ts:1") && !reason.contains("old.ts"), "{reason}");
    assert!(note(&blocked).starts_with("archagent: feature: 2 files changed, 1 finding"), "{blocked}");

    put(d, "src/shared/a.ts", "export const a = 1;\n");
    put(&w, "src/export/new.ts", CLEAN);
    let both = stop(d);
    assert_eq!(note(&both).lines().filter(|l| !l.starts_with("  ")).count(), 2, "{both}");
    std::fs::remove_dir_all(&w).unwrap();
    assert!(stop(d).is_null(), "a worktree that is gone");
    assert!(archagent(d, &["daemon", "stop"], "").status.success());
}

#[test]
fn a_new_build_at_the_same_path_replaces_the_daemon() {
    let tmp = repo();
    let d = tmp.path();
    let bin = tempfile::tempdir().unwrap();
    let exe = bin.path().join("archagent");
    let install = |age: u64| {
        let next = bin.path().join("next");
        std::fs::copy(env!("CARGO_BIN_EXE_archagent"), &next).unwrap();
        File::options()
            .append(true)
            .open(&next)
            .unwrap()
            .set_modified(SystemTime::now() - Duration::from_secs(age))
            .unwrap();
        std::fs::rename(&next, &exe).unwrap();
    };
    let pid = || {
        assert!(run(&exe, d, &["check", "run"], "").status.success());
        let out = run(&exe, d, &["--json", "daemon", "status"], "");
        serde_json::from_slice::<Value>(&out.stdout).unwrap()["pid"].as_u64().unwrap()
    };
    install(100);
    let first = pid();
    assert_eq!(pid(), first, "the same build keeps its daemon");
    install(50);
    let second = pid();
    assert_ne!(second, first, "the old daemon still runs");
    assert!(run(&exe, d, &["daemon", "stop"], "").status.success());
}
