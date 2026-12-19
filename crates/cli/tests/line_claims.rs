//! Claims on lines (ADR 18): two sessions each hold a part of a file that no adapter reads.

mod common;

use std::path::Path;

use common::*;
use serde_json::Value;

const DOC: &str = "docs/plan.md";

fn doc(intro: &str, end: &str) -> String {
    format!("# Plan\n{intro}\n\n## Start\nfirst\n\n## End\n{end}\n")
}

fn acquire(d: &Path, agent: &str, lines: &str) -> std::process::Output {
    let scope = format!("lines:{DOC}:{lines}");
    run_as(Path::new(env!("CARGO_BIN_EXE_archagent")), d, &["claim", "acquire", &scope], "", agent)
}

fn scopes(d: &Path) -> Vec<String> {
    let out = archagent(d, &["--json", "claim", "list"], "");
    let list: Vec<Value> = serde_json::from_slice(&out.stdout).unwrap();
    list.iter().map(|c| c["scope"].as_str().unwrap_or_default().to_string()).collect()
}

fn planned() -> tempfile::TempDir {
    let tmp = repo();
    put(tmp.path(), DOC, &doc("why", "last"));
    git(tmp.path(), &["add", "."]);
    git(tmp.path(), &["commit", "-q", "-m", "plan"]);
    tmp
}

#[test]
fn an_edit_claims_the_committed_lines_it_changes() {
    let tmp = planned();
    let d = tmp.path();
    let edit = |agent: &str, text: &str| hook_as(d, agent, "PreToolUse", write_call(d, DOC, text));
    let held = |range: &str| format!("lines:{DOC}:{range}");

    assert!(edit("a", &doc("because\nof this", "last")).is_null());
    put(d, DOC, &doc("because\nof this", "last"));
    assert_eq!(scopes(d), [held("2-2")]);
    assert!(edit("a", &doc("because\nof that", "last")).is_null(), "lines it added itself");
    assert_eq!(scopes(d).len(), 1);

    assert!(edit("b", &doc("because\nof this", "done")).is_null(), "other lines, though they moved");
    put(d, DOC, &doc("because\nof this", "done"));
    assert_eq!(scopes(d), [held("2-2"), held("8-8")], "counted in the committed file");

    let asked = edit("b", &doc("mine\nof this", "done"));
    let (verdict, reason) = decision(&asked);
    assert_eq!(verdict, "ask");
    assert!(reason.contains(&held("2-2")), "{reason}");

    git(d, &["commit", "-q", "-am", "both"]);
    assert_eq!(decision(&edit("b", &doc("because\nof mine", "done"))).0, "ask", "the lines follow a commit");
    assert!(edit("b", &doc("because\nof this", "over")).is_null());
    archagent(d, &["daemon", "stop"], "");
}

#[test]
fn a_range_is_reserved_in_a_committed_file() {
    let tmp = planned();
    let d = tmp.path();
    assert!(acquire(d, "a", "4-5").status.success());
    assert!(acquire(d, "b", "7-8").status.success(), "other lines");
    assert_eq!(acquire(d, "b", "5-6").status.code(), Some(1), "line 5 is taken");
    let error = |out: std::process::Output| String::from_utf8_lossy(&out.stderr).into_owned();
    assert!(error(acquire(d, "b", "7-99")).contains("has 8 lines in HEAD"));
    assert!(error(acquire(d, "b", "7")).contains("is not lines:<path>:<first>-<last>"));
    put(d, "docs/new.md", "new\n");
    let new =
        run_as(Path::new(env!("CARGO_BIN_EXE_archagent")), d, &["claim", "acquire", "lines:docs/new.md:1-1"], "", "b");
    assert!(error(new).contains("commit it first"));
    archagent(d, &["daemon", "stop"], "");
}
