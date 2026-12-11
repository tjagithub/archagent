//! Who observes a session's state, and how often it changed. `overview` sends the state to them.

use std::collections::BTreeSet;

use archagent_broker::Look;

#[derive(Debug, Default)]
pub(crate) struct Board {
    version: u64,
    watchers: BTreeSet<u64>,
    next: u64,
}

impl Board {
    pub fn changed(&mut self) -> bool {
        self.version += 1;
        !self.watchers.is_empty()
    }

    pub fn join(&mut self) -> u64 {
        self.next += 1;
        self.watchers.insert(self.next);
        self.next
    }

    pub fn leave(&mut self, id: u64) -> bool {
        self.watchers.remove(&id)
    }

    pub fn close(&mut self) -> bool {
        self.watchers.clear();
        true
    }

    pub fn watchers(&self) -> usize {
        self.watchers.len()
    }

    /// The version to look at now, once it is not the one `seen`. None when this watcher left.
    pub fn next(&self, id: u64, seen: Option<u64>) -> Look<Option<u64>> {
        match self.watchers.contains(&id) {
            false => Look::Done(None),
            true if seen == Some(self.version) => Look::Wait,
            true => Look::Done(Some(self.version)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_watcher_looks_at_first_and_after_each_change_until_it_leaves() {
        let mut b = Board::default();
        assert!(!b.changed(), "nobody to wake");
        let id = b.join();
        assert_eq!(b.next(id, None), Look::Done(Some(1)), "the state at the start");
        assert_eq!(b.next(id, Some(1)), Look::Wait);
        assert!(b.changed() && b.changed());
        assert_eq!(b.next(id, Some(1)), Look::Done(Some(3)), "changes in between merge");
        assert!(b.leave(id) && !b.leave(id));
        assert_eq!(b.next(id, Some(1)), Look::Done(None));
    }
}
