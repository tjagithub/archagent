//! `init` on temporary repositories: a dry run, the write, the refusal to replace, and a first check that passes.

mod common;

use std::path::Path;

use common::{archagent, git, put};

fn workspace() -> tempfile::TempDir {
    let tmp = tempfile::tempdir().unwrap();
    let d = tmp.path();
    git(d, &["init", "-q", "-b", "main"]);
    put(d, "Cargo.toml", "[workspace]\nmembers = [\"crates/*\"]\n");
    put(d, "crates/core/Cargo.toml", "[package]\nname = \"core\"\n");
    put(d, "crates/app/Cargo.toml", "[package]\nname = \"app\"\n[dependencies]\ncore = { path = \"../core\" }\n");
    put(d, "crates/core/src/lib.rs", "pub fn f() {}\n");
    put(d, "crates/app/src/lib.rs", "pub fn g() {}\n");
    tmp
}

fn run(dir: &Path, args: &[&str]) -> (Option<i32>, String, String) {
    let out = archagent(dir, args, "");
    (out.status.code(), String::from_utf8(out.stdout).unwrap(), String::from_utf8(out.stderr).unwrap())
}

#[test]
fn a_dry_run_prints_the_file_and_writes_nothing() {
    let tmp = workspace();
    let (code, out, _) = run(tmp.path(), &["init", "--dry-run"]);
    assert_eq!(code, Some(0));
    assert!(out.contains("name = \"app\"\npaths = [\"crates/app/**\"]\nmay_import = [\"core\"]"), "{out}");
    assert!(!tmp.path().join("archagent.toml").exists());
}

#[test]
fn init_writes_once_and_the_first_check_passes() {
    let tmp = workspace();
    let d = tmp.path();
    let (code, out, _) = run(d, &["init"]);
    assert_eq!(code, Some(0), "{out}");
    assert!(out.contains("rust-workspace") && out.contains("commit"), "{out}");
    let (code, _, err) = run(d, &["init"]);
    assert_eq!(code, Some(2));
    assert!(err.contains("--force"), "{err}");
    assert_eq!(run(d, &["init", "--force", "--exclude", "app"]).0, Some(0));
    assert!(!std::fs::read_to_string(d.join("archagent.toml")).unwrap().contains("app"));
    assert_eq!(run(d, &["--no-daemon", "check", "run"]).0, Some(0));
}

#[test]
fn list_names_the_templates() {
    let tmp = workspace();
    let (_, out, _) = run(tmp.path(), &["init", "--list"]);
    for name in ["rust-workspace", "ts-monorepo", "hexagonal"] {
        assert!(out.contains(name), "{out}");
    }
}
