//! Machine-wide permits: one lock file per slot in a directory every process shares. The kernel drops a
//! slot's lock when its holder exits, so a killed process never leaks one. After mbx's permit pool.

use std::fs::{File, OpenOptions, TryLockError};
use std::io;
use std::path::PathBuf;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// Waiters poll: a released slot wakes no one, and mbx measured that watching for releases did not pay.
const POLL_FIRST: Duration = Duration::from_millis(2);
const POLL_MAX: Duration = Duration::from_millis(25);

/// `slots` lock files named `slot-<n>` in `dir`. Processes that use different sizes share the
/// lower slots, so the largest size wins and nothing deadlocks.
#[derive(Debug, Clone)]
pub struct Permits {
    dir: PathBuf,
    slots: usize,
}

/// A held slot, freed on drop. Without a slot when the directory could not be used.
#[derive(Debug)]
pub struct Permit {
    held: Option<(usize, File)>,
}

impl Permit {
    pub fn slot(&self) -> Option<usize> {
        self.held.as_ref().map(|(n, _)| *n)
    }
}

fn noise() -> usize {
    let nanos = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.subsec_nanos());
    nanos as usize ^ std::process::id() as usize
}

impl Permits {
    pub fn new(dir: impl Into<PathBuf>, slots: usize) -> Self {
        Self { dir: dir.into(), slots: slots.max(1) }
    }

    pub fn slots(&self) -> usize {
        self.slots
    }

    fn open(&self, n: usize) -> io::Result<File> {
        std::fs::create_dir_all(&self.dir)?;
        OpenOptions::new().create(true).truncate(false).write(true).open(self.dir.join(format!("slot-{n}")))
    }

    /// A free slot now, or `None` when all are held. Starts at a varying slot to spread the scans.
    pub fn try_acquire(&self) -> io::Result<Option<Permit>> {
        let start = noise() % self.slots;
        for k in 0..self.slots {
            let n = (start + k) % self.slots;
            let file = self.open(n)?;
            match file.try_lock() {
                Ok(()) => return Ok(Some(Permit { held: Some((n, file)) })),
                Err(TryLockError::WouldBlock) => {}
                Err(TryLockError::Error(e)) => return Err(e),
            }
        }
        Ok(None)
    }

    /// Waits for a slot. A pool that fails is a courtesy lost, not an error: the work runs without one.
    pub fn acquire(&self) -> Permit {
        let mut delay = POLL_FIRST;
        loop {
            match self.try_acquire() {
                Ok(Some(p)) => return p,
                Ok(None) => {}
                Err(e) => {
                    eprintln!(
                        "archagent: machine permits in {} unavailable ({e}); running without one",
                        self.dir.display()
                    );
                    return Permit { held: None };
                }
            }
            let jitter = Duration::from_micros((noise() % 1000) as u64);
            std::thread::sleep(delay + jitter);
            delay = (delay * 2).min(POLL_MAX);
        }
    }

    /// Slots held by any process now. A probe: it takes each free slot for a moment.
    pub fn held(&self) -> usize {
        let busy = |n| self.open(n).is_ok_and(|f| matches!(f.try_lock(), Err(TryLockError::WouldBlock)));
        (0..self.slots).filter(|&n| busy(n)).count()
    }
}
