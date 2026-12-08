use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc;
use std::thread;
use std::time::{Duration, Instant};

use crate::*;

fn until(what: &str, f: impl Fn() -> bool) {
    let start = Instant::now();
    while !f() {
        assert!(start.elapsed() < Duration::from_secs(10), "timed out waiting for {what}");
        thread::sleep(Duration::from_millis(5));
    }
}

#[test]
fn a_full_mailbox_rejects_or_drops_the_oldest() {
    let m = Mailbox::new(2, Full::Reject);
    m.send(1).unwrap();
    m.send(2).unwrap();
    assert_eq!(m.send(3), Err(SendError::Full(3)));

    let m = Mailbox::new(2, Full::DropOldest);
    (1..=5).for_each(|n| m.send(n).unwrap());
    assert_eq!((m.take_dropped(), m.recv(), m.recv(), m.take_dropped()), (3, Some(4), Some(5), 0));
}

#[test]
fn a_waiting_sender_gets_room_or_times_out() {
    let m = Arc::new(Mailbox::new(1, Full::Wait(Duration::from_secs(5))));
    m.send(1).unwrap();
    let r = m.clone();
    let reader = thread::spawn(move || {
        thread::sleep(Duration::from_millis(50));
        r.recv()
    });
    m.send(2).unwrap();
    assert_eq!(reader.join().unwrap(), Some(1));

    let m = Mailbox::new(1, Full::Wait(Duration::from_millis(20)));
    m.send(1).unwrap();
    assert_eq!(m.send(2), Err(SendError::Full(2)));
}

#[test]
fn closing_drains_then_ends_receivers() {
    let m = Arc::new(Mailbox::<u8>::new(4, Full::Reject));
    let r = m.clone();
    let reader = thread::spawn(move || r.recv());
    thread::sleep(Duration::from_millis(20));
    m.close();
    assert_eq!(reader.join().unwrap(), None);
    assert_eq!(m.send(1), Err(SendError::Closed(1)));
    assert_eq!(m.recv_timeout(Duration::from_millis(5)), Err(Recv::Closed));
}

#[test]
fn the_pool_bounds_concurrency_and_reports_busy() {
    let pool = Arc::new(Pool::new(2, 64, Duration::from_secs(5)));
    let (now, max) = (Arc::new(AtomicUsize::new(0)), Arc::new(AtomicUsize::new(0)));
    let handles: Vec<_> = (0..8)
        .map(|_| {
            let (p, now, max) = (pool.clone(), now.clone(), max.clone());
            thread::spawn(move || {
                p.run(move || {
                    max.fetch_max(now.fetch_add(1, Ordering::SeqCst) + 1, Ordering::SeqCst);
                    thread::sleep(Duration::from_millis(20));
                    now.fetch_sub(1, Ordering::SeqCst);
                })
            })
        })
        .collect();
    handles.into_iter().for_each(|h| h.join().unwrap().unwrap());
    assert_eq!(max.load(Ordering::SeqCst), 2);

    let pool = Pool::new(1, 1, Duration::ZERO);
    let (hold, gate) = mpsc::channel::<()>();
    pool.submit(move || {
        let _ = gate.recv();
    })
    .unwrap();
    until("the worker to take the job", || pool.running() == 1);
    pool.submit(|| {}).unwrap();
    assert_eq!(pool.submit(|| {}), Err(PoolError::Busy));
    drop(hold);
}

#[test]
fn a_panicking_job_leaves_the_worker_alive() {
    let pool = Pool::new(1, 4, Duration::from_secs(1));
    assert_eq!(pool.run(|| -> u8 { panic!("boom") }), Err(PoolError::Panicked));
    assert_eq!(pool.run(|| 7), Ok(7));
}

#[test]
fn serial_keys_never_overlap_and_requests_merge() {
    let pool = Arc::new(Pool::new(4, 4, Duration::ZERO));
    let (runs, inside, overlap) =
        (Arc::new(AtomicUsize::new(0)), Arc::new(AtomicBool::new(false)), Arc::new(AtomicBool::new(false)));
    let (r, i, o) = (runs.clone(), inside.clone(), overlap.clone());
    let serial = Serial::new(pool, move |_: &&str| {
        if i.swap(true, Ordering::SeqCst) {
            o.store(true, Ordering::SeqCst);
        }
        r.fetch_add(1, Ordering::SeqCst);
        thread::sleep(Duration::from_millis(30));
        i.store(false, Ordering::SeqCst);
    });
    for _ in 0..50 {
        serial.request("wt").unwrap();
    }
    until("the runs to finish", || serial.active() == 0);
    let n = runs.load(Ordering::SeqCst);
    assert!((1..=2).contains(&n), "{n} runs");
    assert!(!overlap.load(Ordering::SeqCst));
}

fn peak(pool: &Arc<Pool>, jobs: usize) -> usize {
    let (now, max) = (Arc::new(AtomicUsize::new(0)), Arc::new(AtomicUsize::new(0)));
    let handles: Vec<_> = (0..jobs)
        .map(|_| {
            let (p, now, max) = (pool.clone(), now.clone(), max.clone());
            thread::spawn(move || {
                p.run(move || {
                    max.fetch_max(now.fetch_add(1, Ordering::SeqCst) + 1, Ordering::SeqCst);
                    thread::sleep(Duration::from_millis(20));
                    now.fetch_sub(1, Ordering::SeqCst);
                })
            })
        })
        .collect();
    handles.into_iter().for_each(|h| h.join().unwrap().unwrap());
    max.load(Ordering::SeqCst)
}

#[test]
fn the_limit_caps_running_jobs_and_can_rise() {
    let pool = Arc::new(Pool::new(4, 64, Duration::from_secs(5)));
    pool.set_limit(1);
    thread::sleep(crate::pool::RECHECK * 2);
    assert_eq!(peak(&pool, 6), 1);
    pool.set_limit(9);
    assert_eq!(pool.limit(), 4);
    assert!(peak(&pool, 8) > 1);
}

#[test]
fn allowed_follows_idle_cores_and_free_memory() {
    let idle = Headroom { cores: 8, load: 0.5, mem_free_pct: Some(60) };
    assert_eq!(allowed(8, 0, &idle), 8);
    let busy = Headroom { load: 6.0, ..idle };
    assert_eq!(allowed(8, 0, &busy), 2);
    assert_eq!(allowed(8, 4, &busy), 6, "our own checks leave room for themselves");
    assert_eq!(allowed(8, 0, &Headroom { load: 30.0, ..idle }), 1);
    assert_eq!(allowed(8, 0, &Headroom { mem_free_pct: Some(25), ..idle }), 4);
    assert_eq!(allowed(8, 0, &Headroom { mem_free_pct: Some(8), ..idle }), 1);
    assert!(Headroom { mem_free_pct: Some(4), ..idle }.critical());
    assert!(!Headroom { mem_free_pct: None, ..idle }.critical());
}
