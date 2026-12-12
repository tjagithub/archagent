//! Mailbox properties: a model queue agrees with it, nothing is lost or reordered, the bound holds.

use std::collections::{BTreeSet, VecDeque};
use std::sync::Arc;
use std::thread;
use std::time::Duration;

use archagent_broker::{Full, Mailbox, SendError};
use proptest::prelude::*;

#[derive(Debug, Clone)]
enum Op {
    Send(u16),
    Force(u16),
    Recv,
    TakeDropped,
}

fn op() -> impl Strategy<Value = Op> {
    prop_oneof![
        3 => any::<u16>().prop_map(Op::Send),
        1 => any::<u16>().prop_map(Op::Force),
        2 => Just(Op::Recv),
        1 => Just(Op::TakeDropped),
    ]
}

fn policy() -> impl Strategy<Value = Full> {
    prop_oneof![Just(Full::Reject), Just(Full::DropOldest), Just(Full::Wait(Duration::ZERO))]
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(256))]

    #[test]
    fn a_mailbox_agrees_with_a_bounded_fifo_model(cap in 0usize..5, full in policy(), ops in prop::collection::vec(op(), 0..60)) {
        let m = Mailbox::new(cap, full);
        let cap = cap.max(1);
        prop_assert_eq!(m.capacity(), cap);
        let (mut model, mut dropped, mut forced) = (VecDeque::new(), 0u64, false);
        for op in ops {
            match op {
                Op::Send(v) => {
                    let got = m.send(v);
                    if model.len() < cap {
                        prop_assert_eq!(got, Ok(()));
                        model.push_back(v);
                    } else if full == Full::DropOldest {
                        prop_assert_eq!(got, Ok(()));
                        model.pop_front();
                        dropped += 1;
                        model.push_back(v);
                    } else {
                        prop_assert_eq!(got, Err(SendError::Full(v)));
                    }
                }
                Op::Force(v) => {
                    prop_assert_eq!(m.force(v), Ok(()));
                    model.push_back(v);
                    forced = true;
                }
                // Never blocks: only taken when the model holds a message.
                Op::Recv if !model.is_empty() => prop_assert_eq!(m.recv(), model.pop_front()),
                Op::Recv => {}
                Op::TakeDropped => prop_assert_eq!(m.take_dropped(), std::mem::take(&mut dropped)),
            }
            prop_assert_eq!(m.len(), model.len());
            prop_assert_eq!(m.is_empty(), model.is_empty());
            prop_assert!(forced || m.len() <= cap, "only force passes the capacity");
        }
        m.close();
        prop_assert!(m.is_closed());
        prop_assert_eq!(m.send(1), Err(SendError::Closed(1)));
        prop_assert_eq!(m.force(2), Err(SendError::Closed(2)));
        let drained: Vec<u16> = std::iter::from_fn(|| m.recv()).collect();
        prop_assert_eq!(drained, Vec::from(model));
        prop_assert_eq!(m.recv(), None);
    }
}

/// Each producer sends `count` numbered messages; returns what each consumer received, in order.
fn exchange(cap: usize, producers: u32, consumers: usize, count: u32) -> (Vec<Vec<(u32, u32)>>, usize) {
    let m = Arc::new(Mailbox::new(cap, Full::Wait(Duration::from_secs(30))));
    let readers: Vec<_> = (0..consumers)
        .map(|_| {
            let m = m.clone();
            thread::spawn(move || {
                let (mut got, mut most) = (Vec::new(), 0);
                while let Some(v) = m.recv() {
                    most = most.max(m.len());
                    got.push(v);
                }
                (got, most)
            })
        })
        .collect();
    let writers: Vec<_> = (0..producers)
        .map(|p| {
            let m = m.clone();
            thread::spawn(move || (0..count).for_each(|n| m.send((p, n)).unwrap()))
        })
        .collect();
    writers.into_iter().for_each(|w| w.join().unwrap());
    m.close();
    let results: Vec<_> = readers.into_iter().map(|r| r.join().unwrap()).collect();
    let most = results.iter().map(|r| r.1).max().unwrap_or(0);
    (results.into_iter().map(|r| r.0).collect(), most)
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(24))]

    #[test]
    fn concurrent_senders_lose_nothing_and_keep_their_order(
        cap in 1usize..4, producers in 1u32..4, consumers in 1usize..4, count in 0u32..40,
    ) {
        let (got, most) = exchange(cap, producers, consumers, count);
        prop_assert!(most <= cap, "{most} queued with capacity {cap}");
        let all: Vec<(u32, u32)> = got.iter().flatten().copied().collect();
        let unique: BTreeSet<(u32, u32)> = all.iter().copied().collect();
        prop_assert_eq!(all.len(), (producers * count) as usize, "no message lost or doubled");
        prop_assert_eq!(unique.len(), all.len());
        for seen in &got {
            for p in 0..producers {
                let mine: Vec<u32> = seen.iter().filter(|m| m.0 == p).map(|m| m.1).collect();
                prop_assert!(mine.is_sorted(), "producer {p} out of order: {mine:?}");
            }
        }
    }
}

#[test]
fn a_waiting_sender_gets_its_message_back_when_the_mailbox_closes() {
    let m = Arc::new(Mailbox::new(1, Full::Wait(Duration::from_secs(30))));
    m.send(1).unwrap();
    let s = m.clone();
    let sender = thread::spawn(move || s.send(2));
    m.close();
    assert_eq!(sender.join().unwrap(), Err(SendError::Closed(2)));
    assert_eq!((m.recv(), m.recv()), (Some(1), None));
}

#[test]
fn a_refused_receiver_takes_the_message_after_a_wake() {
    let m = Arc::new(Mailbox::new(2, Full::Reject));
    let open = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let (r, o) = (m.clone(), open.clone());
    let reader = thread::spawn(move || r.recv_when(|| o.load(std::sync::atomic::Ordering::SeqCst)));
    m.send(7).unwrap();
    thread::sleep(Duration::from_millis(30));
    assert_eq!(m.len(), 1, "admit said no, so the message waits");
    open.store(true, std::sync::atomic::Ordering::SeqCst);
    m.wake();
    assert_eq!(reader.join().unwrap(), Some(7));
    assert!(m.is_empty());
}

#[test]
fn every_blocked_receiver_ends_when_an_empty_mailbox_closes() {
    let m = Arc::new(Mailbox::<u8>::new(1, Full::Reject));
    let readers: Vec<_> = (0..3)
        .map(|_| {
            let m = m.clone();
            thread::spawn(move || m.recv())
        })
        .collect();
    m.close();
    for r in readers {
        assert_eq!(r.join().unwrap(), None);
    }
}
