//! What each call answers when the repository, a revision or an object is not there.

mod support;

use std::collections::BTreeSet;

use archagent_snapshot::{File, Repo, Snapshot, SnapshotError, Spec};
use support::{git, init, write};

#[test]
fn only_a_repository_with_a_worktree_is_discovered() {
    let tmp = tempfile::tempdir().unwrap();
    let refused = |r: Result<Repo, SnapshotError>| matches!(r, Err(SnapshotError::NotARepo(_)));
    assert!(refused(Repo::discover(tmp.path(), "main")));
    git(tmp.path(), &["init", "-q", "--bare"]);
    assert!(refused(Repo::discover(tmp.path(), "main")), "a bare repository has no files to check");
}

#[test]
fn a_repository_that_went_away_is_an_error_not_an_empty_one() {
    let tmp = init(&[("a.ts", "1;")]);
    let gone = Repo { root: tmp.path().join("gone"), target: "main".into() };
    for spec in [Spec::Worktree, Spec::Staged, Spec::Rev("main".into())] {
        assert!(gone.snapshot(&spec, &|_| true).is_err(), "{spec:?}");
    }
    assert!(gone.common_dir().is_err() && gone.worktrees().is_err());
    assert!(gone.ignored(&BTreeSet::from(["a"])).is_err());
    assert!(gone.trailers("a", "b", "k").is_err() && gone.file_at("a", "b").is_err());
    assert!(gone.set_note("a", "text").is_err() && gone.fetch_notes("origin").is_err());
    assert_eq!(gone.note("a"), None);
    let snap = one("a.ts", "0000000000000000000000000000000000000001");
    assert!(gone.contents(&snap, &["a.ts"], &mut |_, _, _| ()).is_err());
    assert!(gone.contents(&snap, &[], &mut |_, _, _| ()).is_ok(), "nothing to read needs no repository");
    assert!(gone.ignored(&BTreeSet::new()).unwrap().is_empty());
}

fn one(path: &str, blob: &str) -> Snapshot {
    Snapshot { files: [(path.into(), File { blob: blob.into() })].into(), ..Snapshot::default() }
}

#[test]
fn a_blob_that_is_not_there_is_skipped() {
    let tmp = init(&[("a.ts", "1;")]);
    let repo = Repo::discover(tmp.path(), "main").unwrap();
    for blob in ["no hex", "0000000000000000000000000000000000000001"] {
        repo.contents(&one("a.ts", blob), &["a.ts"], &mut |p, _, _| panic!("read {p} of {blob}")).unwrap();
    }
}

#[test]
fn an_unknown_revision_is_named_in_the_error() {
    let tmp = init(&[("a.ts", "1;")]);
    let repo = Repo::discover(tmp.path(), "main").unwrap();
    let (bad, head) = (|| Box::new(Spec::Rev("nope".into())), || Box::new(Spec::Head));
    for spec in [*bad(), Spec::MergeBase(bad(), head()), Spec::MergeBase(head(), bad())] {
        let e = repo.snapshot(&spec, &|_| true).unwrap_err().to_string();
        assert!(e.contains("nope") && e.contains("unknown revision"), "{e}");
        assert!(repo.commit_of(&spec).is_err(), "{spec:?}");
    }
    assert!(repo.trailers("nope", "HEAD", "k").is_err() && repo.trailers("HEAD", "nope", "k").is_err());
    assert!(repo.file_at("nope", "a.ts").is_err());
}

#[test]
fn a_spec_stands_on_a_commit_if_there_is_one() {
    let empty = init(&[]);
    let repo = Repo::discover(empty.path(), "main").unwrap();
    let both = Spec::MergeBase(Box::new(Spec::Head), Box::new(Spec::Head));
    for spec in [Spec::Worktree, Spec::Staged, Spec::Head, Spec::Base, both] {
        assert_eq!(repo.commit_of(&spec).unwrap(), None, "{spec:?}");
    }
    assert_eq!(repo.base_since(None).unwrap(), None);

    let tmp = init(&[("a.ts", "1;")]);
    let repo = Repo::discover(tmp.path(), "main").unwrap();
    let head = git(tmp.path(), &["rev-parse", "HEAD"]);
    for spec in [Spec::Worktree, Spec::Staged, Spec::Head, Spec::Base] {
        assert_eq!(repo.commit_of(&spec).unwrap(), Some(head.clone()), "{spec:?}");
    }
    assert_eq!(repo.resolve(&Spec::Worktree).unwrap(), None, "the worktree itself is no commit");
    assert_eq!(repo.base_since(Some("no hex")).unwrap(), Some(head), "a lost start leaves the base");
}

#[test]
fn a_damaged_index_is_an_error() {
    let tmp = init(&[("a.ts", "1;")]);
    let repo = Repo::discover(tmp.path(), "main").unwrap();
    write(tmp.path(), ".git/index", "this is no index file, but it is long enough to be read as one");
    assert!(repo.snapshot(&Spec::Staged, &|_| true).is_err());
    assert!(repo.snapshot(&Spec::Worktree, &|_| true).is_err());
    assert!(repo.ignored(&BTreeSet::from(["a"])).is_err());
    assert!(repo.snapshot(&Spec::Head, &|_| true).is_ok(), "a commit does not need it");
}
