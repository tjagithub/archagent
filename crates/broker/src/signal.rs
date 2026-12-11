use std::sync::{Condvar, Mutex, MutexGuard, PoisonError};
use std::time::Instant;

/// What a waiter does after it looked at the value.
#[derive(Debug, PartialEq, Eq)]
pub enum Look<R> {
    Done(R),
    /// Look again after a change.
    Wait,
    /// Look again after a change, or at this time.
    Until(Instant),
}

/// A value that some threads change and others observe. An observer sleeps until a change or its own deadline.
#[derive(Default)]
pub struct Signal<T> {
    value: Mutex<T>,
    changed: Condvar,
}

impl<T> Signal<T> {
    pub fn new(value: T) -> Self {
        Self { value: Mutex::new(value), changed: Condvar::new() }
    }

    fn lock(&self) -> MutexGuard<'_, T> {
        self.value.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn get<R>(&self, f: impl FnOnce(&T) -> R) -> R {
        f(&self.lock())
    }

    /// Changes the value. Observers wake when `f` returns true; a deadline that only moves later needs no wake.
    pub fn update(&self, f: impl FnOnce(&mut T) -> bool) {
        let wake = f(&mut self.lock());
        if wake {
            self.changed.notify_all();
        }
    }

    /// Blocks until `look` is done. It gets the time now, and must be done at a time it asked for.
    pub fn wait<R>(&self, mut look: impl FnMut(&mut T, Instant) -> Look<R>) -> R {
        let mut value = self.lock();
        loop {
            value = match look(&mut value, Instant::now()) {
                Look::Done(r) => return r,
                Look::Wait => self.changed.wait(value).unwrap_or_else(PoisonError::into_inner),
                Look::Until(t) => {
                    let left = t.saturating_duration_since(Instant::now());
                    self.changed.wait_timeout(value, left).unwrap_or_else(PoisonError::into_inner).0
                }
            };
        }
    }
}
