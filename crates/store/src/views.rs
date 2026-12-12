//! Runtime views (ADR 12): nested like spans, IDs v1, v1.1. A closed view keeps its roll-up,
//! and its parent keeps the roll-ups of its closed children.

use std::path::PathBuf;

use archagent_core::runtime::{Rollup, ViewSettings};
use redb::{ReadableDatabase, ReadableTable, Table};
use serde::{Deserialize, Serialize};

use crate::{Store, StoreError, VIEWS, now};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct View {
    pub id: String,
    pub parent: Option<String>,
    /// The session that owns it; the view closes when that session ends.
    pub session: Option<String>,
    pub worktree: PathBuf,
    pub settings: ViewSettings,
    /// Unix seconds.
    pub opened: i64,
    pub closed: Option<i64>,
    pub rollup: Option<Rollup>,
    /// The roll-ups of closed children, in close order.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub children: Vec<Closed>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Closed {
    pub id: String,
    pub rollup: Rollup,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct NewView {
    pub worktree: PathBuf,
    pub parent: Option<String>,
    /// Defaults to the parent's session.
    pub session: Option<String>,
    pub settings: ViewSettings,
}

type Views<'t> = Table<'t, &'static str, &'static [u8]>;

fn get(t: &impl ReadableTable<&'static str, &'static [u8]>, id: &str) -> Result<View, StoreError> {
    let v = t.get(id)?.ok_or_else(|| StoreError::UnknownView(id.into()))?;
    Ok(serde_json::from_slice(v.value())?)
}

fn put(t: &mut Views<'_>, v: &View) -> Result<(), StoreError> {
    t.insert(v.id.as_str(), serde_json::to_vec(v)?.as_slice())?;
    Ok(())
}

fn order(id: &str) -> Vec<u64> {
    id.trim_start_matches('v').split('.').map(|n| n.parse().unwrap_or(u64::MAX)).collect()
}

/// Every view, parents before their children.
fn all(t: &impl ReadableTable<&'static str, &'static [u8]>) -> Result<Vec<View>, StoreError> {
    let mut out = Vec::new();
    for row in t.iter()? {
        out.push(serde_json::from_slice::<View>(row?.1.value())?);
    }
    out.sort_by_cached_key(|v| order(&v.id));
    Ok(out)
}

fn next_id(views: &[View], parent: Option<&str>) -> String {
    let last = views
        .iter()
        .filter(|v| v.parent.as_deref() == parent)
        .filter_map(|v| v.id.rsplit(['.', 'v']).next()?.parse::<u64>().ok())
        .max()
        .unwrap_or(0);
    parent.map_or_else(|| format!("v{}", last + 1), |p| format!("{p}.{}", last + 1))
}

fn is_under(id: &str, root: &str) -> bool {
    id == root || id.strip_prefix(root).is_some_and(|rest| rest.starts_with('.'))
}

impl Store {
    pub fn open_view(&self, new: &NewView) -> Result<View, StoreError> {
        let parent = new.parent.as_deref().map(|p| self.view(p)).transpose()?;
        if let Some(p) = &parent {
            if p.closed.is_some() {
                return Err(StoreError::ViewClosed(p.id.clone()));
            }
            if p.worktree != new.worktree {
                return Err(StoreError::OtherWorktree { view: p.id.clone(), worktree: p.worktree.clone() });
            }
        }
        let session = new.session.clone().or_else(|| parent.as_ref().and_then(|p| p.session.clone()));
        if let Some(s) = &session
            && self.session(s)?.ended.is_some()
        {
            return Err(StoreError::Ended(s.clone()));
        }
        self.with(|db| {
            let tx = db.begin_write()?;
            let view = {
                let mut t = tx.open_table(VIEWS)?;
                let id = next_id(&all(&t)?, new.parent.as_deref());
                let view = View {
                    id,
                    parent: new.parent.clone(),
                    session,
                    worktree: new.worktree.clone(),
                    settings: new.settings.clone(),
                    opened: now(),
                    closed: None,
                    rollup: None,
                    children: vec![],
                };
                put(&mut t, &view)?;
                view
            };
            tx.commit()?;
            Ok(view)
        })
    }

    pub fn view(&self, id: &str) -> Result<View, StoreError> {
        self.with(|db| get(&db.begin_read()?.open_table(VIEWS)?, id))
    }

    /// The view and its ancestors, outermost first.
    pub fn chain(&self, id: &str) -> Result<Vec<View>, StoreError> {
        let mut chain = vec![self.view(id)?];
        while let Some(p) = chain.last().and_then(|v| v.parent.clone()) {
            chain.push(self.view(&p)?);
        }
        chain.reverse();
        Ok(chain)
    }

    /// The open views at or under `id`, innermost first: the order to close them in.
    pub fn open_under(&self, id: &str) -> Result<Vec<String>, StoreError> {
        let mut ids: Vec<String> = self.views(false)?.into_iter().map(|v| v.id).filter(|v| is_under(v, id)).collect();
        ids.reverse();
        Ok(ids)
    }

    /// Closes a view with its roll-up and hands the roll-up to its parent. Close children first.
    pub fn close_view(&self, id: &str, rollup: Rollup) -> Result<View, StoreError> {
        self.with(|db| {
            let tx = db.begin_write()?;
            let view = {
                let mut t = tx.open_table(VIEWS)?;
                let mut view = get(&t, id)?;
                if view.closed.is_some() {
                    return Err(StoreError::ViewClosed(id.into()));
                }
                view.closed = Some(now());
                view.rollup = Some(rollup.clone());
                put(&mut t, &view)?;
                if let Some(p) = &view.parent {
                    let mut parent = get(&t, p)?;
                    parent.children.push(Closed { id: id.into(), rollup });
                    put(&mut t, &parent)?;
                }
                view
            };
            tx.commit()?;
            Ok(view)
        })
    }

    /// Open views only, unless `all`; parents before their children.
    pub fn views(&self, all_views: bool) -> Result<Vec<View>, StoreError> {
        let views = self.with(|db| all(&db.begin_read()?.open_table(VIEWS)?))?;
        Ok(views.into_iter().filter(|v| all_views || v.closed.is_none()).collect())
    }

    /// The open views owned by these sessions, innermost first.
    pub fn session_views(&self, sessions: &[String]) -> Result<Vec<String>, StoreError> {
        let mut ids: Vec<String> = self
            .views(false)?
            .into_iter()
            .filter(|v| v.session.as_ref().is_some_and(|s| sessions.contains(s)))
            .map(|v| v.id)
            .collect();
        ids.reverse();
        Ok(ids)
    }
}

#[cfg(test)]
mod tests;
