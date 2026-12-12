//! The text the CLI prints for daemon answers and notices.

use std::path::PathBuf;

use archagent_core::Finding;
use archagent_daemon::Checked;
use archagent_daemon::protocol::{Event, Notice, Status, WorktreeState};
use archagent_engine::Recorded;
use proptest::collection::vec;
use proptest::option::of;
use proptest::prelude::*;

use super::arb::{compared, depths, forest, rollup, summary, word};
use crate::render;

fn starting(text: &str, prefix: &str) -> usize {
    text.lines().filter(|l| l.starts_with(prefix)).count()
}

fn worktree() -> impl Strategy<Value = WorktreeState> {
    (word(), of(word()), of(summary()), any::<bool>(), of(word())).prop_map(|(root, branch, summary, fails, error)| {
        WorktreeState { root: PathBuf::from(format!("/{root}")), branch, head: None, summary, fails, error }
    })
}

prop_compose! {
    fn event()(
        seq in 0u64..1000, branch in of(word()), appeared in vec(compared(), 0..4), cleared in vec(compared(), 0..4),
        more in 0usize..3, missed in 0u64..3, summary in summary(), fails in any::<bool>(),
    ) -> Event {
        Event { seq, worktree: "/w".into(), branch, appeared, cleared, more, missed, summary, fails }
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(64))]

    #[test]
    fn an_event_shows_a_line_per_appeared_and_cleared_finding_and_counts_the_rest(e in event()) {
        let text = render::notice(&Notice::FindingsChanged(e.clone()));
        let head = text.lines().next().unwrap();
        let branch = e.branch.as_deref().unwrap_or("detached");
        prop_assert!(head.starts_with(&format!("#{} /w ({branch}): {}", e.seq, render::summary(&e.summary))), "{head}");
        prop_assert_eq!(head.ends_with("  FAIL"), e.fails);
        prop_assert_eq!(starting(&text, "+ "), e.appeared.len() + usize::from(e.more > 0));
        prop_assert_eq!(starting(&text, "! "), usize::from(e.missed > 0));
        prop_assert_eq!(starting(&text, "- "), e.cleared.len());
        prop_assert!(text.ends_with('\n'));
    }

    #[test]
    fn a_rollup_is_its_error_or_its_summary_with_fails_and_modules(r in rollup()) {
        let text = render::rollup(&r);
        if let Some(e) = &r.error {
            prop_assert_eq!(text, format!("not checked: {e}"));
        } else {
            prop_assert!(text.starts_with(&render::summary(&r.summary)));
            prop_assert_eq!(text.contains(", fails"), r.fails);
            prop_assert_eq!(text.ends_with(')'), !r.modules.is_empty());
            prop_assert!(r.modules.iter().all(|(m, n)| text.contains(&format!("{m} {n}"))), "{text}");
        }
    }

    #[test]
    fn each_worktree_is_one_line_its_error_before_its_summary(list in vec(worktree(), 0..5)) {
        let text = render::worktrees(&list);
        prop_assert_eq!(text.lines().count(), list.len());
        for (line, w) in text.lines().zip(&list) {
            prop_assert!(line.contains(&format!("({})", w.branch.as_deref().unwrap_or("detached"))), "{line}");
            prop_assert_eq!(line.contains("  error: "), w.error.is_some());
            prop_assert_eq!(line.ends_with("  not checked yet"), w.error.is_none() && w.summary.is_none());
            prop_assert_eq!(line.ends_with("  FAIL"), w.error.is_none() && w.summary.is_some() && w.fails);
        }
    }

    #[test]
    fn a_session_tree_lists_each_session_once_indented_by_its_depth(list in forest(12)) {
        let text = render::session_tree(&list);
        if list.is_empty() {
            prop_assert_eq!(text, "no sessions\n");
            return Ok(());
        }
        let lines: Vec<&str> = text.lines().collect();
        prop_assert_eq!(lines.len(), list.len());
        let parents: Vec<_> = list.iter().map(|s| (s.id.clone(), s.parent.clone())).collect();
        let at = |id: &str| lines.iter().position(|l| l.trim_start().starts_with(&format!("{id}  "))).unwrap();
        for (s, depth) in list.iter().zip(depths(&parents)) {
            let line = lines[at(&s.id)];
            prop_assert_eq!(line.len() - line.trim_start().len(), 2 * depth);
            if let Some(p) = &s.parent && list.iter().any(|o| &o.id == p) {
                prop_assert!(at(p) < at(&s.id), "a child follows its parent");
            }
        }
    }

    #[test]
    fn a_session_list_is_one_line_each_marking_the_ended(list in forest(8)) {
        let text = render::sessions(&list);
        prop_assert_eq!(text.lines().count(), list.len().max(1));
        for (line, s) in text.lines().zip(&list) {
            prop_assert!(line.starts_with(&format!("{}  {}", s.id, s.worktree.display())), "{line}");
            prop_assert_eq!(line.contains("(ended"), s.ended.is_some());
            prop_assert_eq!(line.contains(&format!("pid {}", s.pid.unwrap_or_default())), s.pid.is_some());
        }
    }

    #[test]
    fn recorded_findings_are_counted_per_module_under_a_short_commit(
        commit in "[0-9a-f]{40}", found in vec(compared(), 0..8), current in any::<bool>(),
    ) {
        let findings: Vec<Finding> = found.into_iter().map(|c| c.finding).collect();
        let r = Recorded { commit: commit.clone(), tool: "t".into(), policy: "p".into(), current, findings };
        let text = render::recorded(std::slice::from_ref(&r), "HEAD");
        let head = text.lines().next().unwrap();
        prop_assert!(head.starts_with(&format!("{}: {} findings", &commit[..10], r.findings.len())), "{head}");
        prop_assert_eq!(head.contains("reused by checks"), current);
        let counted: usize = text.lines().skip(1).map(|l| l.rsplit(' ').next().unwrap().parse::<usize>().unwrap()).sum();
        prop_assert_eq!(counted, r.findings.len());
        prop_assert!(render::recorded_one(&r).starts_with(&format!("recorded {} findings on {} ", r.findings.len(), &commit[..10])), "{text}");
    }
}

#[test]
fn nothing_recorded_names_the_revision() {
    assert_eq!(render::recorded(&[], "v1"), "nothing recorded on v1\n");
}

#[test]
fn a_closed_view_notice_shows_its_rollup_and_what_was_missed() {
    let closed = serde_json::json!({ "method": "view.closed", "params": { "seq": 4, "missed": 2, "view": {
        "id": "v1", "parent": null, "session": null, "worktree": "/w", "settings": {}, "opened": 0, "closed": 1,
        "rollup": { "summary": { "new": 1, "worsened": 0, "unchanged": 0, "improved": 0, "resolved": 3, "accepted": 0 }, "fails": true }
    } } });
    let n: Notice = serde_json::from_value(closed).unwrap();
    let text = render::notice(&n);
    assert_eq!(
        text,
        "#4 /w: view v1 closed: 1 new, 0 worsened, 3 resolved, fails\n! 2 earlier events missed: archagent check run\n"
    );
}

#[test]
fn the_status_shows_unknown_memory_and_one_line_per_worktree() {
    let mut s: Status = serde_json::from_value(serde_json::json!({
        "pid": 7, "build": "b", "common_dir": "/c", "socket": "/c/s", "uptime_secs": 3, "idle_secs": 1,
        "subscribers": 0, "connections": 1, "workers": 2, "running": 0, "queued": 0, "queue_capacity": 8,
        "worktrees": [{ "root": "/a", "branch": null, "head": null, "summary": null, "fails": false, "error": null }]
    }))
    .unwrap();
    let text = render::status(&s);
    assert!(text.contains("(limit 0 at load 0.0, unknown memory free)"), "{text}");
    assert!(text.ends_with("worktrees:\n  /a (detached)  not checked yet\n"), "{text}");
    s.mem_free_pct = Some(42);
    assert!(render::status(&s).contains(", 42% memory free)"));
}

#[test]
fn an_update_check_tells_what_it_installed() {
    let c = |from: Option<&str>, installed: Option<&str>| {
        render::checked(&Checked { from: from.map(Into::into), installed: installed.map(Into::into) })
    };
    assert_eq!(c(Some("v1"), None), "archagent is up to date (v1)\n");
    assert_eq!(
        c(None, Some("v2")),
        "archagent: updated from an unknown source to v2; each daemon switches at its next call\n"
    );
}
