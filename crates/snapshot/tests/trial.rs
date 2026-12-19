//! The trial merge between two worktrees of one repository, and what a worktree changed.

mod support;

use std::path::Path;

use archagent_core::clash::Hunk;
use archagent_snapshot::Repo;
use support::{git, init, write};

const BASE: &str = "one\n\ntwo\n\nthree\n";

fn pair() -> (tempfile::TempDir, tempfile::TempDir, Repo, Repo) {
    let ours = init(&[("a.txt", BASE), ("b.txt", BASE), (".gitattributes", "*.log merge=union\n*.lock merge=own\n")]);
    write(ours.path(), ".gitignore", "out/\n");
    git(ours.path(), &["add", "."]);
    git(ours.path(), &["commit", "-q", "-m", "ignore"]);
    let tmp = tempfile::tempdir().unwrap();
    let side = tmp.path().join("side");
    git(ours.path(), &["worktree", "add", "-q", "-b", "side", side.to_str().unwrap()]);
    let open = |d: &Path| Repo::discover(d, "main").unwrap();
    let repos = (open(ours.path()), open(&side));
    (ours, tmp, repos.0, repos.1)
}

#[test]
fn a_clash_needs_a_change_on_both_sides() {
    let (_a, _b, ours, side) = pair();
    let clash = |path: &str, text: &str| ours.trial(&side).unwrap().unwrap().clash(path, text.as_bytes()).unwrap();
    let mine = BASE.replace("one", "1");
    assert_eq!(clash("a.txt", &mine), None, "the other did not change it");
    write(&side.root, "a.txt", &BASE.replace("one", "uno"));
    assert_eq!(clash("a.txt", BASE), None, "this one did not change it");
    let hunk = Hunk { ours: "1\n".into(), theirs: "uno\n".into() };
    assert_eq!(clash("a.txt", &mine), Some(vec![hunk.clone()]));
    assert_eq!(clash("a.txt", &mine.replace('\n', "\r\n")), Some(vec![hunk.clone()]), "line endings do not count");
    assert_eq!(clash("a.txt", &BASE.replace("one", "uno")), None, "the same change");
    assert_eq!(clash("a.txt", &BASE.replace("three", "3")), None, "other lines");

    git(&side.root, &["commit", "-q", "-am", "uno"]);
    assert_eq!(clash("a.txt", &mine), Some(vec![hunk]), "a commit on the other branch");
    git(&ours.root, &["merge", "-q", "side"]);
    assert_eq!(clash("a.txt", &mine), None, "merged: the other has nothing this branch lacks");

    std::fs::remove_file(side.root.join("b.txt")).unwrap();
    assert_eq!(clash("b.txt", &mine), None, "a file the other does not have");
}

#[test]
fn new_ignored_binary_and_attributed_files() {
    let (_a, _b, ours, side) = pair();
    let trial = ours.trial(&side).unwrap().unwrap();
    for path in ["new.txt", "out/x.txt", "x.log", "x.lock", "x.bin"] {
        write(&side.root, path, if path == "x.bin" { "\0theirs" } else { "theirs\n" });
    }
    let both = vec![Hunk { ours: "ours\n".into(), theirs: "theirs\n".into() }];
    assert_eq!(trial.clash("new.txt", b"ours\n").unwrap(), Some(both.clone()), "new on both sides");
    assert_eq!(trial.clash("out/x.txt", b"ours\n").unwrap(), None, "git ignores it");
    assert_eq!(trial.clash("x.log", b"ours\n").unwrap(), None, "merge=union");
    assert_eq!(trial.clash("x.lock", b"ours\n").unwrap(), Some(both), "a driver nobody configured");
    assert_eq!(trial.clash("x.bin", b"\0ours").unwrap(), Some(vec![]), "a binary file has no lines");

    git(&ours.root, &["config", "merge.own.driver", "touch ran; exit 1"]);
    let trial = ours.trial(&side).unwrap().unwrap();
    assert_eq!(trial.clash("x.lock", b"ours\n").unwrap(), None, "a configured driver decides at the merge");
    assert!(!ours.root.join("ran").exists(), "and is not run here");
}

#[test]
fn branches_without_a_shared_commit_have_no_trial() {
    let (_a, _b, ours, side) = pair();
    git(&side.root, &["checkout", "-q", "--orphan", "alone"]);
    assert!(ours.trial(&side).unwrap().is_none(), "no commit yet");
    git(&side.root, &["commit", "-q", "-m", "alone"]);
    assert!(ours.trial(&side).unwrap().is_none(), "no common commit");
}

#[test]
fn changes_since_a_commit_cover_commits_the_index_and_the_worktree() {
    let (_a, _b, ours, side) = pair();
    let start = git(&side.root, &["rev-parse", "HEAD"]);
    assert!(side.changed(&start).unwrap().is_empty());
    write(&side.root, "committed.txt", "x\n");
    git(&side.root, &["add", "committed.txt"]);
    git(&side.root, &["commit", "-q", "-m", "one"]);
    write(&side.root, "staged.txt", "x\n");
    git(&side.root, &["add", "staged.txt"]);
    write(&side.root, "deep/new.txt", "x\n");
    write(&side.root, "out/ignored.txt", "x\n");
    write(&side.root, "a.txt", "changed\n");
    std::fs::remove_file(side.root.join("b.txt")).unwrap();
    let want = ["a.txt", "b.txt", "committed.txt", "deep/new.txt", "staged.txt"];
    assert_eq!(side.changed(&start).unwrap().into_iter().collect::<Vec<_>>(), want);
    assert!(ours.changed(&start).unwrap().is_empty(), "the other worktree has its own status");

    assert!(side.differs(Some(&start), "a.txt").unwrap() && side.differs(None, "committed.txt").unwrap());
    assert!(!side.differs(Some(&start), ".gitignore").unwrap());
    assert!(side.differs(None, "b.txt").unwrap(), "a deleted file");
}
