//! `check run` fails on a change that loosens its own rules, with the daemon and without.

mod common;

use common::*;

#[test]
fn check_run_fails_on_what_the_changed_rules_let_pass() {
    let r = Repo::new();
    put(r.path(), "src/export/track.ts", LEAK);
    put(r.path(), "archagent.toml", "");
    for args in [&["check", "run"][..], &["--no-daemon", "check", "run"]] {
        let (code, out, err) = r.cli(args, &[]);
        assert_eq!(code, 1, "{args:?}: {out}{err}");
        assert!(out.contains("Archagent-Accept-Rules: "), "{out}");
    }
}
