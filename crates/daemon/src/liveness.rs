//! Ends sessions whose agent process exited, and counts live agents for the idle stop.

use std::collections::BTreeSet;
use std::thread;

use archagent_store::EndReason;

use crate::agent;
use crate::state::State;

pub(crate) fn reap(state: &State) {
    while !state.is_stopping() {
        sweep(state);
        thread::sleep(state.opts.reap);
    }
}

fn sweep(state: &State) {
    let Ok(open) = state.store.sessions(false) else { return };
    let tracked: Vec<_> = open.iter().filter_map(|s| Some((s, s.pid?))).collect();
    let starts = agent::start_times(&tracked.iter().map(|(_, pid)| *pid).collect::<Vec<_>>());
    let (mut live, mut ended) = (0, BTreeSet::new());
    for (s, pid) in tracked {
        if ended.contains(&s.id) {
            continue;
        }
        if starts.get(&pid).is_some_and(|now| s.pid_start.as_ref().is_none_or(|then| then == now)) {
            live += 1;
            continue;
        }
        if let Ok(ids) = state.store.end(&s.id, EndReason::ProcessExited) {
            eprintln!("archagent: pid {pid} exited; ended sessions {ids:?}");
            crate::views::abandon(state, &ids);
            ended.extend(ids);
            state.touch();
        }
    }
    state.agents.set(live);
}
