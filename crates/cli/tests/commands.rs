//! Commands that answer the same with and without a daemon, and what happens when the daemon cannot run.

mod common;

use std::fs::{File, create_dir_all};

use common::{LEAK, Repo, git, put};

const VIEWS: &str = "\n[[view]]\nname = \"old\"\npaths = [\"src/export/**\"]\ncomplexity = { max_cognitive = 10 }\n";
const KEY: &str = "layers:src/export/track.ts:src/ui/time.ts";

/// The answer through the daemon, after it proved equal to the one made in-process.
fn both(r: &Repo, args: &[&str]) -> (i32, String, String) {
    let with = r.cli(args, &[]);
    assert_eq!(with, r.cli(&[&["--no-daemon"], args].concat(), &[]), "{args:?}");
    with
}

#[test]
fn a_check_exits_1_on_an_enforced_finding_with_and_without_the_daemon() {
    let r = Repo::new();
    let (code, out, _) = both(&r, &["check", "run"]);
    assert!(code == 0 && out.ends_with("\nok\n"), "{out}");
    put(r.path(), "src/export/track.ts", LEAK);
    let (code, out, _) = both(&r, &["check", "run"]);
    assert!(code == 1 && out.contains("enforce layers new (1)") && out.contains("FAIL: "), "{out}");
    for extent in ["change", "touched", "global"] {
        let (code, out, _) = both(&r, &["--json", "check", "run", "--extent", extent]);
        let out: serde_json::Value = serde_json::from_str(&out).unwrap();
        assert_eq!((code, &out["extent"], &out["selection"]["fails"]), (1, &extent.into(), &true.into()));
    }
    let (code, out, _) = both(&r, &["check", "run", "--accept", KEY]);
    assert!(code == 0 && out.contains(" 1 accepted."), "{out}");
    let (code, _, err) = both(&r, &["check", "run", "no-such-rev"]);
    assert!(code == 2 && err.contains("no-such-rev"), "{err}");
}

#[test]
fn modules_and_the_views_of_a_path_show_levels_sources_and_parameters() {
    let r = Repo::new();
    put(r.path(), "archagent.toml", &(common::CONFIG.to_owned() + VIEWS));
    let (_, modules, _) = both(&r, &["module", "list"]);
    assert!(modules.lines().any(|l| l == "enforce  layers"), "{modules}");
    assert!(modules.contains("  requires axis:name, "), "{modules}");
    let (_, view, _) = both(&r, &["view", "show", "src/export/track.ts"]);
    let complexity = view.lines().find(|l| l.contains("complexity")).unwrap();
    assert!(view.starts_with("src/export/track.ts\n") && complexity.contains("  from "), "{view}");
    assert!(complexity.contains("old") && complexity.ends_with("max_cognitive=10"), "{view}");
    let (_, other, _) = both(&r, &["--json", "view", "show", "src/ui/time.ts"]);
    assert!(other.contains("\"path\":\"src/ui/time.ts\"") && !other.contains("max_cognitive"), "{other}");
}

#[test]
fn a_module_without_its_input_says_why_it_is_inactive() {
    let r = Repo::new();
    put(r.path(), "archagent.toml", "");
    let (_, out, _) = both(&r, &["module", "list"]);
    assert!(out.lines().any(|l| l.contains(" layers  (inactive: ")), "{out}");
}

#[test]
fn the_environment_turns_the_daemon_off_unless_it_is_empty_or_0() {
    let r = Repo::new();
    for (v, code) in [("1", 3), ("yes", 3), ("", 0), ("0", 0)] {
        assert_eq!(r.cli(&["check", "run"], &[("ARCHAGENT_NO_DAEMON", v)]).0, 0);
        assert_eq!(r.cli(&["daemon", "status"], &[]).0, code, "a daemon after ARCHAGENT_NO_DAEMON={v:?}");
    }
}

#[test]
fn commands_on_the_daemon_s_state_refuse_to_run_without_it() {
    let r = Repo::new();
    for (args, name) in [
        (&["daemon", "start"][..], "daemon"),
        (&["events", "watch"], "events"),
        (&["session", "list"], "session"),
        (&["findings", "next"], "findings"),
        (&["claim", "list"], "claim"),
        (&["view", "tree"], "view open|close|tree"),
        (&["worktree", "list"], "worktree"),
        (&["check", "run", "--view", "v1"], "--view"),
    ] {
        let (code, out, err) = r.cli(args, &[("ARCHAGENT_NO_DAEMON", "1")]);
        assert!(
            code == 2 && out.is_empty() && err.contains(name) && err.contains("needs the daemon"),
            "{args:?}: {err}"
        );
    }
    assert_eq!(r.cli(&["--no-daemon", "check", "run", "--view", ""], &[]).0, 0, "an empty view is no view");
}

#[test]
fn a_daemon_starts_once_shows_its_state_and_stops() {
    let r = Repo::new();
    let none = "archagent: no daemon runs for this repository\n";
    assert_eq!(r.cli(&["daemon", "status"], &[]), (3, String::new(), none.into()));
    assert_eq!(r.cli(&["daemon", "stop"], &[]), (0, String::new(), none.into()));
    let pid = r.json(&["daemon", "start"])["pid"].as_u64().unwrap();
    for verb in ["start", "status"] {
        let text = r.ok(&["daemon", verb]);
        assert!(text.starts_with(&format!("daemon pid {pid} build ")), "{text}");
    }
    let (code, _, err) = r.cli(&["daemon", "run"], &[]);
    assert!(code == 2 && err.starts_with("archagent: ") && !err.contains("daemon: "), "{err}");
    let (code, _, err) = r.cli(&["daemon", "stop"], &[]);
    assert_eq!((code, err), (0, format!("archagent: stopped daemon pid {pid}\n")));

    let plain = tempfile::tempdir().unwrap();
    let at = plain.path().to_str().unwrap();
    for verb in ["run", "status", "start"] {
        assert_eq!(r.cli(&["-C", at, "daemon", verb], &[]).0, 2, "daemon {verb} outside a repository");
    }
}

#[test]
fn worktrees_are_listed_with_their_branch_and_last_summary() {
    let r = Repo::new();
    put(r.path(), "src/export/track.ts", LEAK);
    r.cli(&["check", "run"], &[]);
    let list = r.json(&["worktree", "list"]);
    assert_eq!((list.as_array().unwrap().len(), &list[0]["branch"]), (1, &"main".into()));
    let text = r.ok(&["worktree", "list"]);
    assert!(text.trim_end().lines().count() == 1 && text.contains(" (main)  "), "{text}");
}

/// A daemon that cannot start is not an error for a command that can do without it.
#[test]
fn when_the_daemon_cannot_start_checks_and_hooks_run_in_process() {
    let r = Repo::new();
    put(r.path(), ".git/archagent", "a file where the daemon's directory goes");
    put(r.path(), "src/export/track.ts", LEAK);
    let (code, out, err) = r.cli(&["check", "run"], &[]);
    assert!(code == 1 && out.contains("FAIL: "), "{out}{err}");
    assert!(err.starts_with("archagent: daemon unavailable (") && err.ends_with("); running in-process\n"), "{err}");
    let stop = common::hook(r.path(), true, "Stop", serde_json::json!({}));
    assert_eq!(stop["decision"], "block", "{stop}");
    for args in [&["claim", "list"][..], &["session", "list"], &["view", "tree"], &["events", "watch"]] {
        let (code, _, err) = r.cli(args, &[]);
        assert_eq!((code, err.matches("os error").count()), (2, 1), "{args:?} tells the cause once: {err}");
    }
}

/// Rules that cannot be read are the daemon's error: the same answer comes back, and no second engine tries.
#[test]
fn rules_that_do_not_parse_are_an_error_that_never_blocks_an_edit() {
    let r = Repo::new();
    put(r.path(), "archagent.toml", "not [toml");
    let (code, _, err) = both(&r, &["check", "run"]);
    assert!(code == 2 && err.contains("archagent.toml: TOML parse error"), "{err}");
    let mut event = common::write_call(r.path(), "src/export/track.ts", LEAK);
    let more = serde_json::json!({ "hook_event_name": "PreToolUse", "session_id": "s", "cwd": r.path() });
    event.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
    for args in [&["hook", "claude"][..], &["--no-daemon", "hook", "claude"]] {
        let out = common::archagent(r.path(), args, &event.to_string());
        let err = String::from_utf8_lossy(&out.stderr);
        assert!(out.status.code() == Some(1) && out.stdout.is_empty(), "exit 2 would block the agent: {err}");
        assert!(err.contains("TOML parse error") && !err.contains("running in-process"), "{err}");
    }
}

/// Another process holds the daemon's lock but does not answer: no second engine is started beside it.
#[test]
fn while_a_daemon_still_starts_nothing_runs_in_process() {
    let r = Repo::new();
    let dir = r.path().join(".git/archagent");
    create_dir_all(&dir).unwrap();
    let held = File::create(dir.join("daemon.lock")).unwrap();
    held.lock().unwrap();
    let (code, out, err) = r.cli(&["check", "run"], &[]);
    assert!(code == 2 && out.is_empty() && err.contains("did not start or stop"), "{out}{err}");
    let event = serde_json::json!({ "hook_event_name": "Stop", "session_id": "s", "cwd": r.path() }).to_string();
    let out = common::archagent(r.path(), &["hook", "claude"], &event);
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(out.status.code() == Some(1) && err.contains("did not start or stop"), "{err}");
}

#[test]
fn a_binary_that_is_already_the_wanted_commit_is_up_to_date() {
    let r = Repo::new();
    let home = tempfile::tempdir().unwrap();
    let bin = home.path().join("bin/archagent");
    create_dir_all(bin.parent().unwrap()).unwrap();
    std::fs::copy(env!("CARGO_BIN_EXE_archagent"), &bin).unwrap();
    git(r.path(), &["branch", "wanted"]);
    let head = std::fs::read_to_string(r.path().join(".git/refs/heads/wanted")).unwrap();
    put(home.path(), "bin/archagent.from", &head);
    let run = |args: &[&str]| {
        let mut c = std::process::Command::new(&bin);
        c.args(args).env("ARCHAGENT_HOME", home.path()).env("ARCHAGENT_SOURCE", r.path());
        let out = c.env("ARCHAGENT_BRANCH", "wanted").output().unwrap();
        assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
        String::from_utf8(out.stdout).unwrap()
    };
    let head = head.trim();
    assert_eq!(run(&["update", "check"]), format!("archagent is up to date ({head})\n"));
    assert_eq!(run(&["--json", "update", "check"]), format!("{{\"from\":\"{head}\",\"installed\":null}}\n"));
}
