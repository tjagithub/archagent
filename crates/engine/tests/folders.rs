//! Rules in the `archagent.toml` of a folder, over a temporary git repository.

use std::path::Path;
use std::process::Command;

use archagent_core::Status;
use archagent_engine::Engine;
use archagent_snapshot::Spec;

fn git(dir: &Path, args: &[&str]) {
    let user = ["-c", "user.name=t", "-c", "user.email=t@example.invalid", "-c", "commit.gpgsign=false"];
    let out = Command::new("git").current_dir(dir).args(user).args(args).output().unwrap();
    assert!(out.status.success(), "git {args:?}: {}", String::from_utf8_lossy(&out.stderr));
}

fn put(dir: &Path, path: &str, text: &str) {
    let p = dir.join(path);
    std::fs::create_dir_all(p.parent().unwrap()).unwrap();
    std::fs::write(p, text).unwrap();
}

const FOLDER: &str = "[[layer]]\nname = \"a\"\npaths = [\"a/**\"]\n[[layer]]\nname = \"b\"\npaths = [\"b/**\"]\n";

fn keys(d: &Path) -> Vec<(String, Status)> {
    let report = Engine::open(d).unwrap().check(&Spec::Worktree, &Spec::Worktree, &[]).unwrap();
    report.compared.into_iter().map(|c| (c.finding.key, c.status)).collect()
}

fn repo() -> tempfile::TempDir {
    let tmp = tempfile::tempdir().unwrap();
    let d = tmp.path();
    git(d, &["init", "-q", "-b", "main"]);
    put(d, "archagent.toml", "[modules]\nlayers = \"enforce\"\n");
    put(d, "svc/archagent.toml", FOLDER);
    put(d, "svc/a/x.ts", "import '../b/y';\n");
    put(d, "svc/b/y.ts", "export const y = 1;\n");
    put(d, "other/a/x.ts", "import '../b/y';\n");
    put(d, "other/b/y.ts", "export const y = 1;\n");
    git(d, &["add", "."]);
    git(d, &["commit", "-q", "-m", "base"]);
    tmp
}

#[test]
fn a_folder_s_layers_judge_its_own_subtree_only() {
    let tmp = repo();
    let want = [("layers:svc/a/x.ts:svc/b/y.ts".to_string(), Status::Unchanged)];
    assert_eq!(keys(tmp.path()), want);
}

#[test]
fn a_changed_folder_file_makes_the_engine_outdated() {
    let tmp = repo();
    let engine = Engine::open(tmp.path()).unwrap();
    assert!(engine.is_current());
    put(tmp.path(), "svc/archagent.toml", "");
    assert!(!engine.is_current());
    assert!(keys(tmp.path()).is_empty());
}

#[test]
fn a_folder_file_may_not_set_behaviour() {
    let tmp = repo();
    put(tmp.path(), "svc/archagent.toml", "[delivery]\nbudget = 1\n");
    assert!(Engine::open(tmp.path()).is_err());
}
