//! Daemon state that must outlive the daemon, in redb at `<common>/archagent/store.redb`.
//! Only the daemon opens it; redb locks the file. Sessions, views, delivery marks, claims and events (ADR 7, ADR 12).

mod claims;
mod events;
mod marks;
mod sessions;
#[cfg(test)]
mod tests;
mod views;

use std::path::Path;
use std::sync::RwLock;
use std::time::{SystemTime, UNIX_EPOCH};

use redb::backends::InMemoryBackend;
use redb::{Database, TableDefinition};

pub use claims::{Claim, NewClaim, Share};
pub use events::KEEP_EVENTS;
pub use sessions::{EndReason, NewSession, Session};
pub use views::{Closed, NewView, View};

/// Claim ID to the claim as JSON.
const CLAIMS: TableDefinition<&str, &[u8]> = TableDefinition::new("claims");
/// Session ID to the session as JSON, so fields can be added without a migration.
const SESSIONS: TableDefinition<&str, &[u8]> = TableDefinition::new("sessions");
/// Client key to session ID.
const CLIENTS: TableDefinition<&str, &str> = TableDefinition::new("clients");
/// `<recipient>\u{1f}<finding key>` to its delivery mark as JSON.
const MARKS: TableDefinition<&str, &[u8]> = TableDefinition::new("marks");
/// Sequence number to a pushed event as JSON.
const EVENTS: TableDefinition<u64, &[u8]> = TableDefinition::new("events");
/// View ID to the view as JSON.
const VIEWS: TableDefinition<&str, &[u8]> = TableDefinition::new("views");

#[derive(Debug, thiserror::Error)]
pub enum StoreError {
    #[error("store: {0}")]
    Db(#[from] redb::Error),
    #[error("store: {0}")]
    Json(#[from] serde_json::Error),
    #[error("store: {0}")]
    Io(#[from] std::io::Error),
    #[error("no session {0}")]
    UnknownSession(String),
    #[error("session {0} has ended")]
    Ended(String),
    #[error("no view {0}")]
    UnknownView(String),
    #[error("view {0} is closed")]
    ViewClosed(String),
    #[error("view {view} belongs to worktree {}", worktree.display())]
    OtherWorktree { view: String, worktree: std::path::PathBuf },
    #[error("no claim {0}")]
    UnknownClaim(String),
    #[error("the store is closed")]
    Closed,
}

macro_rules! from_redb {
    ($($t:ident),*) => {$(
        impl From<redb::$t> for StoreError {
            fn from(e: redb::$t) -> Self {
                Self::Db(e.into())
            }
        }
    )*};
}
from_redb!(DatabaseError, TransactionError, TableError, StorageError, CommitError);

/// Reads run beside the one writer (MVCC). The lock only guards `close`, which releases the file lock.
pub struct Store {
    db: RwLock<Option<Database>>,
}

impl Store {
    pub fn open(path: &Path) -> Result<Self, StoreError> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        Self::init(Database::create(path)?)
    }

    pub fn in_memory() -> Result<Self, StoreError> {
        Self::init(Database::builder().create_with_backend(InMemoryBackend::new())?)
    }

    /// Creates the tables, so read transactions can open them.
    fn init(db: Database) -> Result<Self, StoreError> {
        let tx = db.begin_write()?;
        tx.open_table(SESSIONS)?;
        tx.open_table(CLIENTS)?;
        tx.open_table(VIEWS)?;
        tx.open_table(MARKS)?;
        tx.open_table(CLAIMS)?;
        tx.open_table(EVENTS)?;
        tx.commit()?;
        Ok(Self { db: RwLock::new(Some(db)) })
    }

    /// Releases the file, so the next daemon in this process can open it. Later calls fail with `Closed`.
    pub fn close(&self) {
        *self.db.write().unwrap_or_else(std::sync::PoisonError::into_inner) = None;
    }

    pub(crate) fn with<T>(&self, f: impl FnOnce(&Database) -> Result<T, StoreError>) -> Result<T, StoreError> {
        let guard = self.db.read().unwrap_or_else(std::sync::PoisonError::into_inner);
        f(guard.as_ref().ok_or(StoreError::Closed)?)
    }
}

/// Seconds since the Unix epoch.
pub(crate) fn now() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| i64::try_from(d.as_secs()).unwrap_or(i64::MAX))
}
