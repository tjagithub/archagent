//! `parse_range` and `Spec` names, the grammar of `git diff`.

mod support;

use archagent_snapshot::{Repo, Spec, parse_range};
use proptest::prelude::*;
use support::{git, init};

fn args(a: &[&str]) -> Vec<String> {
    a.iter().map(|s| s.to_string()).collect()
}

/// A revision without range syntax: no dots and no `^!` suffix.
fn rev() -> impl Strategy<Value = String> {
    "[A-Za-z0-9_/~^-]{1,12}".prop_filter("no ^! suffix", |r| !r.ends_with('^'))
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(256))]

    #[test]
    fn parse_range_never_panics(a in proptest::collection::vec("\\PC{0,12}", 0..4)) {
        let got = parse_range(&a);
        prop_assert_eq!(got.is_err(), a.len() > 2);
    }

    #[test]
    fn a_named_spec_keeps_its_name(r in rev()) {
        let want = if r == "HEAD" { "head".to_string() } else { r.clone() };
        prop_assert_eq!(Spec::named(&r).name(), want);
    }

    #[test]
    fn two_dots_and_two_args_agree(a in rev(), b in rev()) {
        prop_assert_eq!(parse_range(&[format!("{a}..{b}")]).unwrap(), parse_range(&args(&[&a, &b])).unwrap());
    }

    #[test]
    fn three_dots_compare_from_the_merge_base(a in rev(), b in rev()) {
        let (from, to) = parse_range(&[format!("{a}...{b}")]).unwrap();
        prop_assert_eq!(&to, &Spec::named(&b));
        prop_assert_eq!(from, Spec::MergeBase(Box::new(Spec::named(&a)), Box::new(to)));
    }

    #[test]
    fn one_commit_is_its_parent_to_itself(r in rev()) {
        let (from, to) = parse_range(&[format!("{r}^!")]).unwrap();
        prop_assert_eq!(from.name(), format!("{r}^"));
        prop_assert_eq!(to, Spec::Rev(r));
    }

    #[test]
    fn one_revision_compares_with_the_worktree(r in rev()) {
        prop_assume!(r != "staged");
        prop_assert_eq!(parse_range(std::slice::from_ref(&r)).unwrap(), (Spec::named(&r), Spec::Worktree));
    }
}

#[test]
fn an_empty_side_of_a_range_is_head() {
    let head = || Spec::Head;
    assert_eq!(parse_range(&args(&["..feat"])).unwrap(), (head(), Spec::Rev("feat".into())));
    assert_eq!(parse_range(&args(&["main.."])).unwrap(), (Spec::Rev("main".into()), head()));
    assert_eq!(parse_range(&args(&["..."])).unwrap(), (Spec::MergeBase(Box::new(head()), Box::new(head())), head()));
}

#[test]
fn special_names() {
    let named = ["base", "head", "HEAD", "staged", "worktree"].map(Spec::named);
    assert_eq!(named, [Spec::Base, Spec::Head, Spec::Head, Spec::Staged, Spec::Worktree]);
    assert_eq!(Spec::MergeBase(Box::new(Spec::Base), Box::new(Spec::Rev("x".into()))).name(), "merge-base(base, x)");
}

#[test]
fn a_special_name_names_itself() {
    for name in ["base", "head", "staged", "worktree"] {
        assert_eq!(Spec::named(name).name(), name);
    }
}

#[test]
fn the_default_branch_is_the_one_a_clone_records() {
    let tmp = init(&[("a.ts", "1;")]);
    let d = tmp.path();
    git(d, &["branch", "-q", "-m", "team/trunk"]);
    assert_eq!(Repo::discover(d, "main").unwrap().default_branch(), None, "no remote");
    let parent = tempfile::tempdir().unwrap();
    git(parent.path(), &["clone", "-q", d.to_str().unwrap(), "clone"]);
    let clone = Repo::discover(&parent.path().join("clone"), "main").unwrap();
    assert_eq!(clone.default_branch().as_deref(), Some("team/trunk"));
}
