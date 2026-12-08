use std::collections::HashMap;
use std::hash::Hash;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use crate::pool::{Pool, PoolError};

enum Slot {
    Queued,
    Running { again: bool },
}

struct Inner<K> {
    pool: Arc<Pool>,
    run: Box<dyn Fn(&K) + Send + Sync>,
    slots: Mutex<HashMap<K, Slot>>,
}

/// One actor per key on a shared pool: a key never runs twice at once, and requests that arrive
/// while it is queued or running merge into one more run. So each key holds at most one queued job.
pub struct Serial<K> {
    inner: Arc<Inner<K>>,
}

impl<K> Clone for Serial<K> {
    fn clone(&self) -> Self {
        Self { inner: self.inner.clone() }
    }
}

impl<K: Clone + Eq + Hash + Send + Sync + 'static> Serial<K> {
    pub fn new(pool: Arc<Pool>, run: impl Fn(&K) + Send + Sync + 'static) -> Self {
        Self { inner: Arc::new(Inner { pool, run: Box::new(run), slots: Mutex::new(HashMap::new()) }) }
    }

    /// Asks for one run of `key` that starts after this call.
    pub fn request(&self, key: K) -> Result<(), PoolError> {
        let mut slots = lock(&self.inner.slots);
        match slots.get_mut(&key) {
            Some(Slot::Queued) => Ok(()),
            Some(Slot::Running { again }) => {
                *again = true;
                Ok(())
            }
            None => {
                slots.insert(key.clone(), Slot::Queued);
                drop(slots);
                schedule(&self.inner, key)
            }
        }
    }

    /// Keys queued or running.
    pub fn active(&self) -> usize {
        lock(&self.inner.slots).len()
    }
}

fn schedule<K: Clone + Eq + Hash + Send + Sync + 'static>(inner: &Arc<Inner<K>>, key: K) -> Result<(), PoolError> {
    let me = inner.clone();
    let k = key.clone();
    let queued = inner.pool.force(Box::new(move || {
        lock(&me.slots).insert(k.clone(), Slot::Running { again: false });
        let ran = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| (me.run)(&k)));
        let mut slots = lock(&me.slots);
        let again = matches!(slots.get(&k), Some(Slot::Running { again: true }));
        if again && ran.is_ok() {
            slots.insert(k.clone(), Slot::Queued);
            drop(slots);
            let _ = schedule(&me, k);
        } else {
            slots.remove(&k);
        }
    }));
    if queued.is_err() {
        lock(&inner.slots).remove(&key);
    }
    queued
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}
