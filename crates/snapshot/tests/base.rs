//! Where the work of a session began, after git moved the base branch.

use std::path::Path;
use std::process::Command;

use archagent_snapshot::{Repo, Spec};

fn git(dir: &Path, args: &[&str]) {
    let identity = ["-c", "user.name=t", "-c", "user.email=t@example.com"];
    let out = Command::new("git").arg("-C").arg(dir).args(identity).args(args).output().expect("git runs");
    assert!(out.status.success(), "git {args:?}: {}", String::from_utf8_lossy(&out.stderr));
}

/// Commits a new file and returns the commit.
fn commit(repo: &Repo, name: &str) -> String {
    std::fs::write(repo.root.join(name), name).unwrap();
    git(&repo.root, &["add", name]);
    git(&repo.root, &["commit", "-q", "-m", name]);
    head(repo)
}

fn head(repo: &Repo) -> String {
    repo.resolve(&Spec::Head).unwrap().unwrap().0
}

#[test]
fn the_base_stays_before_work_that_landed() {
    let tmp = tempfile::tempdir().unwrap();
    git(tmp.path(), &["init", "-q", "-b", "main"]);
    let repo = Repo::discover(tmp.path(), "main").unwrap();
    let dir = &repo.root;
    let since = |start: &str| repo.base_since(Some(start)).unwrap().unwrap();
    assert_eq!(repo.base_since(None).unwrap(), None, "no commit yet");

    let first = commit(&repo, "a");
    let second = commit(&repo, "b");
    assert_eq!(repo.base_since(None).unwrap().as_ref(), Some(&second));
    assert_eq!(since(&first), first, "committed straight to the target");
    assert_eq!(since(&"0".repeat(40)), second, "a commit that is gone");

    git(dir, &["checkout", "-q", "-b", "work"]);
    let work = commit(&repo, "c");
    assert_eq!(since(&work), second, "a branch is checked whole");
    git(dir, &["checkout", "-q", "main"]);
    let theirs = commit(&repo, "d");
    git(dir, &["checkout", "-q", "work"]);
    git(dir, &["rebase", "-q", "main"]);
    assert_eq!(since(&work), theirs, "a rebase does not bring in the work of others");

    git(dir, &["checkout", "-q", "main"]);
    git(dir, &["merge", "-q", "--squash", "work"]);
    git(dir, &["commit", "-q", "-m", "squashed"]);
    assert_eq!(since(&work), second, "a squash merge does not hide the work");
}
