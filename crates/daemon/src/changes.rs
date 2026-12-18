//! File changes that wait for quiescence, as deadlines. `watch` observes them.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use archagent_broker::Look;

/// Pending file changes, merged at the source.
#[derive(Default)]
pub(crate) struct Changes {
    /// When each worktree last changed.
    roots: BTreeMap<PathBuf, Instant>,
    rediscover: bool,
}

/// Changes to act on now.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Settled {
    pub rediscover: bool,
    pub roots: Vec<PathBuf>,
}

impl Changes {
    /// True when the worktree had no pending change. Another change only moves its deadline later.
    pub fn changed(&mut self, root: PathBuf) -> bool {
        self.roots.insert(root, Instant::now()).is_none()
    }

    pub fn rediscover(&mut self) -> bool {
        !std::mem::replace(&mut self.rediscover, true)
    }

    pub fn next(&mut self, now: Instant, quiescence: Duration) -> Look<Settled> {
        let quiet = |t: &Instant| *t + quiescence;
        let roots: Vec<PathBuf> = self.roots.extract_if(.., |_, t| quiet(t) <= now).map(|(r, _)| r).collect();
        let rediscover = std::mem::take(&mut self.rediscover);
        if rediscover || !roots.is_empty() {
            return Look::Done(Settled { rediscover, roots });
        }
        self.roots.values().map(quiet).min().map_or(Look::Wait, Look::Until)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_worktree_is_due_once_its_changes_settled() {
        let (t, q) = (Instant::now(), Duration::from_millis(300));
        let mut c = Changes::default();
        assert_eq!(c.next(t, q), Look::Wait, "nothing changed: no deadline");
        c.roots.insert("a".into(), t);
        c.roots.insert("b".into(), t + q);
        assert_eq!(c.next(t, q), Look::Until(t + q));
        assert_eq!(c.next(t + q, q), Look::Done(Settled { rediscover: false, roots: vec!["a".into()] }));
        assert_eq!(c.next(t + q, q), Look::Until(t + q * 2));
        c.rediscover = true;
        assert_eq!(c.next(t + q, q), Look::Done(Settled { rediscover: true, roots: vec![] }), "at once");
    }

    #[test]
    fn changes_machine_table_walks_every_state_and_operation() {
        let q = Duration::from_millis(300);
        let mut c = Changes::default();
        assert!(c.rediscover() && !c.rediscover(), "a second request merges");
        let t = Instant::now();
        assert!(c.changed("a".into()) && !c.changed("a".into()), "a second change only moves the deadline");
        let due =
            |r: &[&str], rediscover| Look::Done(Settled { rediscover, roots: r.iter().map(Into::into).collect() });
        assert_eq!(c.next(t, q), due(&[], true), "rediscover is due at once, before the quiet time");
        let early = c.next(t, q);
        assert!(matches!(early, Look::Until(d) if d >= t + q), "pending, not quiet: {early:?}");
        assert_eq!(c.next(t + q * 10, q), due(&["a"], false), "pending and quiet");
        assert_eq!(c.next(t + q * 10, q), Look::Wait, "taken once");
        assert!(c.changed("b".into()) && c.rediscover());
        assert_eq!(c.next(t + q * 10, q), due(&["b"], true), "both at once");
        assert!(c.changed("a".into()), "settled roots may change again");
    }
}
