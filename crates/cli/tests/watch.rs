//! `session watch`: the state a display draws, pushed whole after each change.

mod common;

use std::io::{BufRead, BufReader};
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::{Receiver, channel};
use std::time::Duration;

use archagent_daemon::protocol::{Overview, Place};
use common::{CLEAN, LEAK, archagent, git, hook, put, repo, write_call};
use serde_json::json;

struct Watch {
    child: Child,
    states: Receiver<Overview>,
}

impl Drop for Watch {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

impl Watch {
    fn start(dir: &Path) -> Self {
        let mut child = Command::new(env!("CARGO_BIN_EXE_archagent"))
            .args(["--json", "session", "watch"])
            .current_dir(dir)
            .env_remove("ARCHAGENT_SESSION")
            .env_remove("ARCHAGENT_NO_DAEMON")
            .env("CLAUDE_CODE_SESSION_ID", "hook-test")
            .env("CLAUDE_PID", std::process::id().to_string())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let (tx, states) = channel();
        let lines = BufReader::new(child.stdout.take().unwrap()).lines();
        std::thread::spawn(move || {
            lines.map_while(Result::ok).all(|l| tx.send(serde_json::from_str(&l).unwrap()).is_ok());
        });
        Self { child, states }
    }

    /// The first state from now on that `want` accepts.
    fn until(&self, what: &str, want: impl Fn(&Overview) -> bool) -> Overview {
        let mut last = None;
        loop {
            match self.states.recv_timeout(Duration::from_secs(15)) {
                Ok(s) if want(&s) => return s,
                Ok(s) => last = Some(s),
                Err(e) => panic!("no state with {what} ({e}); the last one: {last:#?}"),
            }
        }
    }
}

fn counts(p: &Place) -> Option<(usize, usize, usize)> {
    p.change.as_ref().map(|c| (c.files, c.enforce, c.warn))
}

#[test]
fn a_watcher_sees_the_files_findings_worktrees_and_claims_of_its_session() {
    let tmp = repo();
    let d = tmp.path();
    let other = tempfile::tempdir().unwrap();
    let side = other.path().join("side");
    git(d, &["worktree", "add", "-q", "-b", "side", side.to_str().unwrap()]);

    let w = Watch::start(d);
    let s = w.until("a first check", |s| s.worktrees[0].change.is_some());
    assert_eq!((s.worktrees.len(), counts(&s.worktrees[0])), (1, Some((0, 0, 0))));
    let rules = s.worktrees[0].rules.as_ref().unwrap();
    assert!(rules.sha.len() == 8 && rules.enforce > 0, "{rules:?}");

    put(d, "src/export/track.ts", "export const track = 2;\n");
    w.until("a changed file and no finding", |s| counts(&s.worktrees[0]) == Some((1, 0, 0)));
    put(d, "src/export/track.ts", LEAK);
    let s = w.until("the import", |s| counts(&s.worktrees[0]) == Some((1, 1, 0)));
    let open = &s.worktrees[0].change.as_ref().unwrap().open[0];
    assert!(open.enforce && open.path == "src/export/track.ts" && open.line == 1, "{open:?}");
    put(d, "src/export/track.ts", CLEAN);
    w.until("the fix", |s| counts(&s.worktrees[0]) == Some((0, 0, 0)));

    hook(d, true, "PreToolUse", write_call(&side, "src/export/track.ts", "export const track = 3;\n"));
    let s = w.until("the other worktree", |s| s.worktrees.len() == 2);
    assert_eq!(s.worktrees[1].root, side.canonicalize().unwrap());

    assert!(archagent(d, &["claim", "acquire", "layer:ui"], "").status.success());
    let s = w.until("the claim", |s| s.claims.iter().any(|c| c.scope == "layer:ui"));
    let first = &s.claims[0];
    let (scope, reason) = (first.scope.as_str(), first.reason.as_deref());
    assert_eq!((scope, reason), ("symbol:src/export/track.ts#track", Some("first edit: src/export/track.ts")));
    assert!(s.claims.iter().all(|c| c.session == s.session), "{:?}", s.claims);

    let mut w = w;
    assert!(archagent(d, &["session", "end", &s.session], "").status.success());
    assert!(w.child.wait().unwrap().success(), "the end of the session ends the watch");
    archagent(d, &["daemon", "stop"], "");
}

#[test]
fn work_committed_to_the_base_branch_still_counts() {
    let tmp = repo();
    let d = tmp.path();
    hook(d, true, "SessionStart", json!({ "source": "startup" }));
    put(d, "src/export/track.ts", LEAK);
    git(d, &["commit", "-qam", "straight to main"]);
    let w = Watch::start(d);
    w.until("the committed import", |s| counts(&s.worktrees[0]) == Some((1, 1, 0)));
    archagent(d, &["daemon", "stop"], "");
}

#[test]
fn without_rules_there_is_nothing_to_watch_and_no_daemon_starts() {
    let tmp = tempfile::tempdir().unwrap();
    let d = tmp.path();
    git(d, &["init", "-q", "-b", "main"]);
    let out = archagent(d, &["session", "watch"], "");
    assert_eq!(out.status.code(), Some(3));
    assert!(out.stdout.is_empty() && !d.join(".git/archagent").exists());
}
