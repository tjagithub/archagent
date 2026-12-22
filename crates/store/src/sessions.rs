//! Sessions: one agent or subagent, bound to a worktree. Child IDs extend the parent's: 7, 7.1, 7.1.1.

use std::cmp::Reverse;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use redb::{ReadableDatabase, ReadableTable, Table};
use serde::{Deserialize, Serialize};

use crate::{CLIENTS, SESSIONS, Store, StoreError, now};

/// A known client's `last_seen` is rewritten at most this often, so a register per command stays a read.
const SEEN_EVERY: i64 = 60;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Session {
    pub id: String,
    pub parent: Option<String>,
    pub worktree: PathBuf,
    /// A stable key from the agent, such as its own session ID.
    pub client: Option<String>,
    pub label: Option<String>,
    /// The title the agent's user gave the session, such as Claude Code's `/rename`.
    #[serde(default)]
    pub title: Option<String>,
    /// `claude`, `codex`, or none when the session was registered by hand.
    pub harness: Option<String>,
    /// The agent process; the session ends when it exits.
    pub pid: Option<u32>,
    /// When that process started, so a reused PID does not keep the session open.
    pub pid_start: Option<String>,
    /// HEAD when the session was first registered: its work is what came after.
    #[serde(default)]
    pub start_commit: Option<String>,
    /// Every worktree it worked in, with a hash of the work there when its last turn ended. Empty before that.
    #[serde(default)]
    pub worktrees: BTreeMap<PathBuf, String>,
    /// The state of each other worktree when it was last looked at. None before the first look.
    #[serde(default)]
    pub elsewhere: Option<BTreeMap<PathBuf, String>>,
    /// Unix seconds.
    pub started: i64,
    pub last_seen: i64,
    pub ended: Option<i64>,
    pub end_reason: Option<EndReason>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EndReason {
    /// `session end`, or its parent ended.
    Request,
    /// The agent process exited.
    ProcessExited,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct NewSession {
    pub worktree: PathBuf,
    pub parent: Option<String>,
    pub client: Option<String>,
    pub label: Option<String>,
    pub harness: Option<String>,
    pub pid: Option<u32>,
    pub pid_start: Option<String>,
    #[serde(default)]
    pub start_commit: Option<String>,
}

type Sessions<'t> = Table<'t, &'static str, &'static [u8]>;

fn get(t: &impl ReadableTable<&'static str, &'static [u8]>, id: &str) -> Result<Session, StoreError> {
    let v = t.get(id)?.ok_or_else(|| StoreError::UnknownSession(id.into()))?;
    Ok(serde_json::from_slice(v.value())?)
}

fn put(t: &mut Sessions<'_>, s: &Session) -> Result<(), StoreError> {
    t.insert(s.id.as_str(), serde_json::to_vec(s)?.as_slice())?;
    Ok(())
}

/// Numeric order of the ID's parts: 1, 1.1, 1.2, 2, 10.
fn order(id: &str) -> Vec<u64> {
    id.split('.').map(|n| n.parse().unwrap_or(u64::MAX)).collect()
}

/// Every session, parents before their children.
fn all(t: &impl ReadableTable<&'static str, &'static [u8]>) -> Result<Vec<Session>, StoreError> {
    let mut out = Vec::new();
    for row in t.iter()? {
        out.push(serde_json::from_slice::<Session>(row?.1.value())?);
    }
    out.sort_by_cached_key(|s| order(&s.id));
    Ok(out)
}

fn next_id(t: &Sessions<'_>, parent: Option<&str>) -> Result<String, StoreError> {
    if let Some(p) = parent
        && get(t, p)?.ended.is_some()
    {
        return Err(StoreError::Ended(p.into()));
    }
    let last = all(t)?
        .iter()
        .filter(|s| s.parent.as_deref() == parent)
        .filter_map(|s| s.id.rsplit('.').next()?.parse::<u64>().ok())
        .max()
        .unwrap_or(0);
    Ok(parent.map_or_else(|| (last + 1).to_string(), |p| format!("{p}.{}", last + 1)))
}

/// The client's session, reopened and bound to the new process, if it is known.
fn renew(known: Session, new: &NewSession, t: i64) -> Session {
    let process =
        if new.pid.is_some() { (new.pid, new.pid_start.clone()) } else { (known.pid, known.pid_start.clone()) };
    let harness = new.harness.clone().or(known.harness.clone());
    let (pid, pid_start) = process;
    Session { ended: None, end_reason: None, last_seen: t, harness, pid, pid_start, ..known }
}

impl Store {
    /// Registers a session. A known client key returns its session again, reopened if it had ended.
    pub fn register(&self, new: &NewSession) -> Result<Session, StoreError> {
        let t = now();
        if let Some(c) = &new.client
            && let Some(s) = self.client_session(c)?
            && renew(s.clone(), new, s.last_seen) == s
            && t - s.last_seen < SEEN_EVERY
        {
            return Ok(s);
        }
        self.with(|db| {
            let tx = db.begin_write()?;
            let session = {
                let mut sessions = tx.open_table(SESSIONS)?;
                let mut clients = tx.open_table(CLIENTS)?;
                let known = match &new.client {
                    Some(c) => clients.get(c.as_str())?.map(|v| v.value().to_string()),
                    None => None,
                };
                let session = if let Some(id) = known {
                    renew(get(&sessions, &id)?, new, t)
                } else {
                    let id = next_id(&sessions, new.parent.as_deref())?;
                    if let Some(c) = &new.client {
                        clients.insert(c.as_str(), id.as_str())?;
                    }
                    let NewSession { worktree, parent, client, label, harness, pid, pid_start, start_commit } =
                        new.clone();
                    let (last_seen, ended, end_reason) = (t, None, None);
                    Session {
                        id,
                        parent,
                        worktree,
                        client,
                        label,
                        title: None,
                        harness,
                        pid,
                        pid_start,
                        start_commit,
                        worktrees: BTreeMap::new(),
                        elsewhere: None,
                        started: t,
                        last_seen,
                        ended,
                        end_reason,
                    }
                };
                put(&mut sessions, &session)?;
                session
            };
            tx.commit()?;
            Ok(session)
        })
    }

    pub fn client_session(&self, client: &str) -> Result<Option<Session>, StoreError> {
        self.with(|db| {
            let tx = db.begin_read()?;
            let Some(id) = tx.open_table(CLIENTS)?.get(client)?.map(|v| v.value().to_string()) else { return Ok(None) };
            get(&tx.open_table(SESSIONS)?, &id).map(Some)
        })
    }

    pub fn session(&self, id: &str) -> Result<Session, StoreError> {
        self.with(|db| get(&db.begin_read()?.open_table(SESSIONS)?, id))
    }

    fn update<T>(&self, id: &str, change: impl FnOnce(&mut Session) -> T) -> Result<T, StoreError> {
        self.with(|db| {
            let tx = db.begin_write()?;
            let out = {
                let mut sessions = tx.open_table(SESSIONS)?;
                let mut s = get(&sessions, id)?;
                let out = change(&mut s);
                put(&mut sessions, &s)?;
                out
            };
            tx.commit()?;
            Ok(out)
        })
    }

    /// Records activity of a session.
    pub fn seen(&self, id: &str) -> Result<(), StoreError> {
        self.update(id, |s| s.last_seen = now())
    }

    /// Keeps the session's title. False when it is the same.
    pub fn title(&self, id: &str, title: &str) -> Result<bool, StoreError> {
        if self.session(id)?.title.as_deref() == Some(title) {
            return Ok(false);
        }
        self.update(id, |s| s.title.replace(title.into()).as_deref() != Some(title))
    }

    /// Adds a worktree to those the session works in. False when it is one of them already.
    pub fn enter(&self, id: &str, worktree: &Path) -> Result<bool, StoreError> {
        if self.session(id)?.worktrees.contains_key(worktree) {
            return Ok(false);
        }
        self.update(id, |s| s.worktrees.insert(worktree.into(), String::new()).is_none())
    }

    /// Keeps the hash of the work in `worktree` at the end of a turn. False when it is still the same.
    pub fn turn_ended(&self, id: &str, worktree: &Path, work: &str) -> Result<bool, StoreError> {
        self.update(id, |s| s.worktrees.insert(worktree.into(), work.into()).as_deref() != Some(work))
    }

    /// Keeps the states of the other worktrees, unless it has them already.
    pub fn mark_elsewhere(&self, id: &str, states: BTreeMap<PathBuf, String>) -> Result<(), StoreError> {
        self.update(id, |s| {
            s.elsewhere.get_or_insert(states);
        })
    }

    /// Keeps the state of another worktree. False when it is the same, or none was marked yet.
    pub fn moved(&self, id: &str, worktree: &Path, state: &str) -> Result<bool, StoreError> {
        self.update(id, |s| {
            let kept = s.elsewhere.as_mut();
            kept.is_some_and(|k| k.insert(worktree.into(), state.into()).as_deref() != Some(state))
        })
    }

    /// Ends a session and its open descendants. Returns their IDs, innermost first.
    pub fn end(&self, id: &str, reason: EndReason) -> Result<Vec<String>, StoreError> {
        let (t, below) = (now(), format!("{id}."));
        self.with(|db| {
            let tx = db.begin_write()?;
            let ids = {
                let mut sessions = tx.open_table(SESSIONS)?;
                get(&sessions, id)?;
                let mut open: Vec<Session> = all(&sessions)?
                    .into_iter()
                    .filter(|s| s.ended.is_none() && (s.id == id || s.id.starts_with(&below)))
                    .collect();
                open.sort_by_cached_key(|s| (Reverse(s.id.matches('.').count()), order(&s.id)));
                for s in &mut open {
                    // A subagent ends because its parent did, whatever ended the parent.
                    s.end_reason = Some(if s.id == id { reason } else { EndReason::Request });
                    s.ended = Some(t);
                    put(&mut sessions, s)?;
                }
                open.into_iter().map(|s| s.id).collect()
            };
            tx.commit()?;
            Ok(ids)
        })
    }

    /// Open sessions, or all with `all`, parents before their children.
    pub fn sessions(&self, all_too: bool) -> Result<Vec<Session>, StoreError> {
        self.with(|db| {
            let list = all(&db.begin_read()?.open_table(SESSIONS)?)?;
            Ok(list.into_iter().filter(|s| all_too || s.ended.is_none()).collect())
        })
    }
}

#[cfg(test)]
mod tests;
