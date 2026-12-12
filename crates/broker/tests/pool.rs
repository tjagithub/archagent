//! Pool properties: the limit bounds running jobs, every job runs once, and closing refuses new work.

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, mpsc};
use std::thread;
use std::time::Duration;

use archagent_broker::{Pool, PoolError};
use proptest::prelude::*;

/// Runs `jobs` short jobs from as many threads; returns the peak of jobs running at once and the results.
fn peak(pool: &Arc<Pool>, jobs: usize) -> (usize, Vec<usize>) {
    let (now, max) = (Arc::new(AtomicUsize::new(0)), Arc::new(AtomicUsize::new(0)));
    let handles: Vec<_> = (0..jobs)
        .map(|n| {
            let (p, now, max) = (pool.clone(), now.clone(), max.clone());
            thread::spawn(move || {
                p.run(move || {
                    max.fetch_max(now.fetch_add(1, Ordering::SeqCst) + 1, Ordering::SeqCst);
                    thread::sleep(Duration::from_millis(3));
                    now.fetch_sub(1, Ordering::SeqCst);
                    n
                })
            })
        })
        .collect();
    let results = handles.into_iter().map(|h| h.join().unwrap().unwrap()).collect();
    (max.load(Ordering::SeqCst), results)
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(16))]

    #[test]
    fn running_jobs_never_exceed_the_limit_and_each_runs_once(workers in 1usize..4, limit in 0usize..6, jobs in 1usize..10) {
        let pool = Arc::new(Pool::new(workers, 16, Duration::from_secs(30)));
        pool.set_limit(limit);
        let (most, results) = peak(&pool, jobs);
        prop_assert!(most <= limit.clamp(1, workers), "{most} ran at once with limit {}", pool.limit());
        prop_assert_eq!(results, (0..jobs).collect::<Vec<_>>());
        pool.close();
    }
}

#[test]
fn the_limit_is_always_clamped_to_one_through_the_workers() {
    let pool = Pool::new(3, 1, Duration::ZERO);
    for n in [0, 1, 2, 3, 4, usize::MAX, 2, 0] {
        pool.set_limit(n);
        assert_eq!(pool.limit(), n.clamp(1, 3), "set_limit({n})");
    }
    pool.close();
}

#[test]
fn zero_workers_or_capacity_mean_one() {
    let pool = Pool::new(0, 0, Duration::ZERO);
    assert_eq!((pool.workers(), pool.capacity(), pool.limit()), (1, 1, 1));
    assert_eq!(pool.run(|| 5), Ok(5));
    pool.close();
}

#[test]
fn a_closed_pool_refuses_new_jobs() {
    let pool = Pool::new(2, 4, Duration::from_secs(1));
    pool.close();
    assert_eq!(pool.submit(|| {}), Err(PoolError::Closed));
    assert_eq!(pool.run(|| 1), Err(PoolError::Closed));
}

#[test]
fn a_waiting_submit_reports_busy_when_no_room_comes() {
    let pool = Pool::new(1, 1, Duration::from_millis(20));
    let (hold, gate) = mpsc::channel::<()>();
    let (started, seen) = mpsc::channel();
    pool.submit(move || {
        started.send(()).unwrap();
        let _ = gate.recv();
    })
    .unwrap();
    seen.recv().unwrap();
    pool.submit(|| {}).unwrap();
    assert_eq!(pool.submit(|| {}), Err(PoolError::Busy));
    assert_eq!(pool.queued(), 1);
    drop(hold);
    pool.close();
}

#[test]
fn every_pool_error_reads_differently() {
    let all = [PoolError::Busy, PoolError::Closed, PoolError::Panicked].map(|e| e.to_string());
    assert!(all.iter().all(|t| !t.is_empty()));
    assert!(all[0] != all[1] && all[1] != all[2] && all[0] != all[2]);
}
