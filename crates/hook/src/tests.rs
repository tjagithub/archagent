//! The hook's answer to each event, through a mocked `Port` and real git repositories.

mod edit;
mod routing;
mod start;
pub(crate) mod support;

use archagent_core::claims::{Holder, Joined};
use proptest::prelude::*;
use serde_json::{Value, json};

use crate::{ToolInput, answer, decide, proposed, route};
use support::{Dir, MockPort, port, sample};

fn quiet(mut p: MockPort) -> MockPort {
    p.expect_joined().returning(|| Ok(vec![]));
    p
}

fn edit_event(file: &std::path::Path, content: &str) -> Value {
    json!({ "hook_event_name": "PreToolUse", "cwd": "/", "tool_input": { "file_path": file, "content": content } })
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(64))]

    #[test]
    fn an_edit_proposes_what_str_replace_would_write(
        text in "[ab\\n]{0,24}", old in "[ab]{1,3}", new in "[abc]{0,3}", all in any::<bool>(),
    ) {
        let d = Dir::new();
        let file = d.0.join("f.txt");
        std::fs::write(&file, &text).unwrap();
        let t = ToolInput { file_path: None, content: None, old_string: Some(old.clone()), new_string: Some(new.clone()), replace_all: all };
        let want = text.contains(&old).then(|| if all { text.replace(&old, &new) } else { text.replacen(&old, &new, 1) });
        prop_assert_eq!(proposed(&file, &t), want);
    }

    #[test]
    fn whole_content_or_an_empty_old_string_wins_without_reading(content in prop::option::of("[a-z]{0,8}"), new in "[a-z]{0,8}") {
        let t = ToolInput { file_path: None, content: content.clone(), old_string: Some(String::new()), new_string: Some(new.clone()), replace_all: false };
        prop_assert_eq!(proposed(std::path::Path::new("/no/such/file"), &t), Some(content.unwrap_or(new)));
    }

    #[test]
    fn route_never_panics_and_ignores_unknown_events(name in "[A-Za-z]{0,16}", cwd in "[a-z/]{0,12}") {
        let event = json!({ "hook_event_name": name, "cwd": cwd });
        let known = ["SessionStart", "SubagentStart", "UserPromptSubmit", "Stop", "PreToolUse"];
        if !known.contains(&name.as_str()) {
            prop_assert_eq!(route(&event), None);
        }
    }
}

#[test]
fn a_decision_carries_the_pre_tool_use_shape() {
    let v = decide("deny", "why");
    assert_eq!(
        v,
        json!({ "hookSpecificOutput": {
        "hookEventName": "PreToolUse", "permissionDecision": "deny", "permissionDecisionReason": "why" } })
    );
}

#[test]
fn what_is_not_a_hook_event_is_an_error_and_an_unknown_event_gets_no_answer() {
    assert!(answer(&json!({ "x": 1 }), &mut MockPort::new()).is_err());
    assert!(route(&json!("text")).is_none());
    let mut p = MockPort::new();
    p.expect_titled().withf(|t| t == "my task").times(1).returning(|_| Ok(()));
    let event = json!({ "hook_event_name": "Notification", "cwd": "/", "session_title": "my task" });
    assert_eq!(answer(&event, &mut p).unwrap(), None);
}

#[test]
fn joined_sessions_are_told_on_the_next_prompt() {
    let mut p = MockPort::new();
    let j = Joined { claim: "c1".into(), scope: "src/**".into(), session: "s2".into(), title: None };
    p.expect_joined().times(1).returning(move || Ok(vec![j.clone()]));
    let got = answer(&json!({ "hook_event_name": "UserPromptSubmit", "cwd": "/" }), &mut p).unwrap().unwrap();
    assert_eq!(got["hookSpecificOutput"]["hookEventName"], "UserPromptSubmit");
    let text = got["hookSpecificOutput"]["additionalContext"].as_str().unwrap();
    assert!(text.starts_with("archagent: the user let session s2 edit in your claim src/** (c1)."), "{text}");
}

#[test]
fn an_edit_that_breaks_a_rule_is_refused_with_its_finding() {
    let d = Dir::repo(&[("archagent.toml", "")]);
    let mut p = MockPort::new();
    p.expect_check_edit()
        .withf(|_, path, text| path == "src/a.rs" && text == "x")
        .returning(|_, _, _| Ok(vec![sample()]));
    p.expect_claim_edit().never();
    let got = answer(&edit_event(&d.0.join("src/a.rs"), "x"), &mut quiet(p)).unwrap().unwrap();
    assert_eq!(got["hookSpecificOutput"]["permissionDecision"], "deny");
    assert!(
        got["hookSpecificOutput"]["permissionDecisionReason"]
            .as_str()
            .unwrap()
            .contains("  src/a.rs:4  a imports b [forbidden-layer-imports]\n")
    );
    assert_eq!(got["systemMessage"], "archagent refused an edit: src/a.rs:4  a imports b [forbidden-layer-imports]");
}

#[test]
fn an_edit_in_another_sessions_claim_asks_the_user() {
    let d = Dir::repo(&[("archagent.toml", "")]);
    let mut p = port();
    p.expect_check_edit().returning(|_, _, _| Ok(vec![]));
    let h = Holder {
        claim: "c9".into(),
        scope: "src/**".into(),
        session: "s1".into(),
        title: Some("login".into()),
        worktree: d.0.clone(),
        since: 0,
        reason: None,
    };
    p.expect_claim_edit().times(1).returning(move |_, _, _| Ok(vec![h.clone()]));
    let got = answer(&edit_event(&d.0.join("src/a.rs"), "x"), &mut quiet(p)).unwrap().unwrap();
    assert_eq!(got["hookSpecificOutput"]["permissionDecision"], "ask");
    let reason = got["hookSpecificOutput"]["permissionDecisionReason"].as_str().unwrap();
    assert!(reason.contains("session s1 (\"login\") claims src/** (c9"), "{reason}");
}

#[test]
fn a_free_edit_and_an_edit_outside_the_rules_get_no_answer() {
    let d = Dir::repo(&[("archagent.toml", "")]);
    let mut p = MockPort::new();
    p.expect_check_edit().returning(|_, _, _| Ok(vec![]));
    p.expect_claim_edit().returning(|_, _, _| Ok(vec![]));
    assert_eq!(answer(&edit_event(&d.0.join("a.rs"), "x"), &mut quiet(p)).unwrap(), None);
    let bare = Dir::repo(&[]);
    let mut p = MockPort::new();
    p.expect_check_edit().never();
    assert_eq!(answer(&edit_event(&bare.0.join("a.rs"), "x"), &mut quiet(p)).unwrap(), None);
}

#[test]
fn a_changed_rules_file_is_for_the_user_to_decide() {
    let d = Dir::repo(&[("archagent.toml", "")]);
    let rules = d.0.join("archagent.toml");
    let got = answer(&edit_event(&rules, "[modules]\n"), &mut quiet(MockPort::new())).unwrap().unwrap();
    assert_eq!(got["hookSpecificOutput"]["permissionDecision"], "ask");
    assert_eq!(answer(&edit_event(&rules, ""), &mut quiet(MockPort::new())).unwrap(), None, "the same rules");
}

fn start(d: &Dir, event: &str, source: &str, open: usize) -> Value {
    let mut p = port();
    p.expect_enter().times(1).returning(move |_| Ok(open));
    let e = json!({ "hook_event_name": event, "cwd": d.0, "source": source });
    answer(&e, &mut quiet(p)).unwrap().unwrap()
}

#[test]
fn a_session_start_explains_the_rules_and_counts_open_findings() {
    let d = Dir::repo(&[("archagent.toml", "[[layer]]\nname = \"core\"\npaths = [\"src/**\"]\n")]);
    let got = start(&d, "SessionStart", "startup", 3);
    let text = got["hookSpecificOutput"]["additionalContext"].as_str().unwrap();
    assert!(
        text.contains("- core (src/**): nothing\n") && text.contains("3 findings that must pass were on this branch")
    );
    assert!(got["systemMessage"].as_str().unwrap().ends_with("; 3 open from before"));
    assert!(start(&d, "SessionStart", "compact", 0).get("systemMessage").is_none(), "not repeated after compaction");
    let sub = start(&d, "SubagentStart", "", 0);
    assert!(sub.get("systemMessage").is_none() && sub["hookSpecificOutput"]["hookEventName"] == "SubagentStart");
}

#[test]
fn a_session_without_rules_anywhere_only_hears_the_suggestion() {
    let d = Dir::repo(&[]);
    let mut p = MockPort::new();
    p.expect_enter().never();
    let e = json!({ "hook_event_name": "SessionStart", "cwd": d.0 });
    let got = answer(&e, &mut quiet(p)).unwrap().unwrap();
    assert_eq!(got["systemMessage"], "archagent: no rules here; archagent init --dry-run proposes some");
    assert!(got.get("hookSpecificOutput").is_none());
}
