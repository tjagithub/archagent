use std::sync::{Condvar, Mutex, MutexGuard, PoisonError};

/// A semaphore whose limit can change while it is in use. Lowering it never revokes a held permit.
pub struct Gate {
    max: usize,
    inner: Mutex<Inner>,
    cv: Condvar,
}

struct Inner {
    held: usize,
    limit: usize,
}

impl Gate {
    pub fn new(max: usize) -> Self {
        let max = max.max(1);
        Self { max, inner: Mutex::new(Inner { held: 0, limit: max }), cv: Condvar::new() }
    }

    fn lock(&self) -> MutexGuard<'_, Inner> {
        self.inner.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Waits for a permit; call `release` when done.
    pub fn acquire(&self) {
        let mut g = self.lock();
        while g.held >= g.limit {
            g = self.cv.wait(g).unwrap_or_else(PoisonError::into_inner);
        }
        g.held += 1;
    }

    pub fn release(&self) {
        let mut g = self.lock();
        g.held = g.held.saturating_sub(1);
        self.cv.notify_one();
    }

    /// Clamped to 1..=max.
    pub fn set_limit(&self, n: usize) {
        self.lock().limit = n.clamp(1, self.max);
        self.cv.notify_all();
    }

    pub fn limit(&self) -> usize {
        self.lock().limit
    }
}
