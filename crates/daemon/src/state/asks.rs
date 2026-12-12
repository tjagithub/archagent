//! Edits in other sessions' claims that the user was asked about (ADR 18); `conflicts` reads and settles them.

use std::collections::HashMap;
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
