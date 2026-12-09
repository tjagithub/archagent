use std::fmt;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc;
use std::thread;
use std::time::Duration;

use crate::gate::Gate;
use crate::mailbox::{Full, Mailbox, Recv, SendError};

/// How long an idle worker holds its permit before it checks the limit again.
pub(crate) const RECHECK: Duration = Duration::from_millis(250);

pub(crate) type Job = Box<dyn FnOnce() + Send>;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PoolError {
    /// The queue stayed full for the whole wait.
    Busy,
    Closed,
    /// The job panicked. The worker survives.
    Panicked,
}

impl fmt::Display for PoolError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            PoolError::Busy => "the daemon is busy; try again",
            PoolError::Closed => "the daemon is stopping",
            PoolError::Panicked => "the check panicked; see the daemon log",
        })
    }
}

impl std::error::Error for PoolError {}

/// A fixed number of workers behind one bounded queue. At most `limit` of them run jobs at once.
pub struct Pool {
    queue: Arc<Mailbox<Job>>,
    workers: usize,
    busy: Arc<AtomicUsize>,
    done: Arc<AtomicUsize>,
    gate: Arc<Gate>,
}

impl Pool {
    /// `workers` threads; at most `capacity` queued jobs; a sender waits up to `wait` for room.
    pub fn new(workers: usize, capacity: usize, wait: Duration) -> Self {
        let full = if wait.is_zero() { Full::Reject } else { Full::Wait(wait) };
        let queue: Arc<Mailbox<Job>> = Arc::new(Mailbox::new(capacity, full));
        let (busy, done) = (Arc::new(AtomicUsize::new(0)), Arc::new(AtomicUsize::new(0)));
        let workers = workers.max(1);
        let gate = Arc::new(Gate::new(workers));
        for n in 0..workers {
            let (q, b, d, g) = (queue.clone(), busy.clone(), done.clone(), gate.clone());
            let spawned = thread::Builder::new().name(format!("archagent-worker-{n}")).spawn(move || {
                loop {
                    g.acquire();
                    let closed = match q.recv_timeout(RECHECK) {
                        Ok(job) => {
                            b.fetch_add(1, Ordering::SeqCst);
                            if catch_unwind(AssertUnwindSafe(job)).is_err() {
                                eprintln!("archagent: a job panicked");
                            }
                            b.fetch_sub(1, Ordering::SeqCst);
                            d.fetch_add(1, Ordering::SeqCst);
                            false
                        }
                        Err(e) => matches!(e, Recv::Closed),
                    };
                    g.release();
                    if closed {
                        break;
                    }
                }
            });
            if let Err(e) = spawned {
                eprintln!("archagent: cannot start worker {n}: {e}");
            }
        }
        Self { queue, workers, busy, done, gate }
    }

    pub fn submit(&self, job: impl FnOnce() + Send + 'static) -> Result<(), PoolError> {
        self.queue.send(Box::new(job)).map_err(send_error)
    }

    /// Queues past the capacity; see `Mailbox::force`.
    pub(crate) fn force(&self, job: Job) -> Result<(), PoolError> {
        self.queue.force(job).map_err(send_error)
    }

    /// Runs `f` on a worker and waits for its result.
    pub fn run<T: Send + 'static>(&self, f: impl FnOnce() -> T + Send + 'static) -> Result<T, PoolError> {
        let (tx, rx) = mpsc::sync_channel(1);
        self.submit(move || {
            let _ = tx.send(f());
        })?;
        rx.recv().map_err(|_| PoolError::Panicked)
    }

    pub fn workers(&self) -> usize {
        self.workers
    }

    /// Workers that may run jobs at once, from 1 to `workers`.
    pub fn limit(&self) -> usize {
        self.gate.limit()
    }

    pub fn set_limit(&self, n: usize) {
        self.gate.set_limit(n);
    }

    /// Jobs waiting for a worker.
    pub fn queued(&self) -> usize {
        self.queue.len()
    }

    /// Jobs running now.
    pub fn running(&self) -> usize {
        self.busy.load(Ordering::SeqCst)
    }

    /// Jobs finished since the pool started, panicked ones included.
    pub fn completed(&self) -> usize {
        self.done.load(Ordering::SeqCst)
    }

    pub fn capacity(&self) -> usize {
        self.queue.capacity()
    }

    /// Refuses new jobs. Workers finish the queued ones, then stop.
    pub fn close(&self) {
        self.queue.close();
    }
}

fn send_error<M>(e: SendError<M>) -> PoolError {
    match e {
        SendError::Full(_) => PoolError::Busy,
        SendError::Closed(_) => PoolError::Closed,
    }
}
