//! When the daemon stops and when it returns freed memory, as deadlines. `state/activity.rs` observes them.

use std::time::{Duration, Instant};

use archagent_broker::Look;

use crate::options::Options;

/// Freed memory goes back this long after the first check of a burst ended.
const TIDY: Duration = Duration::from_secs(2);

#[derive(Debug)]
pub(crate) struct Life {
    /// The last request, or the last exit of an agent.
    last: Instant,
    /// Open sessions whose process runs.
    live: usize,
    /// Some agent was live once; when none is left, the daemon stops after `linger`.
    seen: bool,
    /// When to return freed memory, after a job ran.
    tidy: Option<Instant>,
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Due {
    Tidy,
    Stop(Duration),
    Closed,
}

impl Life {
    pub fn new() -> Self {
        Self { last: Instant::now(), live: 0, seen: false, tidy: None }
    }

    pub fn touch(&mut self) {
        self.last = Instant::now();
    }

    pub fn idle(&self) -> Duration {
        self.last.elapsed()
    }

    pub fn set_live(&mut self, live: usize) {
        self.live = live;
        self.seen |= live > 0;
    }

    /// A job ended. True when this sets a deadline where none was.
    pub fn worked(&mut self) -> bool {
        let first = self.tidy.is_none();
        self.tidy.get_or_insert_with(|| Instant::now() + TIDY);
        first
    }

    pub fn next(&mut self, now: Instant, subscribers: usize, opts: &Options) -> Look<Due> {
        if self.tidy.is_some_and(|t| t <= now) {
            self.tidy = None;
            return Look::Done(Due::Tidy);
        }
        // A live agent keeps the daemon; after the last one exits it lingers briefly.
        let wait = if self.seen { opts.linger.min(opts.idle) } else { opts.idle };
        let stop = (subscribers == 0 && self.live == 0).then(|| self.last + wait);
        if stop.is_some_and(|t| t <= now) {
            return Look::Done(Due::Stop(wait));
        }
        self.tidy.into_iter().chain(stop).min().map_or(Look::Wait, Look::Until)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const fn s(n: u64) -> Duration {
        Duration::from_secs(n)
    }

    #[test]
    fn the_next_deadline_follows_agents_subscribers_and_jobs() {
        let opts = Options { idle: s(1800), linger: s(60), ..Options::default() };
        let mut life = Life::new();
        let t = life.last;
        assert_eq!(life.next(t, 0, &opts), Look::Until(t + s(1800)), "no agent yet: the idle time");
        assert_eq!(life.next(t, 1, &opts), Look::Wait, "a subscriber keeps it");
        life.set_live(1);
        assert_eq!(life.next(t + s(9000), 0, &opts), Look::Wait, "an agent keeps it, without any deadline");
        life.tidy = Some(t + s(2));
        assert_eq!(life.next(t, 0, &opts), Look::Until(t + s(2)));
        assert_eq!(life.next(t + s(2), 0, &opts), Look::Done(Due::Tidy));
        life.set_live(0);
        assert_eq!(life.next(t + s(2), 0, &opts), Look::Until(t + s(60)), "the last agent left: the linger time");
        assert_eq!(life.next(t + s(60), 0, &opts), Look::Done(Due::Stop(s(60))));
    }

    #[test]
    fn life_machine_table_walks_every_state_and_operation() {
        let opts = Options { idle: s(1800), linger: s(60), ..Options::default() };
        let t = Instant::now();
        let life = |seen, live, tidy: Option<u64>| Life { last: t, live, seen, tidy: tidy.map(|d| t + s(d)) };
        // (seen, live, subscribers, tidy in, now, expected)
        type Row = (bool, usize, usize, Option<u64>, u64, Look<Due>);
        let table: [Row; 14] = [
            (false, 0, 0, None, 0, Look::Until(t + s(1800))),
            (false, 0, 0, None, 1800, Look::Done(Due::Stop(s(1800)))),
            (true, 0, 0, None, 59, Look::Until(t + s(60))),
            (true, 0, 0, None, 60, Look::Done(Due::Stop(s(60)))),
            (true, 1, 0, None, 9000, Look::Wait),
            (false, 0, 1, None, 9000, Look::Wait),
            (true, 1, 1, None, 9000, Look::Wait),
            (true, 1, 0, Some(2), 0, Look::Until(t + s(2))),
            (true, 1, 0, Some(2), 2, Look::Done(Due::Tidy)),
            (false, 0, 0, Some(2), 0, Look::Until(t + s(2))),
            (false, 0, 0, Some(5000), 0, Look::Until(t + s(1800))),
            (false, 0, 0, Some(1), 1800, Look::Done(Due::Tidy)),
            (false, 0, 1, Some(5000), 0, Look::Until(t + s(5000))),
            (true, 0, 1, None, 9000, Look::Wait),
        ];
        for (seen, live, subs, tidy, now, want) in table {
            let mut l = life(seen, live, tidy);
            let got = l.next(t + s(now), subs, &opts);
            let tidied = got == Look::Done(Due::Tidy);
            assert_eq!(got, want, "seen {seen} live {live} subs {subs} tidy {tidy:?} at {now}");
            assert_eq!(l.tidy.is_none(), tidy.is_none() || tidied, "a due tidy is taken once");
        }
        let long = Options { idle: s(30), linger: s(60), ..Options::default() };
        assert_eq!(life(true, 0, None).next(t, 0, &long), Look::Until(t + s(30)), "linger never exceeds idle");
        for (seen, live, after) in [(false, 0, false), (false, 2, true), (true, 0, true), (true, 3, true)] {
            let mut l = life(seen, 0, None);
            l.set_live(live);
            assert_eq!((l.live, l.seen), (live, after), "set_live({live}) from seen {seen}");
        }
        let mut l = life(false, 0, None);
        assert!(l.worked(), "the first job sets the deadline");
        let first = l.tidy;
        assert!(!l.worked() && l.tidy == first, "later jobs keep it");
        l.touch();
        assert!(l.last >= t && l.idle() < s(60));
    }
}
