use std::path::Path;

use archagent_core::Compared;
use archagent_core::clash::Hunk;
use archagent_engine::{CheckOutput, Engine, Hidden};
use proptest::prelude::*;
use serde_json::{Value, json};

use super::*;
use crate::tests::support::{Dir, sample};
use crate::{Port, answer};

fn clash(hunks: Vec<Hunk>) -> Clash {
    Clash { path: "src/a.rs".into(), session: "2".into(), title: Some("plan".into()), worktree: "/w".into(), hunks }
}

fn lines() -> impl Strategy<Value = String> {
    prop::collection::vec("[a-z]{1,6}", 0..20).prop_map(|v| v.iter().map(|l| format!("{l}\n")).collect())
}

proptest! {
    #[test]
    fn a_refusal_names_the_session_and_stays_short(sides in prop::collection::vec((lines(), lines()), 0..8)) {
        let hunks: Vec<Hunk> = sides.into_iter().map(|(ours, theirs)| Hunk { ours, theirs }).collect();
        let text = refusal(&[clash(hunks.clone())], "src/a.rs");
        prop_assert!(text.contains("session 2 (\"plan\") in /w:"), "{}", text);
        prop_assert!(text.lines().count() <= 4 + PLACES * 2 * (LINES + 2), "{}", text);
        prop_assert_eq!(text.contains("  and "), hunks.len() > PLACES);
        prop_assert_eq!(text.contains("by lines"), hunks.is_empty());
        for h in hunks.iter().take(PLACES) {
            for l in h.ours.lines().take(LINES).chain(h.theirs.lines().take(LINES)) {
                prop_assert!(text.contains(&format!("    {l}\n")), "{}", text);
            }
        }
    }
}

/// A port that finds what `rules` and `merge` say.
struct Trying {
    rules: Vec<Compared>,
    merge: Result<Vec<Clash>, &'static str>,
}

impl Trying {
    fn merge(&self) -> anyhow::Result<Vec<Clash>> {
        self.merge.clone().map_err(|e| anyhow::anyhow!(e))
    }
}

impl Port for Trying {
    fn engine(&mut self, _: &Path) -> anyhow::Result<std::sync::Arc<Engine>> {
        anyhow::bail!("no engine")
    }
    fn enter(&mut self, _: &Path) -> anyhow::Result<usize> {
        Ok(0)
    }
    fn check_edit(&mut self, _: &Path, _: &str, _: &str) -> anyhow::Result<Vec<Compared>> {
        Ok(self.rules.clone())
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
    fn trial_edit(&mut self, _: &Path, _: &str, _: &str) -> anyhow::Result<Vec<Clash>> {
        self.merge()
    }
    fn trial_turn(&mut self, _: &Path) -> anyhow::Result<Vec<Clash>> {
        self.merge()
    }
}

fn one() -> Clash {
    clash(vec![Hunk { ours: "    1\n".into(), theirs: String::new() }])
}

fn ask(d: &Dir, rules: Vec<Compared>, merge: Result<Vec<Clash>, &'static str>, more: Value) -> Option<Value> {
    let mut event = json!({ "cwd": d.0, "tool_input": { "file_path": d.0.join("src/a.rs"), "content": "x" } });
    event.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
    answer(&event, &mut Trying { rules, merge }).unwrap()
}

#[test]
fn an_edit_that_does_not_merge_is_refused_after_the_rules() {
    let d = Dir::repo(&[("archagent.toml", "")]);
    let event = || json!({ "hook_event_name": "PreToolUse" });
    let refused = ask(&d, vec![], Ok(vec![one()]), event()).unwrap();
    assert_eq!(refused["hookSpecificOutput"]["permissionDecision"], "deny");
    let reason = refused["hookSpecificOutput"]["permissionDecisionReason"].as_str().unwrap();
    assert!(reason.contains("  here:\n        1\n  there: these lines are removed\n"), "{reason}");
    assert_eq!(
        refused["systemMessage"],
        "archagent refused an edit: src/a.rs would not merge with the change of session 2 (\"plan\") in /w. \
         If that session is no longer needed: archagent session end 2"
    );
    assert!(!reason.contains("session end"), "the agent does not end another session: {reason}");
    let rules = ask(&d, vec![sample()], Ok(vec![one()]), event()).unwrap();
    assert!(rules["systemMessage"].as_str().unwrap().contains("a imports b"), "{rules}");
    assert_eq!(ask(&d, vec![], Ok(vec![]), event()), None);
    assert_eq!(ask(&d, vec![], Err("no git"), event()), None, "a failed trial does not hold the edit");
}

#[test]
fn the_end_of_a_turn_sends_clashes_back_once() {
    let d = Dir::repo(&[("archagent.toml", "")]);
    let stop = |again: bool| json!({ "hook_event_name": "Stop", "stop_hook_active": again });
    let held = ask(&d, vec![], Ok(vec![one()]), stop(false)).unwrap();
    assert_eq!(held["decision"], "block");
    assert!(held["reason"].as_str().unwrap().starts_with("Changed files do not merge"), "{held}");
    assert!(held["systemMessage"].as_str().unwrap().ends_with("in /w, sent back to the agent"), "{held}");
    assert_eq!(ask(&d, vec![], Ok(vec![one()]), stop(true)), None, "held already");
    assert_eq!(ask(&d, vec![], Ok(vec![]), stop(false)), None);
    let failed = ask(&d, vec![], Err("no git"), stop(false)).unwrap();
    assert!(failed["decision"].is_null() && failed["systemMessage"].as_str().unwrap().contains("no git"), "{failed}");
}
