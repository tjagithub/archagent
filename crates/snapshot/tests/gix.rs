//! The gix reads match what the git CLI reports for the same repository.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::process::Command;

use archagent_snapshot::{Repo, Spec};

fn git(dir: &Path, args: &[&str]) -> String {
    let out = Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(["-c", "user.name=t", "-c", "user.email=t@example.com"])
        .args(args)
        .output()
        .expect("git runs");
    assert!(out.status.success(), "git {args:?}: {}", String::from_utf8_lossy(&out.stderr));
    String::from_utf8_lossy(&out.stdout).into_owned()
}

fn write(dir: &Path, path: &str, text: &str) {
    let path = dir.join(path);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

fn blobs(repo: &Repo, spec: Spec) -> BTreeMap<String, String> {
    let snap = repo.snapshot(&spec, &|_| true).unwrap();
    snap.files.into_iter().map(|(p, f)| (p, f.blob)).collect()
}

/// `<meta> <oid> ...\t<path>` lines into path → oid, the oid being field `at`.
fn listed(out: &str, at: usize) -> BTreeMap<String, String> {
    let rows = out.lines().filter_map(|l| l.split_once('\t'));
    rows.map(|(meta, path)| (path.to_string(), meta.split(' ').nth(at).unwrap().to_string())).collect()
}

#[test]
fn snapshots_match_the_git_cli() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path();
    git(dir, &["init", "-q", "-b", "main"]);
    write(dir, ".gitignore", "ignored/\n*.log\n");
    write(dir, "src/a.ts", "export const a = 1;\n");
    write(dir, "src/gone.ts", "export const g = 1;\n");
    git(dir, &["add", "."]);
    git(dir, &["commit", "-q", "-m", "first"]);
    write(dir, "src/a.ts", "export const a = 2;\n");
    git(dir, &["add", "src/a.ts"]);
    write(dir, "src/a.ts", "export const a = 3;\n");
    write(dir, "new/deep/x.ts", "export const x = 1;\n");
    write(dir, "ignored/y.ts", "export const y = 1;\n");
    write(dir, "z.log", "noise\n");
    std::fs::remove_file(dir.join("src/gone.ts")).unwrap();

    let repo = Repo::discover(&dir.join("src"), "main").unwrap();
    assert_eq!(repo.root, std::fs::canonicalize(dir).unwrap(), "discovered from a subdirectory");
    assert_eq!(blobs(&repo, Spec::Head), listed(&git(dir, &["ls-tree", "-r", "HEAD"]), 2));
    assert_eq!(blobs(&repo, Spec::Staged), listed(&git(dir, &["ls-files", "-s"]), 1));

    let mut expected = BTreeMap::new();
    for path in git(dir, &["ls-files", "-co", "--exclude-standard"]).lines().filter(|p| dir.join(p).exists()) {
        expected.insert(path.to_string(), git(dir, &["hash-object", path]).trim().to_string());
    }
    assert_eq!(blobs(&repo, Spec::Worktree), expected);
    assert!(expected.contains_key("new/deep/x.ts") && !expected.contains_key("ignored/y.ts"));

    let mut texts = Vec::new();
    let head = repo.snapshot(&Spec::Head, &|_| true).unwrap();
    repo.contents(&head, &["src/a.ts", "missing.ts"], &mut |p, _, t| texts.push((p.to_string(), t.to_string())))
        .unwrap();
    assert_eq!(texts, [("src/a.ts".to_string(), "export const a = 1;\n".to_string())]);
}

#[test]
fn files_that_are_not_kept_and_ignored_paths_are_known() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path();
    git(dir, &["init", "-q", "-b", "main"]);
    write(dir, ".gitignore", "out/\n*.gen.ts\n");
    write(dir, "a.ts", "");
    write(dir, "a.css", "");
    write(dir, "gone.css", "");
    git(dir, &["add", "."]);
    git(dir, &["commit", "-q", "-m", "first"]);
    write(dir, "new.svg", "");
    std::fs::remove_file(dir.join("gone.css")).unwrap();

    let repo = Repo::discover(dir, "main").unwrap();
    let others = |spec: Spec| repo.snapshot(&spec, &|p| p.ends_with(".ts")).unwrap().others;
    let set = |paths: &[&str]| paths.iter().map(|p| p.to_string()).collect::<BTreeSet<_>>();
    assert_eq!(*others(Spec::Head), set(&[".gitignore", "a.css", "gone.css"]));
    assert_eq!(*others(Spec::Staged), set(&[".gitignore", "a.css", "gone.css"]));
    assert_eq!(*others(Spec::Worktree), set(&[".gitignore", "a.css", "new.svg"]));

    let ignored = repo.ignored(&BTreeSet::from(["out", "out/x", "b.gen", "b.gen.js", "gone", "src/c"])).unwrap();
    assert_eq!(ignored, set(&["out", "out/x", "b.gen", "b.gen.js"]));
}

#[test]
fn worktrees_notes_trailers_and_files_match_the_git_cli() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().join("main");
    std::fs::create_dir(&dir).unwrap();
    git(&dir, &["init", "-q", "-b", "main"]);
    write(&dir, "a.txt", "one\n");
    git(&dir, &["add", "a.txt"]);
    git(&dir, &["commit", "-q", "-m", "first"]);
    let base = git(&dir, &["rev-parse", "HEAD"]).trim().to_string();
    git(&dir, &["commit", "-q", "--allow-empty", "-m", "second\n\nArchagent-Accept: one\narchagent-accept: two"]);
    let head = git(&dir, &["rev-parse", "HEAD"]).trim().to_string();
    git(&dir, &["worktree", "add", "-q", "-b", "side", "../side"]);

    let side = Repo::discover(&tmp.path().join("side"), "main").unwrap();
    let main = Repo::discover(&dir, "main").unwrap();
    assert_eq!(side.common_dir().unwrap(), main.common_dir().unwrap());
    let list = side.worktrees().unwrap();
    let got: Vec<_> = list.iter().map(|w| (std::fs::canonicalize(&w.root).unwrap(), w.branch.clone())).collect();
    assert_eq!(got, [(main.root.clone(), Some("main".into())), (side.root.clone(), Some("side".into()))]);
    assert_eq!(list[0].head.as_deref(), Some(head.as_str()));

    let found = main.trailers(&base, &head, "Archagent-Accept").unwrap();
    assert_eq!(found, [(head.clone(), "one".into()), (head.clone(), "two".into())]);
    assert_eq!(main.file_at(&base, "a.txt").unwrap().as_deref(), Some("one\n"));
    assert_eq!(main.file_at(&base, "b.txt").unwrap(), None);

    assert_eq!(main.note(&base), None);
    main.set_note(&base, "recorded\n").unwrap();
    assert_eq!(main.note(&base).as_deref(), Some("recorded\n"));
    assert_eq!(git(&dir, &["notes", "--ref", archagent_snapshot::NOTES_REF, "show", &base]), "recorded\n");
}
