//! Claims (ADR 7): a session reserves a scope. A claim lapses when it is released or its session ends.

use std::path::PathBuf;

use redb::{ReadableDatabase, ReadableTable};
use serde::{Deserialize, Serialize};

use crate::{CLAIMS, Store, StoreError, now};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Claim {
    pub id: String,
    pub session: String,
    pub worktree: PathBuf,
    /// `context:<name>`, `layer:<name>` or a path glob.
    pub scope: String,
    /// For a `lines:` scope, the blob whose lines it counts.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub blob: Option<String>,
    pub reason: Option<String>,
    /// Unix seconds.
    pub at: i64,
    pub released: Option<i64>,
    /// The holding session has ended. Filled in when listing all, never stored.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub ended: bool,
    /// Sessions the user let edit in the scope too (ADR 18).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub shared: Vec<Share>,
}

/// A session that edits in another's claim with the user's consent.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Share {
    pub session: String,
    pub title: Option<String>,
    /// Unix seconds.
    pub at: i64,
    /// The holder was told.
    #[serde(default)]
    pub told: bool,
}

#[derive(Debug, Clone, Default)]
pub struct NewClaim {
    pub session: String,
    pub worktree: PathBuf,
    pub scope: String,
    pub blob: Option<String>,
    pub reason: Option<String>,
}

fn number(id: &str) -> u64 {
    id.trim_start_matches('c').parse().unwrap_or(0)
}

impl Store {
    pub fn claim(&self, new: &NewClaim) -> Result<Claim, StoreError> {
        if self.session(&new.session)?.ended.is_some() {
            return Err(StoreError::Ended(new.session.clone()));
        }
        self.with(|db| {
            let tx = db.begin_write()?;
            let claim = {
                let mut t = tx.open_table(CLAIMS)?;
                let mut last = 0;
                for row in t.iter()? {
                    last = last.max(number(row?.0.value()));
                }
                let claim = Claim {
                    id: format!("c{}", last + 1),
                    session: new.session.clone(),
                    worktree: new.worktree.clone(),
                    scope: new.scope.clone(),
                    blob: new.blob.clone(),
                    reason: new.reason.clone(),
                    at: now(),
                    released: None,
                    ended: false,
                    shared: Vec::new(),
                };
                t.insert(claim.id.as_str(), serde_json::to_vec(&claim)?.as_slice())?;
                claim
            };
            tx.commit()?;
            Ok(claim)
        })
    }

    /// Writes the claim back when `change` returns true.
    fn update_claim(&self, id: &str, change: impl FnOnce(&mut Claim) -> bool) -> Result<Claim, StoreError> {
        self.with(|db| {
            let tx = db.begin_write()?;
            let claim = {
                let mut t = tx.open_table(CLAIMS)?;
                let row = t.get(id)?.ok_or_else(|| StoreError::UnknownClaim(id.into()))?;
                let mut claim: Claim = serde_json::from_slice(row.value())?;
                drop(row);
                if change(&mut claim) {
                    t.insert(id, serde_json::to_vec(&claim)?.as_slice())?;
                }
                claim
            };
            tx.commit()?;
            Ok(claim)
        })
    }

    /// Releasing a released claim changes nothing.
    pub fn release(&self, id: &str) -> Result<Claim, StoreError> {
        self.update_claim(id, |c| {
            let open = c.released.is_none();
            if open {
                c.released = Some(now());
            }
            open
        })
    }

    /// Lets `session` edit in the claim's scope. False when it could already.
    pub fn share(&self, id: &str, session: &str, title: Option<String>) -> Result<bool, StoreError> {
        let mut added = false;
        self.update_claim(id, |c| {
            added = !c.shared.iter().any(|s| s.session == session);
            if added {
                c.shared.push(Share { session: session.into(), title, at: now(), told: false });
            }
            added
        })?;
        Ok(added)
    }

    /// The holder was told that `session` shares the claim.
    pub fn told(&self, id: &str, session: &str) -> Result<(), StoreError> {
        let share =
            |c: &mut Claim| c.shared.iter_mut().find(|s| s.session == session && !s.told).map(|s| s.told = true);
        self.update_claim(id, |c| share(c).is_some()).map(drop)
    }

    /// Live claims in ID order; with `all`, released ones and those of ended sessions too.
    pub fn claims(&self, all: bool) -> Result<Vec<Claim>, StoreError> {
        let mut claims: Vec<Claim> = self.with(|db| {
            let tx = db.begin_read()?;
            let t = tx.open_table(CLAIMS)?;
            let mut out = Vec::new();
            for row in t.iter()? {
                out.push(serde_json::from_slice(row?.1.value())?);
            }
            Ok(out)
        })?;
        claims.sort_by_key(|c| number(&c.id));
        let live: Vec<String> = self.sessions(false)?.into_iter().map(|s| s.id).collect();
        claims.iter_mut().for_each(|c| c.ended = !live.contains(&c.session));
        if !all {
            claims.retain(|c| c.released.is_none() && !c.ended);
        }
        Ok(claims)
    }
}

#[cfg(test)]
mod tests;
