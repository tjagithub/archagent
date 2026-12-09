//! The daemon's answer to `daemon.status`.

use std::sync::atomic::Ordering;

use super::State;
use crate::lock;
use crate::protocol::Status;

impl State {
    pub fn status(&self) -> Status {
        let headroom = *lock(&self.headroom);
        Status {
            pid: std::process::id(),
            build: crate::build_id(),
            common_dir: self.common.clone(),
            socket: self.socket.clone(),
            uptime_secs: self.started.elapsed().as_secs(),
            idle_secs: self.idle().as_secs(),
            subscribers: self.subscribers.count(),
            connections: self.connections.load(Ordering::SeqCst),
            workers: self.pool.workers(),
            limit: self.pool.limit(),
            load: headroom.load,
            mem_free_pct: headroom.mem_free_pct,
            running: self.pool.running(),
            queued: self.pool.queued(),
            queue_capacity: self.pool.capacity(),
            permits: crate::machine::permits().slots(),
            permits_held: crate::machine::permits().held(),
            worktrees: self.worktree_states(),
        }
    }
}
