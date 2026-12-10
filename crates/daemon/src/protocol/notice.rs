//! Notifications the daemon pushes to `events watch` subscribers.

use std::path::PathBuf;

use archagent_core::Compared;
use archagent_core::delivery::Summary;
use archagent_store::View;
use serde::{Deserialize, Serialize};

/// A pushed notification. On the wire `method` names the variant and `params` holds it.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "method", content = "params")]
pub enum Notice {
    #[serde(rename = "findings.changed")]
    FindingsChanged(Event),
    #[serde(rename = "view.closed")]
    ViewClosed(Box<ViewClosed>),
}

impl Notice {
    pub fn seq(&self) -> u64 {
        match self {
            Notice::FindingsChanged(e) => e.seq,
            Notice::ViewClosed(v) => v.seq,
        }
    }

    pub(crate) fn numbered(mut self, seq: u64, missed: u64) -> Self {
        let (s, m) = match &mut self {
            Notice::FindingsChanged(e) => (&mut e.seq, &mut e.missed),
            Notice::ViewClosed(v) => (&mut v.seq, &mut v.missed),
        };
        (*s, *m) = (seq, *m + missed);
        self
    }

    pub fn worktree(&self) -> &std::path::Path {
        match self {
            Notice::FindingsChanged(e) => &e.worktree,
            Notice::ViewClosed(v) => &v.view.worktree,
        }
    }
}

/// Pushed as `view.closed` when a view closes, by `view close` or with its session.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ViewClosed {
    #[serde(default)]
    pub seq: u64,
    #[serde(default)]
    pub missed: u64,
    pub view: View,
}

/// Pushed as `findings.changed` when the findings of a worktree change.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Event {
    /// Its number in the daemon's event log, for `events watch --since`; 0 when it could not be logged.
    #[serde(default)]
    pub seq: u64,
    pub worktree: PathBuf,
    pub branch: Option<String>,
    /// New or worse findings that were not there at the previous check, most severe first.
    #[serde(default)]
    pub appeared: Vec<Compared>,
    /// Findings of the previous check that are gone.
    #[serde(default)]
    pub cleared: Vec<Compared>,
    /// Appeared findings left out by the budget.
    pub more: usize,
    /// Earlier events this subscriber did not get: it read too slowly, or they left the log before a replay.
    #[serde(default)]
    pub missed: u64,
    pub summary: Summary,
    pub fails: bool,
}
