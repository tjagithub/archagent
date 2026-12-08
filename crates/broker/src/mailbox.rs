use std::collections::VecDeque;
use std::sync::{Condvar, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

/// What `send` does when the mailbox is full.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Full {
    /// Hand the message back at once.
    Reject,
    /// Drop the oldest message and count it; see `Mailbox::take_dropped`.
    DropOldest,
    /// Block the sender until there is room, for at most this long, then hand the message back.
    Wait(Duration),
}

#[derive(Debug, PartialEq, Eq)]
pub enum SendError<M> {
    Full(M),
    Closed(M),
}

#[derive(Debug, PartialEq, Eq)]
pub enum Recv {
    Timeout,
    Closed,
}

struct Inner<M> {
    queue: VecDeque<M>,
    dropped: u64,
    closed: bool,
}

/// A bounded multi-producer, multi-consumer queue.
pub struct Mailbox<M> {
    inner: Mutex<Inner<M>>,
    filled: Condvar,
    freed: Condvar,
    capacity: usize,
    full: Full,
}

impl<M> Mailbox<M> {
    pub fn new(capacity: usize, full: Full) -> Self {
        let inner = Inner { queue: VecDeque::new(), dropped: 0, closed: false };
        Self {
            inner: Mutex::new(inner),
            filled: Condvar::new(),
            freed: Condvar::new(),
            capacity: capacity.max(1),
            full,
        }
    }

    fn lock(&self) -> MutexGuard<'_, Inner<M>> {
        self.inner.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn send(&self, m: M) -> Result<(), SendError<M>> {
        let mut inner = self.lock();
        if inner.closed {
            return Err(SendError::Closed(m));
        }
        if inner.queue.len() >= self.capacity {
            match self.full {
                Full::Reject => return Err(SendError::Full(m)),
                Full::DropOldest => {
                    inner.queue.pop_front();
                    inner.dropped += 1;
                }
                Full::Wait(limit) => {
                    let deadline = Instant::now() + limit;
                    while inner.queue.len() >= self.capacity && !inner.closed {
                        let left = deadline.saturating_duration_since(Instant::now());
                        if left.is_zero() {
                            return Err(SendError::Full(m));
                        }
                        inner = self.freed.wait_timeout(inner, left).unwrap_or_else(PoisonError::into_inner).0;
                    }
                    if inner.closed {
                        return Err(SendError::Closed(m));
                    }
                }
            }
        }
        inner.queue.push_back(m);
        self.filled.notify_one();
        Ok(())
    }

    /// Queues past the capacity. Only for senders that bound themselves, such as one message per key.
    pub fn force(&self, m: M) -> Result<(), SendError<M>> {
        let mut inner = self.lock();
        if inner.closed {
            return Err(SendError::Closed(m));
        }
        inner.queue.push_back(m);
        self.filled.notify_one();
        Ok(())
    }

    /// The next message. Blocks; `None` once the mailbox is closed and empty.
    pub fn recv(&self) -> Option<M> {
        let mut inner = self.lock();
        loop {
            if let Some(m) = inner.queue.pop_front() {
                self.freed.notify_one();
                return Some(m);
            }
            if inner.closed {
                return None;
            }
            inner = self.filled.wait(inner).unwrap_or_else(PoisonError::into_inner);
        }
    }

    pub fn recv_timeout(&self, limit: Duration) -> Result<M, Recv> {
        let deadline = Instant::now() + limit;
        let mut inner = self.lock();
        loop {
            if let Some(m) = inner.queue.pop_front() {
                self.freed.notify_one();
                return Ok(m);
            }
            if inner.closed {
                return Err(Recv::Closed);
            }
            let left = deadline.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return Err(Recv::Timeout);
            }
            inner = self.filled.wait_timeout(inner, left).unwrap_or_else(PoisonError::into_inner).0;
        }
    }

    /// Messages dropped by `Full::DropOldest` since the last call.
    pub fn take_dropped(&self) -> u64 {
        std::mem::take(&mut self.lock().dropped)
    }

    pub fn len(&self) -> usize {
        self.lock().queue.len()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    pub fn capacity(&self) -> usize {
        self.capacity
    }

    /// Refuses new messages and wakes everyone. Receivers still get what is queued.
    pub fn close(&self) {
        self.lock().closed = true;
        self.filled.notify_all();
        self.freed.notify_all();
    }

    pub fn is_closed(&self) -> bool {
        self.lock().closed
    }
}
