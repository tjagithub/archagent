//! What `session.watch` pushes: all that a session's user wants to see, whole each time.

use std::path::PathBuf;

use archagent_core::delivery::Summary;
use archagent_store::Claim;
use serde::{Deserialize, Serialize};

/// Pushed as `session.state` at the start and after each change.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Overview {
    pub session: String,
    /// The worktree the session started in, then the others it edits.
    pub worktrees: Vec<Place>,
    /// Open claims of all sessions in this repository.
    pub claims: Vec<Claim>,
    /// The daemon's version, for the title.
    #[serde(default)]
    pub version: String,
    /// What the self-update does: a build that runs, or one that failed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub update: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Place {
    pub root: PathBuf,
    /// None without an `archagent.toml`: nothing is checked there.
    pub rules: Option<Rules>,
    /// None until the first check ends.
    pub change: Option<Change>,
    pub error: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Rules {
    /// Short hash of `archagent.toml`.
    pub sha: String,
    pub enforce: usize,
    pub warn: usize,
}

/// The session's work in one worktree, over the range that the end of its turn checks.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Change {
    /// Source files that differ.
    pub files: usize,
    pub summary: Summary,
    /// New or worse findings that nobody accepted.
    pub enforce: usize,
    pub warn: usize,
    /// The most severe of them.
    pub open: Vec<Open>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Open {
    pub key: String,
    pub enforce: bool,
    pub path: String,
    pub line: u32,
    pub message: String,
    pub fix: Option<String>,
}
