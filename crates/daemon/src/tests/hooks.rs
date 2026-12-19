//! Hook events whose session the daemon does not know: the whole check answers instead of what was not sent yet.

use serde_json::{Value, json};

use super::repo::{LEAK, Repo, git};
use crate::hooks::claude;
use crate::lock;
use crate::state::Asked;

fn hook(r: &Repo, session: Option<&str>, event: &str, more: Value) -> Value {
    let mut input = json!({ "hook_event_name": event, "session_id": "s", "cwd": r.dir });
    input.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
    claude(&r.state, json!({ "dir": r.dir, "session": session, "event": input })).unwrap()
}

fn stop(r: &Repo, session: Option<&str>, again: bool) -> Value {
    hook(r, session, "Stop", json!({ "stop_hook_active": again }))
}

#[test]
fn a_turn_without_a_known_session_is_held_by_the_whole_check_once() {
    let r = Repo::new();
    for session in [None, Some("99")] {
        assert!(stop(&r, session, false)["decision"].is_null(), "{session:?}: nothing to hold");
    }
    r.put("src/domain/leak.ts", LEAK);
    for session in [None, Some("99")] {
        let held = stop(&r, session, false);
        assert!(held["decision"] == "block", "{session:?}: {held}");
        assert!(held["reason"].as_str().unwrap().contains("src/domain/leak.ts"), "{held}");
        assert!(stop(&r, session, true)["decision"].is_null(), "{session:?}: the turn may end the second time");
    }
}

#[test]
fn an_edit_without_a_session_is_judged_but_claims_nothing() {
    let r = Repo::new();
    let write = |text: &str| {
        let input = json!({ "file_path": r.dir.join("src/domain/new.ts"), "content": text });
        hook(&r, None, "PreToolUse", json!({ "tool_name": "Write", "tool_input": input }))
    };
    let refused = write(LEAK);
    assert_eq!(refused["hookSpecificOutput"]["permissionDecision"], "deny", "{refused}");
    assert!(write("export const fine = 1;\n").is_null());
    assert!(r.state.store.claims(false).unwrap().is_empty());
}

#[test]
fn an_allowed_edit_of_an_unknown_session_does_not_stop_the_hook() {
    let r = Repo::new();
    let file = r.dir.join("src/domain/order.ts");
    let asked = Asked { before: None, after: crate::conflicts::digest(&std::fs::read(&file).unwrap()), file };
    lock(&r.state.asked).insert(("99".into(), "c1".into()), asked);
    r.put("src/domain/leak.ts", LEAK);
    assert_eq!(stop(&r, Some("99"), false)["decision"], "block");
    assert!(lock(&r.state.asked).is_empty());
}

#[test]
fn only_a_known_session_takes_the_title_the_user_gave() {
    let r = Repo::new();
    let id = r.session();
    for session in [None, Some("99"), Some(&*id)] {
        assert!(hook(&r, session, "UserPromptSubmit", json!({ "session_title": "parser" })).is_null());
        let title = r.state.store.session(&id).unwrap().title;
        assert_eq!(title.as_deref(), (session == Some(&id)).then_some("parser"), "{session:?}");
    }
}

#[test]
fn a_worktree_without_rules_is_entered_with_nothing_to_report() {
    let r = Repo::new();
    let id = r.session();
    git(&r.dir, &["rm", "-q", "archagent.toml"]);
    git(&r.dir, &["commit", "-q", "-m", "no rules"]);
    r.put("src/domain/leak.ts", LEAK);
    assert_eq!(crate::findings::enter(&r.state, &id, &r.dir).unwrap(), 0);
}
