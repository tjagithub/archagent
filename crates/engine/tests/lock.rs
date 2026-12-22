//! Changes to `archagent.toml`: the agreed rules at the base and what the worktree's rules hide.

mod support;

use archagent_engine::{Agreed, Cache, Engine, RULES_TRAILER, Request, policy_sha};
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

/// `repo(config)` with its default branch renamed to `name`.
fn repo_on(name: &str, config: &str) -> tempfile::TempDir {
    let tmp = repo(config);
    git(tmp.path(), &["branch", "-q", "-m", "main", name]);
    tmp
}

fn target(name: &str) -> String {
    format!("{CONFIG}\n[repo]\ntarget = \"{name}\"\n")
}

#[test]
fn the_agreed_rules_are_those_of_the_branch_they_name() {
    let tmp = repo_on("trunk", &target("trunk"));
    let d = tmp.path();
    assert!(agreed(d).is_none());
    put(d, "src/domain/order.ts", ORDER);
    put(d, "archagent.toml", &target("trunk").replace("enforce", "observe"));
    git(d, &["add", "."]);
    git(d, &["commit", "-q", "-m", "loosened and broken"]);
    assert_eq!(hidden(&agreed(d).expect("trunk has other rules")), [BREAK]);
}

#[test]
fn a_base_whose_rules_do_not_load_has_nothing_to_agree_to() {
    let tmp = repo("[modules\nnot toml");
    put(tmp.path(), "archagent.toml", CONFIG);
    assert!(agreed(tmp.path()).is_none());
}

#[test]
fn a_break_that_both_rules_report_is_not_hidden_beside_one_that_is() {
    let tmp = repo(CONFIG);
    let d = tmp.path();
    put(d, "src/domain/order.ts", ORDER);
    put(d, "src/domain/old/order.ts", &ORDER.replace("../infra", "../../infra"));
    put(
        d,
        "archagent.toml",
        &format!("{CONFIG}\n[[view]]\nname = \"old\"\npaths = [\"src/domain/old/**\"]\nlayers = \"off\"\n"),
    );
    assert_eq!(hidden(&agreed(d).unwrap()), ["layers:src/domain/old/order.ts:src/infra/db.ts"]);
}

#[test]
fn naming_its_own_branch_does_not_make_a_change_agreed() {
    for default in ["main", "trunk"] {
        let tmp = repo_on(default, &target(default));
        let d = tmp.path();
        git(d, &["update-ref", &format!("refs/remotes/origin/{default}"), default]);
        git(d, &["symbolic-ref", "refs/remotes/origin/HEAD", &format!("refs/remotes/origin/{default}")]);
        put(d, "src/domain/order.ts", ORDER);
        put(d, "archagent.toml", &target("feature").replace("enforce", "observe"));
        git(d, &["add", "."]);
        git(d, &["commit", "-q", "-m", "my own target"]);
        assert_eq!(agreed(d).map(|a| hidden(&a)), Some(vec![BREAK.to_string()]), "default branch {default}");
    }
}

#[test]
fn a_finding_that_only_warned_is_not_hidden() {
    let warn = CONFIG.replace("enforce", "warn");
    let tmp = repo(&warn);
    let d = tmp.path();
    put(d, "src/domain/order.ts", ORDER);
    put(d, "archagent.toml", &warn.replace("warn", "off"));
    assert!(hidden(&agreed(d).unwrap()).is_empty());
}

#[test]
fn a_repository_without_commits_has_nothing_to_agree_to() {
    let tmp = tempfile::tempdir().unwrap();
    git(tmp.path(), &["init", "-q", "-b", "main"]);
    put(tmp.path(), "archagent.toml", CONFIG);
    assert!(agreed(tmp.path()).is_none());
}

/// What `check run` reports after it holds the worktree to the base's rules: whether it fails, and its notices.
fn held(d: &std::path::Path, accept: &[String]) -> (bool, Vec<String>) {
    let engine = Engine::open(d).unwrap();
    let req = Request { page: 1, accept: accept.to_vec(), ..Request::default() };
    let mut p = engine.prepare(&req, None).unwrap();
    engine.hold_to_base(accept, &mut p.report).unwrap();
    let out = p.report.output(p.extent, p.budget, 1);
    (out.selection.fails, out.notices.into_iter().filter(|n| n.module == "rules").map(|n| n.message).collect())
}

#[test]
fn a_check_fails_on_what_loosened_rules_let_pass_until_a_commit_accepts_them() {
    let tmp = repo(CONFIG);
    let d = tmp.path();
    git(d, &["switch", "-q", "-c", "feat"]);
    put(d, "src/domain/order.ts", ORDER);
    let loose = CONFIG.replace("layers = \"enforce\"", "layers = \"observe\"");
    put(d, "archagent.toml", &loose);
    let (fails, notices) = held(d, &[]);
    assert!(fails && notices[0].contains(&policy_sha(&loose)), "{notices:?}");
    assert_eq!(held(d, &[BREAK.to_string()]), (false, vec![]), "the finding is accepted by its key");

    let trailer = format!("{RULES_TRAILER}: {}", policy_sha(&loose));
    git(d, &["add", "."]);
    git(d, &["commit", "-q", "-m", "loosen", "-m", &trailer]);
    let (fails, notices) = held(d, &[]);
    assert!(!fails && notices[0].contains("accepts it"), "{notices:?}");

    put(d, "archagent.toml", &format!("{loose}\n# again\n"));
    assert!(held(d, &[]).0, "a trailer names one version of the rules");
}
