//! Claims on symbols (ADR 18, milestone 5 step 3): two sessions each hold one method of a file.

mod common;

use std::path::Path;

use common::*;
use serde_json::Value;

const PLAN: &str = "src/export/plan.ts";

fn plan(start: &str, stop: &str) -> String {
    format!(
        "export class Plan {{\n  start() {{\n    return {start};\n  }}\n\n  stop() {{\n    return {stop};\n  }}\n}}\n"
    )
}

fn acquire(d: &Path, agent: &str, name: &str) -> std::process::Output {
    let scope = format!("symbol:{PLAN}#{name}");
    run_as(Path::new(env!("CARGO_BIN_EXE_archagent")), d, &["claim", "acquire", &scope], "", agent)
}

fn scopes(d: &Path) -> Vec<(String, String)> {
    let out = archagent(d, &["--json", "claim", "list"], "");
    let list: Vec<Value> = serde_json::from_slice(&out.stdout).unwrap();
    let field = |c: &Value, k: &str| c[k].as_str().unwrap_or_default().to_string();
    list.iter().map(|c| (field(c, "session"), field(c, "scope"))).collect()
}

fn planned() -> tempfile::TempDir {
    let tmp = repo();
    put(tmp.path(), PLAN, &plan("1", "2"));
    git(tmp.path(), &["add", "."]);
    git(tmp.path(), &["commit", "-q", "-m", "plan"]);
    tmp
}

#[test]
fn two_sessions_each_hold_one_method() {
    let tmp = planned();
    let d = tmp.path();
    assert!(acquire(d, "a", "Plan.start").status.success());
    let unknown = acquire(d, "a", "Plan.go");
    assert!(String::from_utf8_lossy(&unknown.stderr).contains("no symbol Plan.go"), "{unknown:?}");
    assert!(acquire(d, "b", "Plan.stop").status.success(), "other lines");
    assert_eq!(acquire(d, "b", "Plan").status.code(), Some(1), "the class holds Plan.start");

    assert!(hook_as(d, "b", "PreToolUse", write_call(d, PLAN, &plan("1", "3"))).is_null(), "its own method");
    put(d, PLAN, &plan("1", "3"));
    let asked = hook_as(d, "b", "PreToolUse", write_call(d, PLAN, &plan("4", "3")));
    let (verdict, reason) = decision(&asked);
    assert_eq!(verdict, "ask");
    assert!(reason.contains(&format!("claims symbol:{PLAN}#Plan.start")), "{reason}");
    assert!(hook_as(d, "a", "PreToolUse", write_call(d, PLAN, &plan("5", "3"))).is_null());
    assert_eq!(scopes(d).len(), 2, "no claim made: each edit was in its own");
    archagent(d, &["daemon", "stop"], "");
}

#[test]
fn an_edit_claims_the_symbols_it_changes_or_the_new_file() {
    let tmp = planned();
    let d = tmp.path();
    assert!(acquire(d, "a", "Plan.start").status.success());
    assert!(hook_as(d, "b", "PreToolUse", write_call(d, PLAN, &plan("1", "3"))).is_null());
    let fresh = "export function fresh() {}\n";
    assert!(hook_as(d, "b", "PreToolUse", write_call(d, "src/ui/fresh.ts", fresh)).is_null());
    let held = scopes(d);
    let of_b: Vec<&str> = held.iter().filter(|(s, _)| s == "2").map(|(_, scope)| scope.as_str()).collect();
    assert_eq!(of_b, [format!("symbol:{PLAN}#Plan.stop").as_str(), "src/ui/fresh.ts"], "{held:?}");
    archagent(d, &["daemon", "stop"], "");
}

#[test]
fn a_session_s_claims_grow_with_its_edits() {
    let tmp = planned();
    let d = tmp.path();
    let edit = |agent: &str, text: &str| {
        assert!(hook_as(d, agent, "PreToolUse", write_call(d, PLAN, text)).is_null(), "{text}");
        put(d, PLAN, text);
    };
    let symbol = |session: &str, name: &str| (session.to_string(), format!("symbol:{PLAN}#{name}"));
    edit("a", &plan("3", "2"));
    assert_eq!(scopes(d), [symbol("1", "Plan.start")]);
    edit("a", &plan("4", "5"));
    assert_eq!(scopes(d), [symbol("1", "Plan.start"), symbol("1", "Plan.stop")], "the method it did not hold");

    let text = plan("4", "5");
    let added = format!("{}\n  go() {{\n    return 9;\n  }}\n}}\n", text.strip_suffix("}\n").unwrap());
    edit("b", &added);
    assert_eq!(scopes(d).last(), Some(&symbol("2", "Plan.go")), "the new method, not the class");
    edit("b", &format!("import './x';\n{added}"));
    assert_eq!(scopes(d).len(), 3, "an import belongs to no symbol");

    let readme = |agent: &str| hook_as(d, agent, "PreToolUse", write_call(d, "README.md", "# plan\n"));
    assert!(readme("b").is_null());
    assert_eq!(scopes(d).last(), Some(&("2".to_string(), "README.md".to_string())), "not source: the file");
    assert_eq!(decision(&readme("a")).0, "ask");
    archagent(d, &["daemon", "stop"], "");
}
