//! Every way a PreToolUse edit ends: no answer, a question, a refusal or an error.

use archagent_core::claims::Holder;
use serde_json::{Value, json};

use super::support::{Dir, MockPort, port, sample};
use crate::{ToolInput, answer, proposed};

fn quiet(mut p: MockPort) -> MockPort {
    p.expect_joined().returning(|| Ok(vec![]));
    p
}

fn edit(input: Value) -> Value {
    json!({ "hook_event_name": "PreToolUse", "cwd": "/", "tool_input": input })
}

fn holder(d: &Dir) -> Holder {
    let (claim, scope, session, worktree) = ("c1".into(), "src/**".into(), "s1".into(), d.0.clone());
    Holder { claim, scope, session, title: None, worktree, since: 0, reason: Some("login".into()) }
}

#[test]
fn an_edit_gets_no_answer_without_a_file_a_repository_rules_or_a_text() {
    let ruled = Dir::repo(&[("archagent.toml", ""), ("src/a.rs", "abc")]);
    let (bare, outside) = (Dir::repo(&[]), Dir::new());
    let a = ruled.0.join("src/a.rs");
    for (why, input) in [
        ("no file", json!({ "content": "x" })),
        ("outside a repository", json!({ "file_path": outside.0.join("a.rs"), "content": "x" })),
        ("no rules", json!({ "file_path": bare.0.join("a.rs"), "content": "x" })),
        ("no text", json!({ "file_path": a })),
        ("an old string without a new one", json!({ "file_path": a, "old_string": "a" })),
        ("a new string without an old one", json!({ "file_path": a, "new_string": "a" })),
        ("an old string not in the file", json!({ "file_path": a, "old_string": "zz", "new_string": "a" })),
        (
            "a file that is not there",
            json!({ "file_path": ruled.0.join("b.rs"), "old_string": "a", "new_string": "b" }),
        ),
    ] {
        let mut p = MockPort::new();
        p.expect_check_edit().never();
        assert_eq!(answer(&edit(input), &mut quiet(p)).unwrap(), None, "{why}");
    }
}

#[test]
fn proposed_edits_follow_str_replace() {
    let d = Dir::new();
    let file = d.0.join("f.txt");
    std::fs::write(&file, "aXa").unwrap();
    let t = |old: Option<&str>, new: Option<&str>, all: bool| ToolInput {
        file_path: None,
        content: None,
        old_string: old.map(Into::into),
        new_string: new.map(Into::into),
        replace_all: all,
    };
    assert_eq!(proposed(&file, &t(Some("a"), Some("b"), false)).as_deref(), Some("bXa"));
    assert_eq!(proposed(&file, &t(Some("a"), Some("b"), true)).as_deref(), Some("bXb"));
    assert_eq!(proposed(&file, &t(Some(""), Some("new"), false)).as_deref(), Some("new"));
    assert_eq!(proposed(&file, &t(Some("q"), Some("b"), false)), None);
    assert_eq!(proposed(&file, &t(None, Some("b"), false)), None);
    assert_eq!(proposed(&file, &t(Some("a"), None, false)), None);
    assert_eq!(proposed(&d.0.join("gone"), &t(Some("a"), Some("b"), false)), None);
}

#[test]
fn port_errors_on_an_edit_are_errors_of_the_answer() {
    let d = Dir::repo(&[("archagent.toml", "")]);
    let e = edit(json!({ "file_path": d.0.join("src/a.rs"), "content": "x" }));
    let mut p = MockPort::new();
    p.expect_check_edit().returning(|_, _, _| Err(anyhow::anyhow!("check failed")));
    assert_eq!(answer(&e, &mut quiet(p)).unwrap_err().to_string(), "check failed");

    let mut p = MockPort::new();
    p.expect_check_edit().returning(|_, _, _| Ok(vec![]));
    p.expect_claim_edit().returning(|_, _, _| Err(anyhow::anyhow!("claim failed")));
    assert_eq!(answer(&e, &mut quiet(p)).unwrap_err().to_string(), "claim failed");

    let (mut p, h) = (MockPort::new(), holder(&d));
    p.expect_check_edit().returning(|_, _, _| Ok(vec![]));
    p.expect_claim_edit().returning(move |_, _, _| Ok(vec![h.clone()]));
    p.expect_engine().returning(|_| Err(anyhow::anyhow!("no engine")));
    assert_eq!(answer(&e, &mut quiet(p)).unwrap_err().to_string(), "no engine");
}

#[test]
fn a_claim_conflict_follows_on_conflict() {
    for (config, want) in
        [("", "ask"), ("[claims]\non_conflict = \"ask\"\n", "ask"), ("[claims]\non_conflict = \"deny\"\n", "deny")]
    {
        let d = Dir::repo(&[("archagent.toml", config)]);
        let (mut p, h) = (port(), holder(&d));
        p.expect_check_edit().returning(|_, _, _| Ok(vec![]));
        p.expect_claim_edit().returning(move |_, _, _| Ok(vec![h.clone()]));
        let e = edit(json!({ "file_path": d.0.join("src/a.rs"), "content": "x" }));
        let got = answer(&e, &mut quiet(p)).unwrap().unwrap();
        assert_eq!(got["hookSpecificOutput"]["permissionDecision"], want, "{config}");
        assert!(got.get("systemMessage").is_none());
    }
}

#[test]
fn a_refusal_lists_every_finding_and_names_the_first_to_the_user() {
    let d = Dir::repo(&[("archagent.toml", "")]);
    let mut second = sample();
    (second.finding.line, second.finding.message) = (9, "a imports c".into());
    let mut p = MockPort::new();
    p.expect_check_edit().returning(move |_, _, _| Ok(vec![sample(), second.clone()]));
    let e = edit(json!({ "file_path": d.0.join("src/new/a.rs"), "content": "x" }));
    let got = answer(&e, &mut quiet(p)).unwrap().unwrap();
    let reason = got["hookSpecificOutput"]["permissionDecisionReason"].as_str().unwrap();
    assert!(reason.contains("src/a.rs:4  a imports b") && reason.contains("src/a.rs:9  a imports c"), "{reason}");
    assert_eq!(
        got["systemMessage"], "archagent refused an edit: src/new/a.rs:4  a imports b [forbidden-layer-imports]",
        "the edited path"
    );
}
