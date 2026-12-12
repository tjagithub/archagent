//! Serial properties: one run of a key at a time, requests merge, and every key that asked runs.

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, mpsc};
use std::thread;
use std::time::{Duration, Instant};

use archagent_broker::{Pool, PoolError, Serial};
use proptest::prelude::*;

/// Waits until no key is queued or running.
fn settle<K: Clone + Eq + std::hash::Hash + Send + Sync + 'static>(s: &Serial<K>) {
    let start = Instant::now();
    while s.active() > 0 {
        assert!(start.elapsed() < Duration::from_secs(10), "the runs did not end");
        thread::sleep(Duration::from_millis(2));
    }
}

#[derive(Default)]
struct Log {
    runs: HashMap<u8, usize>,
    inside: HashMap<u8, bool>,
    overlap: bool,
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(16))]

    #[test]
    fn a_key_never_overlaps_itself_and_runs_at_most_once_per_request(
        workers in 1usize..4, requests in prop::collection::vec(0u8..4, 1..40),
    ) {
        let pool = Arc::new(Pool::new(workers, 4, Duration::ZERO));
        let log = Arc::new(Mutex::new(Log::default()));
        let l = log.clone();
        let serial = Serial::new(pool.clone(), move |k: &u8| {
            {
                let mut log = l.lock().unwrap();
                if log.inside.insert(*k, true) == Some(true) {
                    log.overlap = true;
                }
                *log.runs.entry(*k).or_default() += 1;
            }
            thread::sleep(Duration::from_millis(1));
            l.lock().unwrap().inside.insert(*k, false);
        });
        for k in &requests {
            prop_assert_eq!(serial.request(*k), Ok(()));
        }
        settle(&serial);
        let log = log.lock().unwrap();
        prop_assert!(!log.overlap);
        for k in 0u8..4 {
            let asked = requests.iter().filter(|r| **r == k).count();
            let ran = log.runs.get(&k).copied().unwrap_or(0);
            prop_assert!(asked == 0 && ran == 0 || (1..=asked).contains(&ran), "key {k}: {asked} asked, {ran} ran");
        }
        pool.close();
    }
}

#[test]
fn a_request_while_running_starts_one_more_run() {
    let pool = Arc::new(Pool::new(1, 4, Duration::ZERO));
    let (started, seen) = mpsc::channel();
    let (go, gate) = mpsc::channel::<()>();
    let gate = Mutex::new(gate);
    let serial = Serial::new(pool.clone(), move |_: &&str| {
        started.send(()).unwrap();
        gate.lock().unwrap().recv().unwrap();
    });
    serial.request("k").unwrap();
    seen.recv().unwrap();
    serial.request("k").unwrap();
    serial.request("k").unwrap();
    go.send(()).unwrap();
    seen.recv_timeout(Duration::from_secs(10)).expect("a second run");
    go.send(()).unwrap();
    settle(&serial);
    assert!(seen.try_recv().is_err(), "the requests merged into one run");
    pool.close();
}

#[test]
fn different_keys_run_at_once() {
    let pool = Arc::new(Pool::new(2, 4, Duration::ZERO));
    let (tx, rx) = mpsc::channel();
    let tx = Mutex::new(tx);
    let b_ran = Arc::new(AtomicBool::new(false));
    let b = b_ran.clone();
    let serial = Serial::new(pool.clone(), move |k: &char| {
        if *k == 'b' {
            b.store(true, Ordering::SeqCst);
            return;
        }
        let start = Instant::now();
        while !b.load(Ordering::SeqCst) && start.elapsed() < Duration::from_secs(5) {
            thread::yield_now();
        }
        tx.lock().unwrap().send(b.load(Ordering::SeqCst)).unwrap();
    });
    serial.request('a').unwrap();
    serial.request('b').unwrap();
    assert!(rx.recv().unwrap(), "b ran while a was running");
    settle(&serial);
    pool.close();
}

#[test]
fn a_panicking_run_frees_its_key() {
    let pool = Arc::new(Pool::new(1, 4, Duration::ZERO));
    let (tx, rx) = mpsc::channel();
    let tx = Mutex::new(tx);
    let serial = Serial::new(pool.clone(), move |n: &u8| {
        tx.lock().unwrap().send(*n).unwrap();
        assert!(*n != 1, "boom");
    });
    serial.request(1).unwrap();
    assert_eq!(rx.recv().unwrap(), 1);
    settle(&serial);
    serial.request(1).unwrap();
    assert_eq!(rx.recv_timeout(Duration::from_secs(10)), Ok(1), "the key runs again");
    settle(&serial);
    pool.close();
}

#[test]
fn a_request_on_a_closed_pool_fails_and_leaves_no_key() {
    let pool = Arc::new(Pool::new(1, 1, Duration::ZERO));
    pool.close();
    let serial = Serial::new(pool, |_: &u8| {});
    assert_eq!(serial.request(3), Err(PoolError::Closed));
    assert_eq!(serial.active(), 0);
    assert_eq!(serial.request(3), Err(PoolError::Closed), "not merged into a run that never comes");
}
