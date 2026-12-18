//! `baseline` runs in-process on git notes: record, show, push and fetch on temporary repositories.

mod common;

use std::path::Path;

use common::{archagent, git, repo};

fn ok(dir: &Path, args: &[&str]) -> String {
    let out = archagent(dir, args, "");
    assert_eq!(out.status.code(), Some(0), "{args:?}: {}", String::from_utf8_lossy(&out.stderr));
    String::from_utf8(out.stdout).unwrap()
}

fn head(dir: &Path) -> String {
    let out = std::process::Command::new("git").current_dir(dir).args(["rev-parse", "HEAD"]).output().unwrap();
    String::from_utf8(out.stdout).unwrap().trim().to_owned()
}

#[test]
fn a_recorded_commit_shows_its_findings_and_json_agrees_with_text() {
    let tmp = repo();
    let d = tmp.path();
    let short = &head(d)[..10];
    assert_eq!(ok(d, &["baseline", "show"]), "nothing recorded on HEAD\n");
    let recorded = ok(d, &["baseline", "record"]);
    assert!(recorded.starts_with(&format!("recorded 0 findings on {short} (build ")), "{recorded}");
    let shown = ok(d, &["baseline", "show", "HEAD"]);
    assert!(
        shown.starts_with(&format!("{short}: 0 findings, build ")) && shown.ends_with("(reused by checks)\n"),
        "{shown}"
    );
    let sets: serde_json::Value = serde_json::from_str(&ok(d, &["--json", "baseline", "show"])).unwrap();
    assert_eq!(sets[0]["commit"], head(d));
    assert_eq!(sets[0]["current"], true);
}

#[test]
fn findings_recorded_under_other_rules_are_shown_but_not_reused() {
    let tmp = repo();
    let d = tmp.path();
    ok(d, &["baseline", "record"]);
    common::put(d, "archagent.toml", &format!("[modules]\ncomplexity = \"observe\"\n{}", common::CONFIG));
    let shown = ok(d, &["baseline", "show"]);
    assert!(shown.ends_with("(another build or policy)\n"), "{shown}");
}

#[test]
fn notes_pushed_to_a_remote_are_fetched_by_a_clone() {
    let (tmp, remote) = (repo(), tempfile::tempdir().unwrap());
    let (d, r) = (tmp.path(), remote.path());
    git(r, &["init", "-q", "--bare"]);
    git(d, &["remote", "add", "origin", r.to_str().unwrap()]);
    git(d, &["push", "-q", "origin", "main"]);
    assert_eq!(ok(d, &["baseline", "fetch"]), "origin has no refs/notes/archagent\n");
    ok(d, &["baseline", "record"]);
    assert_eq!(ok(d, &["baseline", "push"]), "pushed refs/notes/archagent to origin\n");

    let clone = tempfile::tempdir().unwrap();
    let c = clone.path().join("c");
    git(clone.path(), &["clone", "-q", r.to_str().unwrap(), "c"]);
    assert_eq!(ok(&c, &["baseline", "show"]), "nothing recorded on HEAD\n");
    assert_eq!(ok(&c, &["baseline", "fetch", "origin"]), "merged refs/notes/archagent from origin\n");
    assert!(ok(&c, &["baseline", "show"]).starts_with(&head(d)[..10]));
}

#[test]
fn an_unknown_revision_is_a_usage_error() {
    let tmp = repo();
    let out = archagent(tmp.path(), &["baseline", "show", "no-such-rev"], "");
    assert_eq!(out.status.code(), Some(2), "{}", String::from_utf8_lossy(&out.stdout));
    assert!(String::from_utf8_lossy(&out.stderr).starts_with("archagent: "));
}

#[test]
fn commands_that_never_use_the_daemon_run_with_no_daemon() {
    let tmp = repo();
    for args in [&["--no-daemon", "baseline", "show"][..], &["--no-daemon", "usage"]] {
        let out = archagent(tmp.path(), args, "");
        assert_eq!(out.status.code(), Some(0), "{args:?}: {}", String::from_utf8_lossy(&out.stderr));
    }
}
