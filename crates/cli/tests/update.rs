//! `update check`: only the binary the launcher runs replaces itself.

use std::process::Command;

#[test]
fn a_binary_outside_the_home_does_not_update() {
    let home = tempfile::tempdir().unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_archagent"))
        .args(["update", "check"])
        .env("ARCHAGENT_HOME", home.path())
        .env("ARCHAGENT_REPO", "example/none")
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(2));
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(err.contains("only the binary that plugin/bin/archagent runs"), "{err}");
    assert!(std::fs::read_dir(home.path()).unwrap().next().is_none(), "nothing written to the home");
}
