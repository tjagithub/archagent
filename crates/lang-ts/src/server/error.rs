//! Why there are no types, and the limits a server runs under (ADR 20).

use std::path::PathBuf;
use std::time::Duration;

/// Why a binary is not run.
#[derive(Debug, thiserror::Error)]
pub enum Refusal {
    #[error("no TypeScript binary: set ARCHAGENT_TSC, or [types] tsc in the user file")]
    NotSet,
    #[error("TypeScript binary {0:?} is a relative path: give an absolute one")]
    Relative(PathBuf),
    #[error("TypeScript binary {path:?} is inside the worktree {root:?}: code cannot choose what runs")]
    InWorktree { path: PathBuf, root: PathBuf },
    #[error("cannot run TypeScript binary {path:?}: {cause}")]
    Unusable { path: PathBuf, cause: String },
    #[error("archagent.toml asks for TypeScript {wanted}, and {found} is not it")]
    Version { wanted: String, found: String },
}

#[derive(Debug, thiserror::Error)]
pub enum ServerError {
    #[error("cannot start the TypeScript server {path:?}: {cause}")]
    Start { path: PathBuf, cause: std::io::Error },
    #[error("the TypeScript server took more than {limit:?} to answer {method}")]
    Time { method: &'static str, limit: Duration },
    #[error("the TypeScript server used more than {limit} bytes of memory during {method}")]
    Memory { method: &'static str, limit: u64 },
    #[error("the TypeScript server stopped during {method}: {cause}")]
    Exited { method: &'static str, cause: String },
    #[error("the TypeScript server refused {method}: {cause}")]
    Refused { method: &'static str, cause: String },
    #[error("the TypeScript server's answer to {method} is not understood: {cause}")]
    Answer { method: &'static str, cause: String },
}

#[derive(Debug, Clone, Copy)]
pub struct Limits {
    /// For one request, the load of a project included.
    pub time: Duration,
    /// Resident bytes of the child.
    pub memory: u64,
}

impl Default for Limits {
    fn default() -> Self {
        Self { time: Duration::from_secs(30), memory: 2 << 30 }
    }
}
