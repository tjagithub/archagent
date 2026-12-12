//! The event log: each pushed event under its sequence number, so a watcher can replay what it missed.

use redb::{ReadableDatabase, ReadableTable};

use crate::{EVENTS, Store, StoreError};

/// Events kept; appending past this trims the oldest.
pub const KEEP_EVENTS: u64 = 1024;

impl Store {
    /// Appends an event after the last one and returns its sequence number, from 1.
    pub fn append_event(&self, json: &[u8]) -> Result<u64, StoreError> {
        self.with(|db| {
            let tx = db.begin_write()?;
            let seq = {
                let mut t = tx.open_table(EVENTS)?;
                let seq = t.last()?.map_or(0, |(k, _)| k.value()) + 1;
                t.insert(seq, json)?;
                if seq > KEEP_EVENTS {
                    t.retain_in(..=seq - KEEP_EVENTS, |_, _| false)?;
                }
                seq
            };
            tx.commit()?;
            Ok(seq)
        })
    }

    /// The events kept after `after`, oldest first.
    pub fn events_after(&self, after: u64) -> Result<Vec<(u64, Vec<u8>)>, StoreError> {
        self.with(|db| {
            let t = db.begin_read()?.open_table(EVENTS)?;
            let mut out = Vec::new();
            for row in t.range(after.saturating_add(1)..)? {
                let (k, v) = row?;
                out.push((k.value(), v.value().to_vec()));
            }
            Ok(out)
        })
    }
}

#[cfg(test)]
mod tests;
