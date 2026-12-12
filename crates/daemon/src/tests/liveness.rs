//! Sessions end when their agent process exits: on start, when tracked, and as the kernel reports it.

use std::process::{Command, Stdio};
use std::sync::Arc;
use std::time::{Duration, Instant};

use archagent_broker::Look;
use archagent_store::{EndReason, NewSession, Store};

use crate::state::State;
use crate::{Options, agent, liveness};

fn state() -> (tempfile::TempDir, Arc<State>) {
    let tmp = tempfile::tempdir().unwrap();
    let opts = Options { workers: 1, queue: 1, ..Options::default() };
    let store = Store::in_memory().unwrap();
    let state = State::new(tmp.path().into(), tmp.path().join("daemon.sock"), opts, store).unwrap();
    (tmp, state)
}

fn register(state: &State, pid: Option<u32>, pid_start: Option<String>) -> String {
    let new = NewSession { worktree: "/w".into(), pid, pid_start, ..NewSession::default() };
    state.store.register(&new).unwrap().id
}

fn ended(state: &State, id: &str) -> Option<EndReason> {
    let s = state.store.session(id).unwrap();
    s.ended.and(s.end_reason)
}

/// A process that ran and was reaped; its PID names no process for a while.
fn gone_pid() -> u32 {
    let mut child = Command::new("true").spawn().unwrap();
    child.wait().unwrap();
    child.id()
}

#[test]
fn on_start_the_sessions_of_exited_or_replaced_processes_end() {
    let (_tmp, state) = state();
    let me = std::process::id();
    let gone = register(&state, Some(gone_pid()), None);
    let reused = register(&state, Some(me), Some("Thu Jan  1 00:00:00 1970".into()));
    let mine = register(&state, Some(me), agent::start_time(me));
    let unknown_start = register(&state, Some(me), None);
    let no_pid = register(&state, None, None);
    liveness::resume(&state);
    assert_eq!(ended(&state, &gone), Some(EndReason::ProcessExited));
    assert_eq!(ended(&state, &reused), Some(EndReason::ProcessExited), "the PID now names another process");
    for id in [&mine, &unknown_start, &no_pid] {
        assert_eq!(ended(&state, id), None, "session {id} stays open");
    }
    assert!(state.exits.watches(me));
}

#[test]
fn tracking_a_process_that_already_exited_ends_its_session() {
    let (_tmp, state) = state();
    let pid = gone_pid();
    let id = register(&state, Some(pid), None);
    let other = register(&state, Some(std::process::id()), None);
    liveness::track(&state, pid);
    assert_eq!(ended(&state, &id), Some(EndReason::ProcessExited));
    assert_eq!(ended(&state, &other), None);
    assert!(!state.exits.watches(pid));
}

#[test]
fn a_session_ends_when_the_kernel_reports_its_process_exit() {
    let (_tmp, state) = state();
    let mut child = Command::new("cat").stdin(Stdio::piped()).stdout(Stdio::null()).spawn().unwrap();
    let pid = child.id();
    let id = register(&state, Some(pid), None);
    liveness::track(&state, pid);
    assert!(state.exits.watches(pid) && ended(&state, &id).is_none());
    let watcher = state.join();
    let (weak, exits) = (Arc::downgrade(&state), state.exits.clone());
    std::thread::spawn(move || liveness::follow(&weak, &exits));
    drop(child.stdin.take());
    child.wait().unwrap();
    let deadline = Instant::now() + Duration::from_secs(20);
    let done = state.board.wait(|_, now| match ended(&state, &id) {
        Some(reason) => Look::Done(Some(reason)),
        None if now >= deadline => Look::Done(None),
        None => Look::Until(deadline),
    });
    assert_eq!(done, Some(EndReason::ProcessExited));
    state.leave(watcher);
}
