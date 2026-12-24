use std::fs;
use std::io::Cursor;
use std::os::unix::fs::{PermissionsExt, symlink};
use std::path::{Path, PathBuf};
use std::time::Duration;

use proptest::prelude::*;
use serde_json::json;

use super::{Limits, Refusal, Server, ServerError, extended, frame, locate, missing_packages};

const TIME: Duration = Duration::from_secs(10);

/// A shell script that stands for the binary.
fn script(dir: &Path, name: &str, body: &str) -> PathBuf {
    let path = dir.join(name);
    fs::write(&path, format!("#!/bin/sh\n{body}\n")).unwrap();
    fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
    path
}

fn version(dir: &Path, name: &str, v: &str) -> PathBuf {
    script(dir, name, &format!("echo 'Version {v}'"))
}

#[test]
fn takes_the_candidate_of_the_repository_version() {
    let dir = tempfile::tempdir().unwrap();
    let candidates = [version(dir.path(), "old", "7.0.0"), version(dir.path(), "right", "7.1.2")];
    let found = locate(&candidates, "7.1.2", &[], TIME).unwrap();
    assert_eq!(found, candidates[1].canonicalize().unwrap());
}

#[test]
fn each_refusal_names_its_cause() {
    let dir = tempfile::tempdir().unwrap();
    let worktree = dir.path().join("repo");
    fs::create_dir(&worktree).unwrap();
    let outside = version(dir.path(), "tsc", "7.1.2");
    let inside = version(&worktree, "tsc", "7.1.2");
    let link_out = dir.path().join("link-in");
    symlink(&inside, &link_out).unwrap();
    let link_in = worktree.join("link-out");
    symlink(&outside, &link_in).unwrap();
    let refuse = |path: &Path| locate(&[path.into()], "7.1.2", std::slice::from_ref(&worktree), TIME).unwrap_err();

    assert!(matches!(locate(&[], "7.1.2", &[], TIME), Err(Refusal::NotSet)));
    assert!(matches!(refuse(Path::new("node_modules/tsc")), Refusal::Relative(_)));
    for path in [&inside, &link_out, &link_in] {
        assert!(matches!(refuse(path), Refusal::InWorktree { .. }), "{path:?}");
    }
    assert!(matches!(refuse(&dir.path().join("none")), Refusal::Unusable { .. }));
    assert!(matches!(refuse(&script(dir.path(), "other", "echo hello")), Refusal::Unusable { .. }));
    let old = refuse(&version(dir.path(), "old", "6.0.3")).to_string();
    assert!(old.contains("7.1.2") && old.contains("6.0.3"), "{old}");
}

/// The error of starting a child that reads and never answers.
fn silent(limits: Limits) -> ServerError {
    let dir = tempfile::tempdir().unwrap();
    let binary = script(dir.path(), "silent", "while read -r line; do :; done");
    Server::start(&binary, dir.path(), limits).err().unwrap()
}

#[test]
fn a_silent_server_runs_out_of_time() {
    let error = silent(Limits { time: Duration::from_millis(200), ..Limits::default() });
    assert!(matches!(error, ServerError::Time { method: "initialize", .. }), "{error}");
}

#[cfg(any(target_os = "macos", target_os = "linux"))]
#[test]
fn a_server_over_the_memory_limit_is_stopped() {
    let error = silent(Limits { memory: 1, ..Limits::default() });
    assert!(matches!(error, ServerError::Memory { .. }), "{error}");
}

#[test]
fn a_server_that_exits_names_what_it_said() {
    let dir = tempfile::tempdir().unwrap();
    let binary = script(dir.path(), "crash", "echo 'panic: no' >&2; exit 2");
    let error = Server::start(&binary, dir.path(), Limits::default()).err().unwrap();
    assert!(matches!(&error, ServerError::Exited { cause, .. } if cause == "panic: no"), "{error}");
}

#[test]
fn follows_relative_extends_inside_the_repository() {
    let text = r#"{ "extends": ["../base", "./near.json", "@tsconfig/strict", "../../out"] }"#;
    assert_eq!(extended("app/tsconfig.json", text), ["base.json", "app/near.json"]);
}

#[test]
fn a_declared_package_that_no_folder_holds_is_missing() {
    let dir = tempfile::tempdir().unwrap();
    let (root, app) = (dir.path(), dir.path().join("app"));
    fs::create_dir_all(root.join("node_modules/@x/up")).unwrap();
    fs::create_dir_all(app.join("node_modules/near")).unwrap();
    let manifest = r#"{ "dependencies": { "near": "1", "gone": "1", "maybe": "1" },
        "devDependencies": { "@x/up": "1" }, "optionalDependencies": { "maybe": "1" },
        "peerDependencies": { "theirs": "1" } }"#;
    assert_eq!(missing_packages(root, &app, manifest), ["gone"]);
}

proptest! {
    #[test]
    fn framing_round_trips(texts in prop::collection::vec(".*", 0..5)) {
        let mut wire = Vec::new();
        for text in &texts {
            frame::write(&mut wire, &json!({ "text": text })).unwrap();
        }
        let mut wire = Cursor::new(wire);
        for text in &texts {
            prop_assert_eq!(frame::read(&mut wire).unwrap(), Some(json!({ "text": text })));
        }
        prop_assert_eq!(frame::read(&mut wire).unwrap(), None);
    }

    #[test]
    fn framing_takes_any_bytes(bytes in prop::collection::vec(any::<u8>(), 0..200)) {
        let _ = frame::read(&mut Cursor::new(bytes));
    }
}
