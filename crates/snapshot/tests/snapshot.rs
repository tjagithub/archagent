//! Snapshots, revisions and blob IDs over temporary git repositories.

mod support;

use std::collections::BTreeMap;
use std::sync::Arc;

use archagent_snapshot::{File, Repo, Snapshot, Spec, blob_id};
use proptest::prelude::*;
use support::{git, git_in, init, write};

fn snap(files: &BTreeMap<String, String>) -> Snapshot {
    let files = files.iter().map(|(p, b)| (p.clone(), File { blob: b.clone() })).collect();
    Snapshot { files, others: Arc::default(), ..Snapshot::default() }
}

fn files() -> impl Strategy<Value = BTreeMap<String, String>> {
    proptest::collection::btree_map("[a-d]{1,2}", "[0-2]", 0..8)
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(256))]

    #[test]
    fn changed_paths_are_symmetric_sorted_and_exact(a in files(), b in files()) {
        let (x, y) = (snap(&a), snap(&b));
        let got = x.changed_paths(&y);
        prop_assert_eq!(&got, &y.changed_paths(&x));
        prop_assert!(got.windows(2).all(|w| w[0] < w[1]), "sorted, no repeats: {got:?}");
        let keys = a.keys().chain(b.keys());
        let mut want: Vec<String> = keys.filter(|p| a.get(*p) != b.get(*p)).cloned().collect();
        want.sort();
        want.dedup();
        prop_assert_eq!(got, want);
    }

    #[test]
    fn a_snapshot_has_no_changes_from_itself(a in files()) {
        prop_assert!(snap(&a).changed_paths(&snap(&a)).is_empty());
    }
}

#[test]
fn blob_id_agrees_with_git_hash_object() {
    let tmp = tempfile::tempdir().unwrap();
    proptest!(ProptestConfig::with_cases(16), |(bytes in proptest::collection::vec(any::<u8>(), 0..512))| {
        prop_assert_eq!(blob_id(&bytes), git_in(tmp.path(), &["hash-object", "--stdin"], Some(&bytes)));
    });
}

#[test]
fn the_parent_of_a_root_commit_is_the_empty_tree() {
    let tmp = init(&[("a.ts", "x")]);
    let repo = Repo::discover(tmp.path(), "main").unwrap();
    assert_eq!(repo.resolve(&Spec::Parent("HEAD".into())).unwrap(), None);
    let empty = repo.snapshot(&Spec::Parent("HEAD".into()), &|_| true).unwrap();
    assert!(empty.files.is_empty() && empty.label.ends_with("(empty)"), "{}", empty.label);
    assert!(repo.resolve(&Spec::Rev("no-such-rev".into())).is_err());
}

#[test]
fn a_repository_without_commits_is_empty_everywhere() {
    let tmp = init(&[]);
    write(tmp.path(), "a.ts", "x");
    let repo = Repo::discover(tmp.path(), "main").unwrap();
    for spec in [Spec::Head, Spec::Base, Spec::Staged] {
        assert!(repo.snapshot(&spec, &|_| true).unwrap().files.is_empty(), "{spec:?}");
    }
    assert_eq!(repo.commit_of(&Spec::Worktree).unwrap(), None);
    assert_eq!(repo.snapshot(&Spec::Worktree, &|_| true).unwrap().files.len(), 1);
}

#[test]
fn base_is_the_merge_base_with_the_target_or_its_remote_copy() {
    let tmp = init(&[("a.ts", "x")]);
    let d = tmp.path();
    let first = git(d, &["rev-parse", "HEAD"]);
    git(d, &["checkout", "-q", "-b", "work"]);
    write(d, "b.ts", "y");
    git(d, &["add", "."]);
    git(d, &["commit", "-q", "-m", "work"]);
    let head = git(d, &["rev-parse", "HEAD"]);
    let sha = |repo: &Repo, spec: &Spec| repo.resolve(spec).unwrap().map(|r| r.0);
    let repo = Repo::discover(d, "main").unwrap();
    assert_eq!(sha(&repo, &Spec::Base), Some(first.clone()));
    let merge = Spec::MergeBase(Box::new(Spec::Rev("main".into())), Box::new(Spec::Head));
    assert_eq!(sha(&repo, &merge), Some(first.clone()));
    assert_eq!(repo.commit_of(&Spec::Staged).unwrap(), Some(head.clone()));

    let elsewhere = Repo::discover(d, "trunk").unwrap();
    assert_eq!(sha(&elsewhere, &Spec::Base), Some(head), "no target: the base is HEAD");
    git(d, &["update-ref", "refs/remotes/origin/trunk", &first]);
    assert_eq!(sha(&elsewhere, &Spec::Base), Some(first), "the remote copy of the target");
}

#[test]
fn worktree_contents_name_the_blob_of_the_text_read() {
    let tmp = init(&[("a.ts", "one\n")]);
    let d = tmp.path();
    let repo = Repo::discover(d, "main").unwrap();
    let wt = repo.snapshot(&Spec::Worktree, &|_| true).unwrap();
    write(d, "a.ts", "two\n");
    let mut read = vec![];
    repo.contents(&wt, &["a.ts", "gone.ts"], &mut |p, b, t| read.push((p.to_string(), b.to_string(), t.to_string())))
        .unwrap();
    assert_eq!(read, [("a.ts".into(), blob_id(b"two\n"), "two\n".into())]);
    assert_ne!(wt.files["a.ts"].blob, blob_id(b"two\n"), "the snapshot keeps the blob it saw");
}

#[test]
fn file_at_reads_files_only() {
    let tmp = init(&[("dir/a.txt", "a\n")]);
    let repo = Repo::discover(tmp.path(), "main").unwrap();
    assert_eq!(repo.file_at("HEAD", "dir/a.txt").unwrap().as_deref(), Some("a\n"));
    assert_eq!(repo.file_at("HEAD", "dir").unwrap(), None, "a directory is no file");
    assert!(repo.file_at("no-such-rev", "dir/a.txt").is_err());
}
