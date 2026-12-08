//! One daemon per repository: JSON-RPC 2.0 over a Unix socket, one JSON message per line.
//! It watches every worktree and pushes finding changes to subscribers (ADR 4, ADR 5).

pub mod client;
pub mod protocol;
mod server;
mod state;
mod watch;

use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

pub use client::{Client, ClientError};
pub use server::{DaemonError, Options, serve};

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

/// Version plus the binary's modification time, so a rebuilt client replaces an old daemon.
pub fn build_id() -> String {
    let modified = std::env::current_exe()
        .and_then(|exe| exe.metadata())
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map_or(0, |d| d.as_secs());
    format!("{}+{modified}", env!("CARGO_PKG_VERSION"))
}
