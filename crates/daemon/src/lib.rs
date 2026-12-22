//! One daemon per repository: JSON-RPC 2.0 over a Unix socket, one JSON message per line.
//! It watches every worktree and pushes finding changes to subscribers (ADR 4, ADR 5).
//! Work goes through bounded mailboxes and a fixed worker pool (ADR 15).

pub mod agent;
mod board;
mod changes;
mod claims;
pub mod client;
mod conflicts;
mod elsewhere;
mod exits;
mod findings;
mod headroom;
mod hooks;
mod life;
mod liveness;
pub mod machine;
mod memory;
mod options;
mod outbox;
mod overview;
mod peer;
mod placed;
pub mod protocol;
mod rpc;
mod server;
mod sessions;
mod state;
mod trial;
mod update;
mod views;
mod watch;

#[cfg(test)]
mod tests;

use std::fs::{File, OpenOptions};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, OnceLock, PoisonError};
use std::time::UNIX_EPOCH;

pub use client::{Client, ClientError};
pub use options::Options;
pub use server::{DaemonError, serve};
pub use update::{Checked, check_now};

pub(crate) fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Socket paths are limited to about 104 bytes. Longer ones move to the temp dir.
const MAX_SOCKET_PATH: usize = 100;

pub fn socket_path(common_dir: &Path) -> PathBuf {
    let path = common_dir.join("archagent").join("daemon.sock");
    if path.as_os_str().len() < MAX_SOCKET_PATH {
        return path;
    }
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in common_dir.as_os_str().as_encoded_bytes() {
        h = (h ^ u64::from(*b)).wrapping_mul(0x0100_0000_01b3);
    }
    std::env::temp_dir().join(format!("archagent-{h:016x}.sock"))
}

/// Locked by the running daemon for its whole life. Only the holder may create or remove the socket.
pub fn lock_path(common_dir: &Path) -> PathBuf {
    common_dir.join("archagent").join("daemon.lock")
}

/// Locked by the one client that starts or replaces the daemon.
fn start_lock_path(common_dir: &Path) -> PathBuf {
    common_dir.join("archagent").join("start.lock")
}

fn open_lock(path: &Path) -> std::io::Result<File> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    OpenOptions::new().create(true).truncate(false).write(true).open(path)
}

/// Version plus the binary's modification time, so a rebuilt client replaces an old daemon.
/// Read once, as an install puts another file at the path of a process that still runs the old one.
pub fn build_id() -> &'static str {
    static ID: OnceLock<String> = OnceLock::new();
    ID.get_or_init(|| {
        let modified = std::env::current_exe()
            .and_then(|exe| exe.metadata())
            .and_then(|m| m.modified())
            .ok()
            .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
            .map_or(0, |d| d.as_secs());
        format!("{}-{modified}", env!("CARGO_PKG_VERSION"))
    })
}
