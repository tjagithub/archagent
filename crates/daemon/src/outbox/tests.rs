//! Each subscriber's cut of a notice, the notification it is sent as, and the log behind replays.

use std::io::{BufRead, BufReader};
use std::os::unix::net::UnixStream;
use std::path::PathBuf;
use std::time::Duration;

use archagent_broker::{Full, Mailbox};
use archagent_store::{KEEP_EVENTS, Store};
use proptest::option::of;
use proptest::prelude::*;
use serde_json::json;

use super::{Filter, Subscribers, message, write_all};
use crate::protocol::{Event, Notice};
use crate::tests::arb::{event, notice, path};

fn appeared(n: &Notice) -> Option<&Event> {
    if let Notice::FindingsChanged(e) = n { Some(e) } else { None }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(128))]

    #[test]
    fn a_cut_keeps_the_first_findings_and_counts_the_rest_as_more(
        e in event(), budget in of(0usize..6), default in 0usize..6,
    ) {
        let n = Notice::FindingsChanged(e.clone());
        let cut = Filter { root: None, budget }.cut(&n, default).unwrap();
        let c = appeared(&cut).unwrap();
        let want = budget.unwrap_or(default);
        let take = if want == 0 { e.appeared.len() } else { want.min(e.appeared.len()) };
        prop_assert_eq!(&c.appeared[..], &e.appeared[..take]);
        prop_assert_eq!(c.appeared.len() + c.more, e.appeared.len() + e.more, "no finding is lost from the count");
        prop_assert_eq!((c.seq, c.missed, &c.cleared), (e.seq, e.missed, &e.cleared));
    }

    #[test]
    fn cutting_twice_to_one_budget_is_cutting_once(n in notice(), budget in of(0usize..6), default in 0usize..6) {
        let f = Filter { root: None, budget };
        let once = f.cut(&n, default).unwrap();
        let twice = f.cut(&once, default).unwrap();
        prop_assert_eq!(serde_json::to_value(&twice).unwrap(), serde_json::to_value(&once).unwrap());
    }

    #[test]
    fn a_subscriber_of_one_worktree_gets_only_its_notices(n in notice(), root in path(), budget in of(0usize..6)) {
        let mine = Filter { root: Some(n.worktree().to_path_buf()), budget }.cut(&n, 3);
        prop_assert!(mine.is_some());
        let other = Filter { root: Some(root.clone()), budget }.cut(&n, 3);
        prop_assert_eq!(other.is_some(), root == n.worktree());
    }

    #[test]
    fn a_closed_view_is_never_cut(n in notice(), budget in of(0usize..6)) {
        prop_assume!(appeared(&n).is_none());
        let cut = Filter { root: None, budget }.cut(&n, 1).unwrap();
        prop_assert_eq!(serde_json::to_value(&cut).unwrap(), serde_json::to_value(&n).unwrap());
    }

    #[test]
    fn the_notification_reads_back_as_the_notice(n in notice()) {
        let m = message(&n).unwrap();
        prop_assert!(m.id.is_none() && m.jsonrpc == "2.0");
        let back: Notice = serde_json::from_value(json!({ "method": m.method, "params": m.params })).unwrap();
        prop_assert_eq!(serde_json::to_value(&back).unwrap(), serde_json::to_value(&n).unwrap());
    }
}

fn changed(worktree: &str, keys: usize) -> Notice {
    let mut e: Event = serde_json::from_value(json!({
        "worktree": worktree, "branch": "main", "more": 0, "fails": false,
        "summary": { "new": keys, "worsened": 0, "unchanged": 0, "improved": 0, "resolved": 0 }
    }))
    .unwrap();
    let finding = |k: usize| {
        json!({ "status": "new", "finding": { "module": "layers", "key": format!("k{k}"),
        "path": "a.ts", "line": 1, "message": "m", "level": "enforce" } })
    };
    e.appeared = (0..keys).map(|k| serde_json::from_value(finding(k)).unwrap()).collect();
    Notice::FindingsChanged(e)
}

/// The notices a subscriber reads, as the daemon numbered them.
fn read(reader: &mut BufReader<UnixStream>, n: usize) -> Vec<Event> {
    let mut out = Vec::new();
    for _ in 0..n {
        let mut line = String::new();
        reader.read_line(&mut line).unwrap();
        let m: crate::protocol::Message = serde_json::from_str(&line).unwrap();
        assert_eq!(m.method, "findings.changed");
        out.push(serde_json::from_value(m.params).unwrap());
    }
    out
}

fn subscribe(
    subs: &Subscribers,
    store: &Store,
    root: Option<&str>,
    since: Option<u64>,
) -> (u64, BufReader<UnixStream>) {
    let (ours, theirs) = UnixStream::pair().unwrap();
    ours.set_read_timeout(Some(Duration::from_secs(20))).unwrap();
    let filter = Filter { root: root.map(PathBuf::from), budget: Some(1) };
    (subs.add(theirs, filter, since, store), BufReader::new(ours))
}

#[test]
fn a_published_notice_is_logged_numbered_and_sent_to_matching_subscribers_only() {
    let (subs, store) = (Subscribers::default(), Store::in_memory().unwrap());
    let (_, mut a) = subscribe(&subs, &store, Some("/a"), None);
    let (_, mut all) = subscribe(&subs, &store, None, None);
    assert_eq!(subs.count(), 2);
    subs.publish(&store, changed("/b", 2), 0);
    subs.publish(&store, changed("/a", 3), 0);
    let got = read(&mut a, 1);
    assert_eq!((got[0].seq, got[0].appeared.len(), got[0].more), (2, 1, 2), "the second event, cut to a budget of 1");
    let got = read(&mut all, 2);
    assert_eq!(got.iter().map(|e| e.seq).collect::<Vec<_>>(), [1, 2]);
    let logged = store.events_after(0).unwrap();
    assert_eq!(logged.len(), 2);
    let first: Notice = serde_json::from_slice(&logged[0].1).unwrap();
    assert_eq!(appeared(&first).map(|e| e.appeared.len()), Some(2), "the log keeps all with the default budget 0");
}

#[test]
fn a_late_subscriber_replays_the_log_after_its_seq_then_goes_live() {
    let (subs, store) = (Subscribers::default(), Store::in_memory().unwrap());
    (0..3).for_each(|k| subs.publish(&store, changed("/a", k), 0));
    let (id, mut r) = subscribe(&subs, &store, None, Some(1));
    subs.publish(&store, changed("/a", 1), 0);
    let got = read(&mut r, 3);
    assert_eq!(got.iter().map(|e| (e.seq, e.missed)).collect::<Vec<_>>(), [(2, 0), (3, 0), (4, 0)]);
    subs.remove(id);
    assert_eq!(subs.count(), 0);
    let mut rest = String::new();
    assert_eq!(r.read_line(&mut rest).unwrap(), 0, "the writer ends with the subscription");
}

#[test]
fn events_trimmed_from_the_log_count_as_missed_on_the_first_replayed() {
    let (subs, store) = (Subscribers::default(), Store::in_memory().unwrap());
    let other = serde_json::to_vec(&changed("/a", 0)).unwrap();
    for _ in 0..KEEP_EVENTS + 4 {
        store.append_event(&other).unwrap();
    }
    subs.publish(&store, changed("/b", 1), 0);
    subs.publish(&store, changed("/b", 1), 0);
    let (_, mut r) = subscribe(&subs, &store, Some("/b"), Some(0));
    let got = read(&mut r, 2);
    let first = KEEP_EVENTS + 5;
    assert_eq!(got.iter().map(|e| (e.seq, e.missed)).collect::<Vec<_>>(), [(first, 6), (first + 1, 0)]);
}

#[test]
fn a_logged_event_that_does_not_parse_is_left_out_of_a_replay() {
    let (subs, store) = (Subscribers::default(), Store::in_memory().unwrap());
    store.append_event(b"from another version").unwrap();
    subs.publish(&store, changed("/a", 1), 0);
    let (id, mut r) = subscribe(&subs, &store, None, Some(0));
    assert_eq!(read(&mut r, 1)[0].seq, 2);
    subs.remove(id + 1);
    assert_eq!(subs.count(), 1, "removing an unknown subscriber leaves the others");
}

#[test]
fn the_writer_of_a_reader_that_left_closes_the_outbox() {
    let (ours, theirs) = UnixStream::pair().unwrap();
    drop(ours);
    let outbox = Mailbox::new(4, Full::DropOldest);
    (0..2).for_each(|k| drop(outbox.send(changed("/a", k))));
    write_all(theirs, &outbox);
    assert!(outbox.is_closed() && outbox.len() == 1, "it stops at the first event it cannot write");
}
