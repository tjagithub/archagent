//! Links and submodules: paths that exist, but have no text of their own to check.

mod support;

use std::os::unix::fs::symlink;

use archagent_snapshot::{Repo, Spec};
use support::{git, init, write};

const SPECS: [Spec; 3] = [Spec::Head, Spec::Staged, Spec::Worktree];

#[test]
fn a_link_is_known_but_not_read_wherever_it_is_seen() {
    let tmp = init(&[("src/real.ts", "export const a = 1;\n")]);
    let d = tmp.path();
    symlink("src/real.ts", d.join("link.ts")).unwrap();
    symlink("src", d.join("dir.ts")).unwrap();
    symlink("nowhere", d.join("broken.ts")).unwrap();
    git(d, &["add", "link.ts", "dir.ts", "broken.ts"]);
    git(d, &["commit", "-q", "-m", "links"]);
    symlink("src/real.ts", d.join("untracked.ts")).unwrap();

    let repo = Repo::discover(d, "main").unwrap();
    for spec in SPECS {
        let snap = repo.snapshot(&spec, &|_| true).unwrap();
        assert_eq!(snap.files.keys().collect::<Vec<_>>(), ["src/real.ts"], "{spec:?}");
        for link in ["link.ts", "dir.ts", "broken.ts"] {
            assert!(snap.others.contains(link), "{link} in {spec:?}");
        }
        assert_eq!(snap.others.contains("untracked.ts"), spec == Spec::Worktree);
    }
    let [head, _, worktree] = SPECS.map(|s| repo.snapshot(&s, &|_| true).unwrap());
    assert!(head.changed_paths(&worktree).is_empty(), "a link nobody touched is no change");
}

#[test]
fn a_script_that_can_run_is_still_a_file() {
    use std::os::unix::fs::PermissionsExt;
    let tmp = init(&[("a.ts", "1;\n")]);
    let d = tmp.path();
    write(d, "run.ts", "2;\n");
    std::fs::set_permissions(d.join("run.ts"), std::fs::Permissions::from_mode(0o755)).unwrap();
    git(d, &["add", "run.ts"]);
    git(d, &["commit", "-q", "-m", "script"]);
    let repo = Repo::discover(d, "main").unwrap();
    for spec in SPECS {
        assert!(repo.snapshot(&spec, &|_| true).unwrap().files.contains_key("run.ts"), "{spec:?}");
    }
}

#[test]
fn a_submodule_is_known_but_not_read() {
    let tmp = init(&[("a.ts", "1;\n")]);
    let d = tmp.path();
    let sha = git(d, &["rev-parse", "HEAD"]);
    git(d, &["update-index", "--add", "--cacheinfo", &format!("160000,{sha},vendor/lib.ts")]);
    git(d, &["commit", "-q", "-m", "submodule"]);
    std::fs::create_dir_all(d.join("vendor/lib.ts")).unwrap();
    let repo = Repo::discover(d, "main").unwrap();
    for spec in [Spec::Head, Spec::Staged] {
        let snap = repo.snapshot(&spec, &|_| true).unwrap();
        assert!(snap.others.contains("vendor/lib.ts") && !snap.files.contains_key("vendor/lib.ts"), "{spec:?}");
    }
    assert!(!repo.snapshot(&Spec::Worktree, &|_| true).unwrap().files.contains_key("vendor/lib.ts"));
}
