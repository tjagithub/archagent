//! The self-update's helper runs, its notes, and the checks that find no work to do. Installs are in the
//! cli crate's tests, which have the binary.

use std::cell::Cell;
use std::path::Path;
use std::process::Command;
use std::sync::Mutex;

use proptest::prelude::*;

use super::cmd::run;
use super::release::{Release, target};
use super::source::Source;
use super::{Now, Update, Way, check_now};

fn git(dir: &Path, args: &[&str]) -> String {
    let user = ["-c", "user.name=t", "-c", "user.email=t@example.invalid", "-c", "commit.gpgsign=false"];
    let out = Command::new("git").current_dir(dir).args(user).args(args).output().unwrap();
    assert!(out.status.success(), "git {args:?}: {}", String::from_utf8_lossy(&out.stderr));
    String::from_utf8(out.stdout).unwrap().trim().to_owned()
}

/// A repository with one commit on `main`; returns the commit.
fn repo(dir: &Path) -> String {
    git(dir, &["init", "-q", "-b", "main"]);
    std::fs::write(dir.join("a"), "a").unwrap();
    git(dir, &["add", "a"]);
    git(dir, &["commit", "-q", "-m", "a"]);
    git(dir, &["rev-parse", "HEAD"])
}

fn source(dir: &Path, branch: &str) -> Way {
    Way::Source(Source { source: dir.into(), branch: branch.into() })
}

fn update(home: &Path, way: Way) -> Update {
    Update { home: home.into(), way, now: Mutex::default() }
}

/// Runs the update once and counts the calls to `changed`.
fn step(u: &Update, before: Now) -> (Now, usize) {
    let calls = Cell::new(0);
    let now = u.run(before, &|| calls.set(calls.get() + 1));
    (now, calls.get())
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(32))]

    #[test]
    fn a_helper_answers_the_first_line_of_its_output_trimmed(s in "[^\\x00]{0,40}") {
        let first = run(Command::new("printf").args(["%s", &s]));
        prop_assert_eq!(first, Ok(s.lines().next().unwrap_or_default().trim().to_owned()));
    }
}

#[test]
fn a_failing_helper_answers_its_name_and_first_error_line_once() {
    let sh = |script: &str| run(Command::new("sh").args(["-c", script]));
    assert_eq!(sh("echo boom >&2; echo more >&2; exit 3"), Err("sh: boom".into()));
    assert_eq!(sh("echo 'sh: named already' >&2; exit 1"), Err("sh: named already".into()));
    assert_eq!(sh("exit 1"), Err("sh: ".into()));
    let missing = run(&mut Command::new("archagent-no-such-helper")).unwrap_err();
    assert!(missing.starts_with("archagent-no-such-helper: ") && missing.ends_with("(os error 2)"), "{missing}");
}

#[test]
fn a_release_archive_is_named_after_this_machine() {
    let t = target();
    assert!(t.starts_with(&format!("{}-", std::env::consts::ARCH)), "{t}");
    let os = if cfg!(target_os = "macos") { "-apple-darwin" } else { "-unknown-linux-gnu" };
    assert!(t.ends_with(os), "{t}");
}

#[test]
fn a_release_asked_less_than_a_day_ago_is_not_asked_again() {
    let home = tempfile::tempdir().unwrap();
    std::fs::write(home.path().join("checked"), "v9.9.9").unwrap();
    let r = Release { repo: "archagent-test/none".into() };
    assert_eq!(r.want(home.path(), false), Ok(None), "gh is not called");
}

#[test]
fn a_branch_source_wants_the_branch_head() {
    let dir = tempfile::tempdir().unwrap();
    let head = repo(dir.path());
    let s = Source { source: dir.path().into(), branch: "main".into() };
    assert_eq!(s.want(), Ok(Some(head)));
    let none = Source { source: dir.path().into(), branch: "gone".into() }.want().unwrap_err();
    assert!(none.ends_with("has no branch gone"), "{none}");
    let nowhere = Source { source: dir.path().join("missing").into(), branch: "main".into() }.want().unwrap_err();
    assert!(nowhere.starts_with("git: "), "{nowhere}");
}

#[test]
fn the_note_tells_only_a_build_or_a_failure() {
    let home = tempfile::tempdir().unwrap();
    let u = update(home.path(), source(home.path(), "main"));
    let note = |now: Now| {
        *u.now.lock().unwrap() = now;
        u.note()
    };
    assert_eq!(note(Now::Idle), None);
    assert_eq!(note(Now::Checking), None);
    assert_eq!(note(Now::Building("v2".into())), Some("updating archagent to v2".into()));
    assert_eq!(note(Now::Failed("v2".into(), "no net".into())), Some("the update to v2 failed: no net".into()));
}

#[test]
fn a_swap_installs_the_binary_and_records_where_it_came_from() {
    let home = tempfile::tempdir().unwrap();
    let bin = home.path().join("bin");
    std::fs::create_dir_all(&bin).unwrap();
    std::fs::write(bin.join("archagent"), "old").unwrap();
    let new = home.path().join("new");
    std::fs::write(&new, "new").unwrap();
    let u = update(home.path(), source(home.path(), "main"));
    assert!(!u.has("v2"));
    u.swap(&new, "v2").unwrap();
    assert_eq!(std::fs::read_to_string(bin.join("archagent")).unwrap(), "new");
    assert!(u.has("v2") && !u.has("v"));
    std::fs::write(u.key(), "v3\n").unwrap();
    assert!(u.has("v3"), "the recorded source is trimmed");
}

#[test]
fn a_binary_built_from_the_head_already_needs_nothing() {
    let (home, src) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let head = repo(src.path());
    let u = update(home.path(), source(src.path(), "main"));
    std::fs::create_dir_all(home.path().join("bin")).unwrap();
    std::fs::write(u.key(), &head).unwrap();
    let (now, calls) = step(&u, Now::Idle);
    assert!(matches!(now, Now::Idle) && calls == 0);
}

#[test]
fn a_head_that_failed_before_is_not_tried_again() {
    let (home, src) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let head = repo(src.path());
    let u = update(home.path(), source(src.path(), "main"));
    let (now, calls) = step(&u, Now::Failed(head[..8].into(), "broke".into()));
    assert!(matches!(&now, Now::Failed(name, why) if *name == head[..8] && why == "broke"), "{:?}", u.note());
    assert_eq!(calls, 0, "no build started");
}

#[test]
fn a_missing_branch_fails_under_the_branch_name() {
    let (home, src) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    repo(src.path());
    let u = update(home.path(), source(src.path(), "gone"));
    let (now, calls) = step(&u, Now::Idle);
    assert!(matches!(&now, Now::Failed(name, why) if name == "gone" && why.ends_with("has no branch gone")));
    assert_eq!(calls, 0);
}

#[test]
fn nothing_new_keeps_an_earlier_failure_and_is_otherwise_idle() {
    let home = tempfile::tempdir().unwrap();
    std::fs::write(home.path().join("checked"), "v9.9.9").unwrap();
    let u = update(home.path(), Way::Release(Release { repo: "archagent-test/none".into() }));
    assert!(matches!(step(&u, Now::Idle), (Now::Idle, 0)));
    let (now, _) = step(&u, Now::Failed("v9.9.9".into(), "bad sum".into()));
    assert!(matches!(&now, Now::Failed(_, why) if why == "bad sum"));
}

#[test]
fn a_test_binary_never_updates_itself() {
    let err = check_now().err().unwrap();
    assert!(err.starts_with("only the binary that plugin/bin/archagent runs"), "{err}");
}

#[test]
fn work_that_another_daemon_did_is_not_done_again() {
    let (home, src) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let head = repo(src.path());
    let u = update(home.path(), source(src.path(), "main"));
    std::fs::create_dir_all(home.path().join("bin")).unwrap();
    std::fs::write(u.key(), &head).unwrap();
    assert_eq!(u.install(&head), Ok(()), "found under the lock");
    let (now, calls) = step(&u, Now::Failed("an older".into(), "broke".into()));
    assert!(matches!(now, Now::Idle) && calls == 0, "the failure is over");
}
