//! Changes to `archagent.toml`: the agreed rules at the base and what the worktree's rules hide.

mod support;

use archagent_engine::{Agreed, Cache, policy_sha};
use support::{CONFIG, ORDER, git, put, repo};

fn agreed(d: &std::path::Path) -> Option<Agreed> {
    Agreed::open(d, Cache::default(), None).unwrap()
}

fn hidden(a: &Agreed) -> Vec<String> {
    a.hidden().unwrap().report.compared.into_iter().map(|c| c.finding.key).collect()
}

const BREAK: &str = "layers:src/domain/order.ts:src/infra/db.ts";

#[test]
fn the_same_rules_need_no_agreement() {
    let tmp = repo(CONFIG);
    assert!(agreed(tmp.path()).is_none());
    put(tmp.path(), "src/domain/order.ts", ORDER);
    assert!(agreed(tmp.path()).is_none(), "a code change is no rule change");
}

#[test]
fn a_base_without_rules_has_nothing_to_agree_to() {
    let tmp = tempfile::tempdir().unwrap();
    let d = tmp.path();
    git(d, &["init", "-q", "-b", "main"]);
    put(d, "src/a.ts", "export const a = 1;\n");
    git(d, &["add", "."]);
    git(d, &["commit", "-q", "-m", "base"]);
    put(d, "archagent.toml", CONFIG);
    assert!(agreed(d).is_none());
}

#[test]
fn loosened_rules_hide_the_breaks_they_let_pass() {
    let tmp = repo(CONFIG);
    let d = tmp.path();
    put(d, "src/domain/order.ts", ORDER);
    let loose = CONFIG.replace("layers = \"enforce\"", "layers = \"observe\"");
    put(d, "archagent.toml", &loose);
    let a = agreed(d).expect("the rules changed");
    assert_eq!((a.old.as_str(), a.new.as_deref()), (policy_sha(CONFIG).as_str(), Some(policy_sha(&loose).as_str())));
    assert_eq!(hidden(&a), [BREAK]);
}

#[test]
fn rules_that_still_report_a_break_hide_nothing() {
    let tmp = repo(CONFIG);
    let d = tmp.path();
    put(d, "src/domain/order.ts", ORDER);
    put(d, "archagent.toml", &format!("{CONFIG}\n# reworded\n"));
    let a = agreed(d).expect("the text changed");
    assert!(hidden(&a).is_empty());
}

#[test]
fn deleted_rules_hide_every_break_of_the_agreed_ones() {
    let tmp = repo(CONFIG);
    let d = tmp.path();
    put(d, "src/domain/order.ts", ORDER);
    std::fs::remove_file(d.join("archagent.toml")).unwrap();
    let a = agreed(d).expect("the rules are gone");
    assert_eq!(a.new, None);
    assert_eq!(hidden(&a), [BREAK]);
}

#[test]
fn rules_that_do_not_load_hide_every_break() {
    let tmp = repo(CONFIG);
    let d = tmp.path();
    put(d, "src/domain/order.ts", ORDER);
    put(d, "archagent.toml", "[modules\nnot toml");
    let a = agreed(d).expect("the text changed");
    assert_eq!(hidden(&a), [BREAK]);
}
