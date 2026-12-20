use std::path::Path;

use archagent_core::delivery::{Group, Selection, Summary};
use archagent_core::{Compared, Level, Status};
use archagent_engine::{CheckOutput, Hidden};
use proptest::prelude::*;
use serde_json::Value;

use super::*;

mod turn;
use crate::tests::support::{Dir, MockPort, output, sample};

fn open(out: &CheckOutput) -> Vec<&Compared> {
    out.selection
        .groups
        .iter()
        .flat_map(|g| &g.findings)
        .filter(|c| c.is_regression() && c.accepted.is_empty())
        .collect()
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(256))]

    #[test]
    fn the_user_hears_nothing_only_when_nothing_is_new(out in output(), back in any::<bool>()) {
        let quiet = open(&out).is_empty() && !(back && out.selection.fails) && (out.repeat || out.files == 0);
        prop_assert_eq!(result(&out, back, true, "archagent check run").is_none(), quiet);
    }

    #[test]
    fn the_note_lists_at_most_five_findings_and_points_to_the_rest(out in output(), back in any::<bool>()) {
        let Some(text) = result(&out, back, true, "CMD") else { return Ok(()) };
        prop_assert!(text.starts_with(&format!("{} changed, ", count(out.files, "source file"))), "{}", text);
        let found = open(&out);
        let listed: Vec<&str> = text.lines().skip(1).filter(|l| !l.starts_with("  and more")).collect();
        prop_assert_eq!(listed.len(), (found.len() + out.open.len()).min(LISTED));
        for (c, l) in found.iter().zip(&listed) {
            prop_assert_eq!(l.to_string(), format!("  {}:{}  {}", c.finding.path, c.finding.line, c.finding.message));
        }
        prop_assert_eq!(text.ends_with("\n  and more: CMD"), found.len() + out.open.len() > LISTED || out.selection.remaining > 0);
        let failing = out.failing();
        prop_assert_eq!(text.contains("sent back to the agent"), failing > 0);
    }

    #[test]
    fn a_hidden_reason_names_every_finding(out in output(), new in prop::option::of("[0-9a-f]{8}")) {
        let change = format!("0000 → {}", new.as_deref().unwrap_or("deleted"));
        let text = hidden_reason(&out, &change);
        prop_assert!(text.starts_with(&format!("archagent.toml changed ({change}).")), "{}", text);
        for c in out.selection.groups.iter().flat_map(|g| &g.findings) {
            prop_assert!(text.contains(&format!("  {}:{}  {}\n", c.finding.path, c.finding.line, c.finding.message)), "{}", text);
        }
    }

    #[test]
    fn the_next_reason_is_the_check_text_and_the_rule_to_fix_code(out in output()) {
        let text = next_reason(&out);
        prop_assert!(text.starts_with(&crate::text::check(&out, &[])));
        prop_assert!(text.contains("The fix belongs in the code"));
    }
}

/// One enforced new finding, which fails a check.
fn failing() -> CheckOutput {
    let group = Group { module: "layers".into(), level: Level::Enforce, status: Status::New, findings: vec![sample()] };
    let summary = Summary { new: 1, ..Summary::default() };
    let selection = Selection { groups: vec![group], remaining: 0, page: 1, summary, fails: true };
    let (original, changed) = ("main".into(), "worktree".into());
    CheckOutput {
        original,
        changed,
        extent: Default::default(),
        selection,
        files: 1,
        notices: vec![],
        redelivered: vec![],
        repeat: false,
        open: vec![],
    }
}

fn port(
    next: Option<CheckOutput>,
    hidden: Option<Hidden>,
    worktrees: anyhow::Result<Vec<std::path::PathBuf>>,
) -> MockPort {
    let mut p = MockPort::new();
    p.expect_remembers().return_const(true);
    let mut worktrees = Some(worktrees);
    p.expect_worktrees().times(1).returning(move |_| worktrees.take().unwrap());
    let mut hidden = hidden;
    p.expect_hidden().returning(move |_, _| Ok(hidden.take()));
    p.expect_next().returning(move |_, _| Ok(next.clone()));
    p
}

fn stop_at(d: &Path, again: bool, p: &mut MockPort) -> Value {
    stop(d, again, p).unwrap_or(Value::Null)
}

#[test]
fn outside_a_repository_nothing_is_asked() {
    let d = Dir::new();
    assert_eq!(stop(&d.0, false, &mut MockPort::new()), None);
}

#[test]
fn without_rules_only_the_hidden_change_is_asked() {
    let d = Dir::repo(&[]);
    let mut p = MockPort::new();
    p.expect_remembers().return_const(true);
    p.expect_worktrees().returning(|_| Ok(vec![]));
    p.expect_hidden().withf(|_, again| *again).times(1).returning(|_, _| Ok(None));
    p.expect_next().never();
    assert_eq!(stop(&d.0, true, &mut p), None);
}

#[test]
fn a_failing_finding_blocks_the_end_of_the_turn() {
    let d = Dir::repo(&[("archagent.toml", "")]);
    let answer = stop_at(&d.0, false, &mut port(Some(failing()), None, Ok(vec![])));
    assert_eq!(answer["decision"], "block");
    assert!(answer["reason"].as_str().unwrap().contains("The findings marked enforce must pass"));
    let note = answer["systemMessage"].as_str().unwrap();
    assert!(note.starts_with("archagent: 1 source file changed, 1 finding that must pass, sent back"), "{note}");
}

#[test]
fn a_rules_change_that_hides_findings_is_sent_back() {
    let d = Dir::repo(&[("archagent.toml", "")]);
    let hidden = Hidden { old: "aaaa".into(), new: None, out: failing() };
    let answer = stop_at(&d.0, false, &mut port(None, Some(hidden), Ok(vec![])));
    assert_eq!(answer["decision"], "block");
    assert!(answer["reason"].as_str().unwrap().starts_with("archagent.toml changed (aaaa → deleted)."));
    assert!(
        answer["systemMessage"]
            .as_str()
            .unwrap()
            .contains("archagent.toml differs from the rules this work began with")
    );
}

#[test]
fn another_worktree_is_named_in_its_reason_and_note() {
    let (d, other) = (Dir::repo(&[("archagent.toml", "")]), Dir::repo(&[("archagent.toml", "")]));
    let name = other.0.file_name().unwrap().to_string_lossy().into_owned();
    let answer = stop_at(&d.0, false, &mut port(Some(failing()), None, Ok(vec![other.0.clone()])));
    let reason = answer["reason"].as_str().unwrap();
    assert!(reason.contains(&format!("In the worktree {}:\n", other.0.display())), "{reason}");
    let note = answer["systemMessage"].as_str().unwrap();
    assert!(note.contains(&format!("\n{name}: 1 source file changed")), "{note}");
}

#[test]
fn a_failed_worktree_list_is_told_to_the_user() {
    let d = Dir::repo(&[("archagent.toml", "")]);
    let answer = stop_at(&d.0, false, &mut port(None, None, Err(anyhow::anyhow!("gone"))));
    assert_eq!(answer["systemMessage"], "archagent: other worktrees were not checked: gone");
    assert!(answer.get("decision").is_none());
}
