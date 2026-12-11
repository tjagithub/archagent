//! What keeps the daemon busy or alive: jobs, requests, agents and subscribers (see `life`).

use std::sync::Arc;
use std::time::Duration;

use archagent_broker::{Headroom, Look, allowed};

use super::State;
use crate::board::Board;
use crate::life::Due;
use crate::{headroom, memory};

/// A running job. When it ends, the limit follows the machine again and freed memory is returned soon.
pub(crate) struct Job<'a>(&'a State);

impl Drop for Job<'_> {
    fn drop(&mut self) {
        self.0.sample_headroom();
        self.0.life.update(|life| life.worked());
    }
}

impl State {
    pub fn job(&self) -> Job<'_> {
        Job(self)
    }

    /// Samples the machine and sets the pool limit. A sample costs two system calls, so each job takes one when
    /// it is queued and one when it ends, and an idle daemon takes none.
    pub fn sample_headroom(&self) -> Headroom {
        let h = headroom::sample();
        self.pool.set_limit(allowed(self.pool.workers(), self.pool.running(), &h));
        h
    }

    /// A later deadline needs no wake.
    pub fn touch(&self) {
        self.life.update(|life| {
            life.touch();
            false
        });
    }

    pub fn idle(&self) -> Duration {
        self.life.get(|life| life.idle())
    }

    /// Counts the live agents again. `count` runs under the lock, so an older count never replaces a newer one.
    pub fn set_live(&self, count: impl FnOnce() -> usize) {
        self.life.update(|life| {
            life.set_live(count());
            true
        });
    }

    /// What a session's watchers see may differ now.
    pub fn changed(&self) {
        self.board.update(|b| b.changed());
    }

    /// Rebuilds the binary when its source moved on; watchers see the build as it goes.
    pub(crate) fn self_update(self: &Arc<Self>) {
        if let Some(update) = &self.update {
            let state = self.clone();
            crate::update::check(update, move || state.changed());
        }
    }

    pub fn join(&self) -> u64 {
        let mut id = 0;
        self.board.update(|b| {
            id = b.join();
            false
        });
        id
    }

    pub fn leave(&self, id: u64) {
        self.board.update(|b| b.leave(id));
        self.unsubscribed();
    }

    pub fn observers(&self) -> usize {
        self.subscribers.count() + self.board.get(Board::watchers)
    }

    /// The last subscriber may have left.
    pub fn unsubscribed(&self) {
        self.life.update(|_| true);
    }

    /// Sleeps until the next deadline or change. Returns once the daemon stops, and stops it when no one needs it.
    pub fn live(&self) {
        loop {
            let due = self.life.wait(|life, now| {
                if self.is_stopping() {
                    return Look::Done(Due::Closed);
                }
                life.next(now, self.observers(), &self.opts)
            });
            match due {
                // A job that still runs or waits sets this deadline again when it ends.
                Due::Tidy if self.pool.running() == 0 && self.pool.queued() == 0 => memory::relieve(),
                Due::Tidy => {}
                Due::Stop(wait) => {
                    eprintln!("archagent daemon idle for {wait:?}");
                    self.stop();
                }
                Due::Closed => return,
            }
        }
    }
}
