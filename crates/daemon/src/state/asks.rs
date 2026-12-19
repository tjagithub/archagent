//! What sessions were asked and sent about each other (ADR 18); `conflicts` and `trial` read it.

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::Mutex;

/// An edit the user was asked about: the file, and hashes of it before and with the edit.
#[derive(Debug)]
pub(crate) struct Asked {
    pub file: PathBuf,
    pub before: Option<u64>,
    pub after: u64,
}

/// Session and claim ID to the edit asked about.
pub(crate) type Asks = Mutex<HashMap<(String, String), Asked>>;

/// Session and worktree to the hashes of the clashes sent at the end of the last turn there.
pub(crate) type Clashes = Mutex<HashMap<(String, PathBuf), HashSet<u64>>>;
