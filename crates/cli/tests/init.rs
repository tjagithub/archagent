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

#[test]
fn a_user_template_is_listed_and_copied_without_a_reference_to_it() {
    let tmp = workspace();
    let cfg = tempfile::tempdir().unwrap();
    put(cfg.path(), "archagent/rules/team.toml", "[modules]\nlayers = \"warn\"\n");
    let with = |args: &[&str]| {
        let out = std::process::Command::new(env!("CARGO_BIN_EXE_archagent"))
            .args(args)
            .current_dir(tmp.path())
            .env("XDG_CONFIG_HOME", cfg.path())
            .output()
            .unwrap();
        (out.status.code(), String::from_utf8(out.stdout).unwrap())
    };
    let (_, list) = with(&["init", "--list"]);
    assert!(list.contains("team") && list.contains("team.toml") && list.contains("hexagonal"), "{list}");
    assert_eq!(with(&["init", "--from", "team"]).0, Some(0));
    let written = std::fs::read_to_string(tmp.path().join("archagent.toml")).unwrap();
    assert!(written.ends_with("[modules]\nlayers = \"warn\"\n") && !written.contains("extends"), "{written}");
}
