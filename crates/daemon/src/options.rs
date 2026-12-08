use std::thread;
use std::time::Duration;

#[derive(Debug, Clone)]
pub struct Options {
    /// Stop after this long without requests or subscribers.
    pub idle: Duration,
    /// Stop this soon instead once every agent that used the daemon has exited.
    pub linger: Duration,
    /// How often to check that agent processes still run.
    pub reap: Duration,
    /// Wait for this long without file changes before a recheck.
    pub quiescence: Duration,
    /// Threads that run checks.
    pub workers: usize,
    /// Checks that may wait for a worker. A request waits up to `wait` for room, then gets `BUSY`.
    pub queue: usize,
    pub wait: Duration,
}

impl Default for Options {
    fn default() -> Self {
        let secs =
            |k: &str, d: u64| Duration::from_secs(std::env::var(k).ok().and_then(|s| s.parse().ok()).unwrap_or(d));
        let (idle, linger) = (secs("ARCHAGENT_IDLE_SECS", 1800), secs("ARCHAGENT_LINGER_SECS", 60));
        let workers = thread::available_parallelism().map_or(4, |n| n.get());
        let quiescence = Duration::from_millis(300);
        let reap = Duration::from_secs(15);
        Self { idle, linger, reap, quiescence, workers, queue: workers * 4, wait: Duration::from_secs(30) }
    }
}
