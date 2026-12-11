//! Ends sessions when their agent process exits, and counts live agents for `life`.

use std::sync::Weak;

use archagent_store::EndReason;

use crate::agent;
use crate::exits::Exits;
use crate::state::State;

/// On start: ends the sessions of processes that exited while no daemon ran, and watches the others.
pub(crate) fn resume(state: &State) {
    let Ok(open) = state.store.sessions(false) else { return };
    let tracked: Vec<_> = open.iter().filter_map(|s| Some((s, s.pid?))).collect();
    tracked.iter().for_each(|(_, pid)| watch(state, *pid));
    // Read after the watch starts, so an exit in between is an event.
    let starts = agent::start_times(&tracked.iter().map(|(_, pid)| *pid).collect::<Vec<_>>());
    for (s, pid) in tracked {
        if !starts.get(&pid).is_some_and(|now| s.pid_start.as_ref().is_none_or(|then| then == now)) {
            end(state, &s.id, pid);
        }
    }
    recount(state);
}

/// A session was registered with this process.
pub(crate) fn track(state: &State, pid: u32) {
    watch(state, pid);
    recount(state);
}

/// Ends the sessions of each process as it exits. The thread ends with the daemon's process.
pub(crate) fn follow(state: &Weak<State>, exits: &Exits) {
    while let Ok(pid) = exits.next() {
        let Some(state) = state.upgrade().filter(|s| !s.is_stopping()) else { return };
        exited(&state, pid);
        recount(&state);
    }
}

/// Counts the open sessions whose process is watched.
pub(crate) fn recount(state: &State) {
    state.set_live(|| {
        let open = state.store.sessions(false).unwrap_or_default();
        open.iter().filter(|s| s.pid.is_some_and(|p| state.exits.watches(p))).count()
    });
}

fn watch(state: &State, pid: u32) {
    match state.exits.watch(pid) {
        Ok(()) => {}
        Err(e) if e.raw_os_error() == Some(libc::ESRCH) => exited(state, pid),
        Err(e) => eprintln!("archagent: cannot watch pid {pid}: {e}"),
    }
}

fn exited(state: &State, pid: u32) {
    let open = state.store.sessions(false).unwrap_or_default();
    open.iter().filter(|s| s.pid == Some(pid)).for_each(|s| end(state, &s.id, pid));
}

/// Does nothing when the session ended already, as a subagent does with its parent.
fn end(state: &State, id: &str, pid: u32) {
    if let Ok(ids) = state.store.end(id, EndReason::ProcessExited)
        && !ids.is_empty()
    {
        eprintln!("archagent: pid {pid} exited; ended sessions {ids:?}");
        crate::views::abandon(state, &ids);
        state.changed();
        state.touch();
    }
}
