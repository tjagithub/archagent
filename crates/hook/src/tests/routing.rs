//! Hook event routing as a state machine: each event name, with a session told of joined claims or not.

use std::path::Path;
use std::sync::Arc;

use archagent_core::Compared;
use archagent_core::claims::Joined;
use archagent_engine::{CheckOutput, Engine, Hidden};
use serde_json::{Value, json};

use super::support::{Dir, MockPort, port, sample};
use crate::{Port, answer, route};

fn joined() -> Joined {
    Joined { claim: "c1".into(), scope: "src/**".into(), session: "s2".into(), title: Some("other".into()) }
}

// What each event leads to: (event, routed, port calls it makes, the answer's shape).
#[derive(Debug, PartialEq)]
enum Shape {
    None,
    Intro { note: bool },
    Told,
    Denied,
}

fn shape(v: &Option<Value>) -> Shape {
    let Some(v) = v else { return Shape::None };
    let out = &v["hookSpecificOutput"];
    match (out["permissionDecision"].as_str(), out["additionalContext"].as_str()) {
        (Some("deny"), _) => Shape::Denied,
        (_, Some(t)) if t.starts_with("archagent checks") => Shape::Intro { note: v.get("systemMessage").is_some() },
        (_, Some(t)) if t.starts_with("archagent: the user let") => Shape::Told,
        _ => panic!("unexpected answer {v}"),
    }
}

fn event(d: &Dir, name: &str, edit: bool) -> Value {
    let mut e = json!({ "hook_event_name": name, "cwd": d.0, "source": "startup" });
    if edit {
        e["tool_input"] = json!({ "file_path": d.0.join("src/a.rs"), "content": "x" });
    }
    e
}

#[test]
fn hook_event_routing_machine_walks_every_event() {
    let d = Dir::repo(&[("archagent.toml", "")]);
    let cases: [(&str, bool, bool, Shape); 7] = [
        ("SessionStart", true, true, Shape::Intro { note: true }),
        ("SubagentStart", true, true, Shape::Intro { note: false }),
        ("UserPromptSubmit", true, true, Shape::Told),
        ("PreToolUse", true, true, Shape::Told),
        ("Stop", true, false, Shape::None),
        ("PostToolUse", false, false, Shape::None),
        ("", false, false, Shape::None),
    ];
    for (name, routed, told, want) in cases {
        let e = event(&d, name, name == "PreToolUse");
        assert_eq!(route(&e).is_some(), routed, "{name} routed");
        if routed {
            assert_eq!(route(&e).unwrap(), d.0, "{name} routes to the worktree");
        }
        let mut p = port();
        p.expect_enter().returning(|_| Ok(0));
        p.expect_check_edit().returning(|_, _, _| Ok(vec![]));
        p.expect_claim_edit().returning(|_, _, _| Ok(vec![]));
        p.expect_worktrees().returning(|_| Ok(vec![]));
        p.expect_hidden().returning(|_, _| Ok(None));
        p.expect_next().returning(|_, _| Ok(None));
        p.expect_joined().times(usize::from(told)).returning(|| Ok(vec![joined()]));
        let got = answer(&e, &mut p).unwrap();
        assert_eq!(shape(&got), want, "{name}: {got:?}");
        if told && want != Shape::Told {
            let text = got.unwrap()["hookSpecificOutput"]["additionalContext"].as_str().unwrap().to_owned();
            assert!(text.contains("\narchagent: the user let session s2 (\"other\")"), "{name}: {text}");
        }
    }
}

#[test]
fn routing_needs_a_hook_event_and_a_place() {
    let outside = Dir::new();
    for name in ["SessionStart", "SubagentStart", "UserPromptSubmit", "Stop"] {
        assert_eq!(route(&json!({ "hook_event_name": name, "cwd": outside.0 })), None, "{name} outside a repository");
    }
    let edit =
        |file: Value| json!({ "hook_event_name": "PreToolUse", "cwd": "/", "tool_input": { "file_path": file } });
    assert_eq!(route(&edit(json!(outside.0.join("a.rs")))), None, "an edit outside a repository");
    assert_eq!(route(&edit(json!("no/such/relative.rs"))), None, "a relative path that does not exist");
    assert_eq!(route(&json!({ "hook_event_name": "PreToolUse", "cwd": "/" })), None, "no file");
    assert_eq!(route(&json!({ "cwd": "/" })), None, "no event name");
}

#[test]
fn a_denied_edit_keeps_its_reason_and_gains_the_joined_line() {
    let d = Dir::repo(&[("archagent.toml", "")]);
    let mut p = MockPort::new();
    p.expect_check_edit().returning(|_, _, _| Ok(vec![sample()]));
    p.expect_joined().returning(|| Ok(vec![joined()]));
    let got = answer(&event(&d, "PreToolUse", true), &mut p).unwrap().unwrap();
    assert_eq!(got["hookSpecificOutput"]["permissionDecision"], "deny");
    let text = got["hookSpecificOutput"]["additionalContext"].as_str().unwrap();
    assert!(text.starts_with("archagent: the user let session s2"), "no context before, so no blank line: {text}");
}

#[test]
fn a_failed_title_or_joined_list_is_only_logged() {
    let d = Dir::repo(&[("archagent.toml", "")]);
    for (title, title_ok, joined_ok) in [(true, false, true), (true, true, false), (false, true, false)] {
        let mut p = MockPort::new();
        let calls = usize::from(title);
        p.expect_titled().times(calls).returning(move |_| if title_ok { Ok(()) } else { Err(anyhow::anyhow!("t")) });
        p.expect_joined().returning(move || if joined_ok { Ok(vec![]) } else { Err(anyhow::anyhow!("j")) });
        let mut e = event(&d, "UserPromptSubmit", false);
        if title {
            e["session_title"] = json!("my task");
        }
        assert_eq!(answer(&e, &mut p).unwrap(), None, "title {title} ok {title_ok}, joined ok {joined_ok}");
    }
}

/// A port that keeps the trait's defaults for claims, joined sessions and titles.
struct Bare;

impl Port for Bare {
    fn engine(&mut self, root: &Path) -> anyhow::Result<Arc<Engine>> {
        Ok(Arc::new(Engine::open(root)?))
    }
    fn enter(&mut self, _: &Path) -> anyhow::Result<usize> {
        Ok(0)
    }
    fn check_edit(&mut self, _: &Path, _: &str, _: &str) -> anyhow::Result<Vec<Compared>> {
        Ok(vec![])
    }
    fn worktrees(&mut self, _: &Path) -> anyhow::Result<Vec<std::path::PathBuf>> {
        Ok(vec![])
    }
    fn next(&mut self, _: &Path, _: bool) -> anyhow::Result<Option<CheckOutput>> {
        Ok(None)
    }
    fn hidden(&mut self, _: &Path, _: bool) -> anyhow::Result<Option<Hidden>> {
        Ok(None)
    }
}

#[test]
fn the_port_defaults_claim_nothing_join_no_one_and_keep_no_title() {
    let mut p = Bare;
    assert!(p.claim_edit(Path::new("/"), "a.rs", "x").unwrap().is_empty());
    assert!(p.joined().unwrap().is_empty());
    p.titled("t").unwrap();
    let d = Dir::repo(&[("archagent.toml", "")]);
    let mut e = event(&d, "PreToolUse", true);
    e["session_title"] = json!("t");
    assert_eq!(answer(&e, &mut p).unwrap(), None, "a free edit through the defaults");
}
