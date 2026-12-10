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
    pub reason: Option<String>,
    /// Unix seconds.
    pub at: i64,
    pub released: Option<i64>,
}

#[derive(Debug, Clone, Default)]
pub struct NewClaim {
    pub session: String,
    pub worktree: PathBuf,
    pub scope: String,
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
                    reason: new.reason.clone(),
                    at: now(),
                    released: None,
                };
                t.insert(claim.id.as_str(), serde_json::to_vec(&claim)?.as_slice())?;
                claim
            };
            tx.commit()?;
            Ok(claim)
        })
    }

    /// Releasing a released claim changes nothing.
    pub fn release(&self, id: &str) -> Result<Claim, StoreError> {
        self.with(|db| {
            let tx = db.begin_write()?;
            let claim = {
                let mut t = tx.open_table(CLAIMS)?;
                let row = t.get(id)?.ok_or_else(|| StoreError::UnknownClaim(id.into()))?;
                let mut claim: Claim = serde_json::from_slice(row.value())?;
                drop(row);
                if claim.released.is_none() {
                    claim.released = Some(now());
                    t.insert(id, serde_json::to_vec(&claim)?.as_slice())?;
                }
                claim
            };
            tx.commit()?;
            Ok(claim)
        })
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
        if !all {
            let live: Vec<String> = self.sessions(false)?.into_iter().map(|s| s.id).collect();
            claims.retain(|c| c.released.is_none() && live.contains(&c.session));
        }
        Ok(claims)
    }
}
