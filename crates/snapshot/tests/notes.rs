//! Notes, trailers and worktrees, checked against what the git CLI writes.

mod support;

use archagent_snapshot::{NOTES_REF, Repo};
use support::{git, git_in, init, write};

fn commit(d: &std::path::Path, message: &str) -> String {
    git(d, &["commit", "-q", "--allow-empty", "-m", message]);
    git(d, &["rev-parse", "HEAD"])
}

/// A notes commit whose tree fans `sha` out `depth` levels deep, as git does for many notes.
fn fanned_note(d: &std::path::Path, sha: &str, depth: usize, text: &str) {
    let blob = git_in(d, &["hash-object", "-w", "--stdin"], Some(text.as_bytes()));
    let mut entry = format!("100644 blob {blob}\t{}\n", &sha[depth * 2..]);
    for level in (0..depth).rev() {
        let tree = git_in(d, &["mktree"], Some(entry.as_bytes()));
        entry = format!("040000 tree {tree}\t{}\n", &sha[level * 2..level * 2 + 2]);
    }
    let root = git_in(d, &["mktree"], Some(entry.as_bytes()));
    let notes = git(d, &["commit-tree", &root, "-m", "notes"]);
    git(d, &["update-ref", NOTES_REF, &notes]);
}

#[test]
fn notes_are_found_at_any_fanout_depth() {
    let tmp = init(&[("a.txt", "a")]);
    let d = tmp.path();
    let sha = git(d, &["rev-parse", "HEAD"]);
    let repo = Repo::discover(d, "main").unwrap();
    assert_eq!(repo.note(&sha), None, "no notes ref yet");
    for depth in 0..3 {
        let text = format!("depth {depth}\n");
        fanned_note(d, &sha, depth, &text);
        assert_eq!(git(d, &["notes", "--ref", NOTES_REF, "show", &sha]), text.trim(), "git reads it too");
        assert_eq!(repo.note(&sha), Some(text));
    }
}

#[test]
fn set_note_replaces_the_note_of_one_commit() {
    let tmp = init(&[("a.txt", "a")]);
    let d = tmp.path();
    let (first, second) = (git(d, &["rev-parse", "HEAD"]), commit(d, "second"));
    let repo = Repo::discover(d, "main").unwrap();
    repo.set_note(&first, "one\n").unwrap();
    repo.set_note(&first, "two\n").unwrap();
    assert_eq!(repo.note(&first).as_deref(), Some("two\n"));
    assert_eq!(repo.note(&second), None);
}

#[test]
fn notes_travel_through_a_remote() {
    let remote = tempfile::tempdir().unwrap();
    git(remote.path(), &["init", "-q", "--bare"]);
    let url = remote.path().to_str().unwrap();
    let tmp = init(&[("a.txt", "a")]);
    let d = tmp.path();
    git(d, &["remote", "add", "origin", url]);
    git(d, &["push", "-q", "origin", "main"]);
    let repo = Repo::discover(d, "main").unwrap();
    assert!(repo.push_notes("origin").is_err(), "nothing recorded yet");
    assert!(!repo.fetch_notes("origin").unwrap(), "the remote has none");

    let sha = git(d, &["rev-parse", "HEAD"]);
    repo.set_note(&sha, "recorded\n").unwrap();
    repo.push_notes("origin").unwrap();
    let parent = tempfile::tempdir().unwrap();
    git(parent.path(), &["clone", "-q", url, "c"]);
    let clone = Repo::discover(&parent.path().join("c"), "main").unwrap();
    assert_eq!(clone.note(&sha), None);
    assert!(clone.fetch_notes("origin").unwrap());
    assert_eq!(clone.note(&sha).as_deref(), Some("recorded\n"));
}

#[test]
fn trailers_come_from_the_range_only_trimmed_and_not_empty() {
    let tmp = init(&[("a.txt", "a")]);
    let d = tmp.path();
    let before = commit(d, "before\n\nArchagent-Accept: old");
    let one = commit(d, "one\n\nArchagent-Accept:   spaced  \nOther: x");
    let two = commit(d, "two\n\nARCHAGENT-ACCEPT: loud");
    let repo = Repo::discover(d, "main").unwrap();
    let mut found = repo.trailers(&before, &two, "archagent-accept").unwrap();
    found.sort();
    let mut want = vec![(one.clone(), "spaced".to_string()), (two.clone(), "loud".to_string())];
    want.sort();
    assert_eq!(found, want);
    assert!(repo.trailers(&two, &two, "Archagent-Accept").unwrap().is_empty(), "an empty range");
    assert!(repo.trailers("no-such-rev", &two, "Archagent-Accept").is_err());
}

#[test]
fn a_detached_worktree_has_a_head_but_no_branch() {
    let tmp = tempfile::tempdir().unwrap();
    let main = tmp.path().join("main");
    std::fs::create_dir(&main).unwrap();
    git(&main, &["init", "-q", "-b", "main"]);
    write(&main, "a.txt", "a");
    git(&main, &["add", "."]);
    let head = commit(&main, "first");
    git(&main, &["worktree", "add", "-q", "--detach", "../loose"]);
    let list = Repo::discover(&main, "main").unwrap().worktrees().unwrap();
    let loose: Vec<_> = list.iter().map(|w| (w.root.ends_with("loose"), w.head.clone(), w.branch.clone())).collect();
    assert_eq!(loose, [(false, Some(head.clone()), Some("main".into())), (true, Some(head), None)]);
}
