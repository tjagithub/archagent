//! The machine-wide permit pool that every check draws from: all daemons and `--no-daemon` runs.

use std::env::var_os;
use std::path::PathBuf;
use std::sync::OnceLock;

use archagent_broker::{Permit, Permits};

static PERMITS: OnceLock<Permits> = OnceLock::new();

/// One slot per core, or `ARCHAGENT_PERMITS`. The directory is per user, or `ARCHAGENT_PERMITS_DIR`.
pub fn permits() -> &'static Permits {
    PERMITS.get_or_init(|| {
        let cores = std::thread::available_parallelism().map_or(4, |n| n.get());
        let slots = std::env::var("ARCHAGENT_PERMITS").ok().and_then(|s| s.parse().ok()).unwrap_or(cores);
        Permits::new(dir(), slots)
    })
}

/// Waits for a machine-wide slot; dropping the permit frees it.
pub fn hold() -> Permit {
    permits().acquire()
}

fn dir() -> PathBuf {
    if let Some(d) = var_os("ARCHAGENT_PERMITS_DIR") {
        return d.into();
    }
    let home = || var_os("HOME").map(PathBuf::from);
    let cache = var_os("XDG_CACHE_HOME").map(PathBuf::from).or_else(|| {
        let sub = if cfg!(target_os = "macos") { "Library/Caches" } else { ".cache" };
        home().map(|h| h.join(sub))
    });
    cache.unwrap_or_else(std::env::temp_dir).join("archagent").join("permits")
}
