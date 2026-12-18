//! A session start for each place: no repository, rules here, rules only on the base branch, none at all.

use serde_json::{Value, json};

use super::support::{Dir, MockPort, port};
use crate::{answer, hidden_at_base, ruled_at_base, rules, run};

const RULES: &str = "[[layer]]\nname = \"core\"\npaths = [\"src/**\"]\n";

fn start(d: &std::path::Path, mut p: MockPort) -> Option<Value> {
    p.expect_joined().returning(|| Ok(vec![]));
    answer(&json!({ "hook_event_name": "SessionStart", "cwd": d, "source": "startup" }), &mut p).unwrap()
}

/// A repository with rules on main whose worktree deleted them.
fn ruled_only_at_base() -> Dir {
    let d = Dir::repo(&[("archagent.toml", RULES)]);
    std::fs::remove_file(d.0.join("archagent.toml")).unwrap();
    d
}

#[test]
fn a_session_enters_only_where_rules_are_here_or_on_the_base_branch() {
    let (here, base, none, outside) =
        (Dir::repo(&[("archagent.toml", RULES)]), ruled_only_at_base(), Dir::repo(&[]), Dir::new());
    // (place, rules here, rules at base, enters, answers)
    for (d, here, at_base, enters, answers) in
        [(&here.0, true, false, true, true), (&base.0, false, true, true, false), (&none.0, false, false, false, false)]
    {
        assert_eq!((rules(d).is_some(), ruled_at_base(d)), (here, at_base), "{}", d.display());
        let mut p = port();
        p.expect_enter().times(usize::from(enters)).returning(|_| Ok(0));
        assert_eq!(start(d, p).is_some(), answers, "{}", d.display());
    }
    let mut p = MockPort::new();
    p.expect_enter().never();
    assert_eq!(start(&outside.0, p), None, "outside a repository");
}

#[test]
fn a_failed_enter_counts_no_open_findings() {
    let d = Dir::repo(&[("archagent.toml", RULES)]);
    let mut p = port();
    p.expect_enter().returning(|_| Err(anyhow::anyhow!("store is gone")));
    let got = start(&d.0, p).unwrap();
    assert!(!got["hookSpecificOutput"]["additionalContext"].as_str().unwrap().contains("findings that must pass were"));
    assert!(!got["systemMessage"].as_str().unwrap().contains("open from before"));
}

#[test]
fn a_failed_engine_fails_the_start() {
    let d = Dir::repo(&[("archagent.toml", RULES)]);
    let mut p = MockPort::new();
    p.expect_enter().returning(|_| Ok(1));
    p.expect_engine().returning(|_| Err(anyhow::anyhow!("no engine")));
    p.expect_joined().never();
    let e = json!({ "hook_event_name": "SubagentStart", "cwd": d.0 });
    assert_eq!(answer(&e, &mut p).unwrap_err().to_string(), "no engine");
}

#[test]
fn the_check_without_a_session_and_the_hidden_rules_at_base() {
    let d = Dir::repo(&[("archagent.toml", RULES), ("src/a.rs", "fn a() {}\n")]);
    let engine = archagent_engine::Engine::open(&d.0).unwrap();
    let out = run(&engine).unwrap();
    assert_eq!((out.selection.page, out.selection.fails), (1, false));
    assert!(hidden_at_base(&Dir::repo(&[]).0).unwrap().is_none(), "no rules at base");
    std::fs::write(d.0.join("archagent.toml"), format!("# changed\n{RULES}")).unwrap();
    let hidden = hidden_at_base(&d.0).unwrap().unwrap();
    assert!(hidden.new.is_some() && hidden.old != *hidden.new.as_ref().unwrap(), "{} → {:?}", hidden.old, hidden.new);
    assert!(hidden_at_base(&ruled_only_at_base().0).unwrap().unwrap().new.is_none(), "deleted rules");
}
