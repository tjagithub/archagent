//! The trial merge finds a conflict when `git merge-file` does, with the diff algorithm that `git merge` uses.

use std::path::Path;
use std::process::Command;

use proptest::prelude::*;

use super::*;

fn git(dir: &Path, args: &[&str]) -> std::process::Output {
    Command::new("git").arg("-C").arg(dir).args(args).output().unwrap()
}

fn repo() -> tempfile::TempDir {
    let tmp = tempfile::tempdir().unwrap();
    assert!(git(tmp.path(), &["init", "-q", "-b", "main"]).status.success());
    tmp
}

fn gix_hunks(dir: &Path, base: &str, ours: &str, theirs: &str) -> Vec<Hunk> {
    let repo = git::open(dir).unwrap();
    merge(&repo, "a.txt", Some(base.as_bytes()), ours.as_bytes(), theirs.as_bytes()).unwrap().unwrap_or_default()
}

fn git_hunks(dir: &Path, base: &str, ours: &str, theirs: &str) -> Vec<Hunk> {
    for (name, text) in [("base", base), ("ours", ours), ("theirs", theirs)] {
        std::fs::write(dir.join(name), text).unwrap();
    }
    let size = format!("--marker-size={MARKER}");
    let args = ["merge-file", "-p", "--diff-algorithm=histogram", &size, "-L", OURS, "-L", "base", "-L", THEIRS];
    let out = git(dir, &[&args[..], &["ours", "base", "theirs"]].concat());
    assert!(out.status.code().is_some_and(|c| c < 128), "{}", String::from_utf8_lossy(&out.stderr));
    hunks(&String::from_utf8_lossy(&out.stdout))
}

#[test]
fn fixtures_merge_as_git_merges_them() {
    let tmp = repo();
    let base = "use a;\n\nfn one() {\n    1\n}\n\nfn two() {\n    2\n}\n";
    let hunk = |ours: &str, theirs: &str| vec![Hunk { ours: ours.into(), theirs: theirs.into() }];
    for (why, ours, theirs, want) in [
        ("two methods", base.replace("    1", "    10"), base.replace("    2", "    20"), vec![]),
        ("the same change", base.replace("    1", "    10"), base.replace("    1", "    10"), vec![]),
        ("one line", base.replace("    1", "    10"), base.replace("    1", "    11"), hunk("    10\n", "    11\n")),
        ("an import each", base.replace("use a;", "use a;\nuse b;"), base.replace("use a;", "use a;\nuse c;"), {
            hunk("use b;\n", "use c;\n")
        }),
        ("a removal", base.replace("    1\n", ""), base.replace("    1", "    11"), hunk("", "    11\n")),
        ("a line of =", base.replace("    1", "======="), base.replace("    1", "    11"), {
            hunk("=======\n", "    11\n")
        }),
    ] {
        assert_eq!(gix_hunks(tmp.path(), base, &ours, &theirs), want, "{why}");
        assert_eq!(git_hunks(tmp.path(), base, &ours, &theirs), want, "git: {why}");
    }
}

fn lines() -> impl Strategy<Value = Vec<String>> {
    prop::collection::vec("[a-e]{1,2}", 0..12)
}

/// `base` with some lines replaced, removed or followed by a new one.
fn edited(base: &[String], edits: &[(u8, String)]) -> String {
    let mut out = String::new();
    for (i, line) in base.iter().enumerate() {
        match edits.get(i) {
            Some((0, new)) => out += &format!("{new}\n"),
            Some((1, _)) => {}
            Some((2, new)) => out += &format!("{line}\n{new}\n"),
            _ => out += &format!("{line}\n"),
        }
    }
    out
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(96))]
    #[test]
    fn a_clash_is_a_conflict_of_git(
        base in lines(),
        ours in prop::collection::vec((0u8..9, "[a-e]{1,2}"), 12),
        theirs in prop::collection::vec((0u8..9, "[a-e]{1,2}"), 12),
    ) {
        let tmp = repo();
        let (ours, theirs) = (edited(&base, &ours), edited(&base, &theirs));
        let base: String = base.iter().map(|l| format!("{l}\n")).collect();
        let want = git_hunks(tmp.path(), &base, &ours, &theirs);
        let got = gix_hunks(tmp.path(), &base, &ours, &theirs);
        // Where lines repeat, a diff has several equal answers, so the two can cut the same conflict elsewhere.
        prop_assert_eq!(got.is_empty(), want.is_empty(), "gix {:?}, git {:?}", got, want);
        for h in got {
            prop_assert!(ours.contains(&h.ours) && theirs.contains(&h.theirs), "{:?}", h);
        }
    }
}
