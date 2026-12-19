//! Files that moved between two snapshots, over temporary git repositories.

mod support;

use std::collections::BTreeMap;

use archagent_snapshot::{Repo, Spec};
use proptest::prelude::*;
use support::{init, write};

fn moves(d: &std::path::Path) -> BTreeMap<String, String> {
    let repo = Repo::discover(d, "main").unwrap();
    let (before, after) =
        (repo.snapshot(&Spec::Head, &|_| true).unwrap(), repo.snapshot(&Spec::Worktree, &|_| true).unwrap());
    repo.moves(&before, &after).unwrap()
}

fn lines(tag: &str, n: usize) -> String {
    (0..n).map(|i| format!("{tag} line {i}\n")).collect()
}

#[test]
fn exact_moves_are_found_as_made() {
    let plan = proptest::collection::vec(any::<bool>(), 1..6);
    proptest!(ProptestConfig::with_cases(16), |(moved in plan)| {
        let texts: Vec<(String, String)> =
            (0..moved.len()).map(|i| (format!("src/f{i}.ts"), lines(&i.to_string(), 3))).collect();
        let tmp = init(&texts.iter().map(|(p, t)| (p.as_str(), t.as_str())).collect::<Vec<_>>());
        let mut want = BTreeMap::new();
        for ((path, text), m) in texts.iter().zip(&moved) {
            if *m {
                let to = format!("lib/g{}", &path[5..]);
                std::fs::remove_file(tmp.path().join(path)).unwrap();
                write(tmp.path(), &to, text);
                want.insert(path.clone(), to);
            }
        }
        prop_assert_eq!(moves(tmp.path()), want);
    });
}

#[test]
fn an_edited_move_is_found_while_most_text_stays() {
    let tmp = init(&[("a/x.ts", &lines("x", 10)), ("a/keep.ts", "k\n")]);
    let d = tmp.path();
    std::fs::remove_file(d.join("a/x.ts")).unwrap();
    write(d, "b/y.ts", &lines("x", 10).replace("x line 3", "changed"));
    assert_eq!(moves(d), BTreeMap::from([("a/x.ts".into(), "b/y.ts".into())]));
    write(d, "b/y.ts", &format!("{}{}", lines("x", 3), lines("other", 7)));
    assert!(moves(d).is_empty(), "too little text stayed");
}

#[test]
fn twins_are_each_paired_once_preferring_the_same_name() {
    let tmp = init(&[("a/x.ts", "same\n"), ("a/y.ts", "same\n")]);
    let d = tmp.path();
    std::fs::remove_dir_all(d.join("a")).unwrap();
    write(d, "b/y.ts", "same\n");
    write(d, "b/x.ts", "same\n");
    let want = BTreeMap::from([("a/x.ts".into(), "b/x.ts".into()), ("a/y.ts".into(), "b/y.ts".into())]);
    assert_eq!(moves(d), want);
}

#[test]
fn a_mass_move_compares_only_files_that_keep_their_name() {
    let n = 320;
    let text = |i: usize| format!("{}file {i}\n", lines("shared", 8));
    let files: Vec<(String, String)> = (0..n).map(|i| (format!("a/f{i}.ts"), text(i))).collect();
    let tmp = init(&files.iter().map(|(p, t)| (p.as_str(), t.as_str())).collect::<Vec<_>>());
    let d = tmp.path();
    std::fs::remove_dir_all(d.join("a")).unwrap();
    for i in 0..n {
        let name = if i == 0 { "renamed.ts".to_string() } else { format!("f{i}.ts") };
        write(d, &format!("b/{name}"), &format!("{}edited\n", text(i)));
    }
    let found = moves(d);
    assert_eq!(found.len(), n - 1, "every file that kept its name");
    assert!(!found.contains_key("a/f0.ts"), "the renamed file is not compared");
}

#[test]
fn files_only_added_or_only_removed_did_not_move() {
    let tmp = init(&[("a.ts", &lines("a", 20)), ("b.ts", &lines("b", 20))]);
    let d = tmp.path();
    write(d, "new.ts", &lines("new", 20));
    assert!(moves(d).is_empty(), "only added");
    std::fs::rename(d.join("a.ts"), d.join("moved.ts")).unwrap();
    assert_eq!(moves(d), [("a.ts".to_string(), "moved.ts".to_string())].into(), "an added file stays unpaired");
    std::fs::remove_file(d.join("moved.ts")).unwrap();
    std::fs::remove_file(d.join("new.ts")).unwrap();
    assert!(moves(d).is_empty(), "only removed");
    write(d, "c.ts", &lines("b", 20));
    std::fs::remove_file(d.join("b.ts")).unwrap();
    assert_eq!(moves(d), [("b.ts".to_string(), "c.ts".to_string())].into(), "a removed file stays unpaired");
}

#[test]
fn a_file_deleted_after_the_snapshot_did_not_move() {
    let tmp = init(&[("a.ts", &lines("a", 20))]);
    let d = tmp.path();
    std::fs::rename(d.join("a.ts"), d.join("b.ts")).unwrap();
    write(d, "b.ts", &lines("a", 21));
    let repo = Repo::discover(d, "main").unwrap();
    let [head, worktree] = [Spec::Head, Spec::Worktree].map(|s| repo.snapshot(&s, &|_| true).unwrap());
    assert_eq!(repo.moves(&head, &worktree).unwrap().len(), 1);
    std::fs::remove_file(d.join("b.ts")).unwrap();
    assert!(repo.moves(&head, &worktree).unwrap().is_empty());
}
