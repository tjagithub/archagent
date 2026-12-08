//! Daemon state that must outlive the daemon, in redb at `<common>/archagent/store.redb`.
//! Only the daemon opens it; redb locks the file. Sessions now; events, runtime views and acks next (ADR 7, ADR 12).

mod sessions;
#[cfg(test)]
mod tests;

use std::path::Path;
use std::sync::RwLock;
use std::time::{SystemTime, UNIX_EPOCH};

use redb::backends::InMemoryBackend;
use redb::{Database, TableDefinition};

pub use sessions::{EndReason, NewSession, Session};

/// Session ID to the session as JSON, so fields can be added without a migration.
const SESSIONS: TableDefinition<&str, &[u8]> = TableDefinition::new("sessions");
/// Client key to session ID.
const CLIENTS: TableDefinition<&str, &str> = TableDefinition::new("clients");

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
