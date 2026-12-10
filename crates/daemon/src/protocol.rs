//! Messages between clients and the daemon.

use std::path::PathBuf;

use archagent_core::Compared;
use archagent_core::delivery::{Extent, Summary};
use archagent_core::runtime::ViewSettings;
use serde::{Deserialize, Serialize};
use serde_json::Value;

pub use archagent_store::{Claim, Closed, EndReason, Session, View};

pub const PARSE_ERROR: i64 = -32700;
pub const METHOD_NOT_FOUND: i64 = -32601;
pub const INVALID_PARAMS: i64 = -32602;
pub const ENGINE_ERROR: i64 = -32000;
/// The work queue stayed full, or there are too many connections. Retry later.
pub const BUSY: i64 = -32001;

/// A request, or a notification when `id` is absent.
#[derive(Debug, Serialize, Deserialize)]
pub struct Message {
    pub jsonrpc: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<Value>,
    pub method: String,
    #[serde(default)]
    pub params: Value,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct Response {
    pub jsonrpc: String,
    pub id: Value,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub result: Option<Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<RpcError>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RpcError {
    pub code: i64,
    pub message: String,
}

fn first_page() -> usize {
    1
}

#[derive(Debug, Serialize, Deserialize)]
pub struct CheckParams {
    pub dir: PathBuf,
    #[serde(default)]
    pub range: Vec<String>,
    /// Default: the view's, then `change`.
    #[serde(default)]
    pub extent: Option<Extent>,
    pub budget: Option<usize>,
    #[serde(default = "first_page")]
    pub page: usize,
    /// Finding keys accepted for this check.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub accept: Vec<String>,
    /// A runtime view to check through; the check runs in the view's worktree.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub view: Option<String>,
    /// The caller, for notices on files that other sessions claim. Default: the view's session.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub session: Option<String>,
}

/// `findings.next`: findings go to the view if given, else to the session.
#[derive(Debug, Default, Serialize, Deserialize)]
pub struct FindingsParams {
    pub dir: PathBuf,
    #[serde(default)]
    pub range: Vec<String>,
    pub extent: Option<Extent>,
    pub budget: Option<usize>,
    pub view: Option<String>,
    pub session: Option<String>,
}

/// `findings.ack` and `findings.defer`.
#[derive(Debug, Default, Serialize, Deserialize)]
pub struct MarkParams {
    pub keys: Vec<String>,
    pub view: Option<String>,
    pub session: Option<String>,
    pub reason: Option<String>,
}

#[derive(Debug, Default, Serialize, Deserialize)]
pub struct ClaimParams {
    pub dir: PathBuf,
    pub session: Option<String>,
    pub scope: String,
    pub reason: Option<String>,
    /// Claim even when another session's claim overlaps.
    #[serde(default)]
    pub force: bool,
}

#[derive(Debug, Default, Serialize, Deserialize)]
pub struct IdsParams {
    pub ids: Vec<String>,
}

/// Another session's live claim that shares files with the requested scope.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Conflict {
    pub claim: Claim,
    pub files: Vec<String>,
}

/// `claim` is none when a conflict stopped it.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Claimed {
    pub claim: Option<Claim>,
    /// Files the scope covers now.
    pub files: usize,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub conflicts: Vec<Conflict>,
}

#[derive(Debug, Default, Serialize, Deserialize)]
pub struct ViewOpenParams {
    /// A directory inside the view's worktree.
    pub dir: PathBuf,
    pub parent: Option<String>,
    /// Default: the parent view's session.
    pub session: Option<String>,
    #[serde(flatten)]
    pub settings: ViewSettings,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct ViewIdParams {
    pub id: String,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct DirParams {
    pub dir: PathBuf,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct ViewParams {
    pub dir: PathBuf,
    pub path: String,
}

#[derive(Debug, Default, Serialize, Deserialize)]
pub struct RegisterParams {
    /// A directory inside the session's worktree.
    pub dir: PathBuf,
    pub parent: Option<String>,
    /// A stable key from the agent; registering it again returns the same session.
    pub client: Option<String>,
    pub label: Option<String>,
    pub harness: Option<String>,
    /// The agent process; the session ends when it exits. The daemon finds its start time if none is given.
    pub pid: Option<u32>,
    pub pid_start: Option<String>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct SessionParams {
    pub id: String,
}

#[derive(Debug, Default, Serialize, Deserialize)]
pub struct ListParams {
    /// Ended sessions or closed views too.
    #[serde(default)]
    pub all: bool,
}

#[derive(Debug, Default, Serialize, Deserialize)]
pub struct WatchParams {
    /// Only events of the worktree that contains this directory.
    pub dir: Option<PathBuf>,
    /// Findings per event. Default: the config budget.
    pub budget: Option<usize>,
    /// First replay the logged events after this sequence number, then go on live.
    #[serde(default)]
    pub since: Option<u64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WorktreeState {
    pub root: PathBuf,
    pub branch: Option<String>,
    pub head: Option<String>,
    /// Base → worktree, change extent. Absent until the first check ends.
    pub summary: Option<Summary>,
    pub fails: bool,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Status {
    pub pid: u32,
    pub build: String,
    pub common_dir: PathBuf,
    pub socket: PathBuf,
    pub uptime_secs: u64,
    pub idle_secs: u64,
    pub subscribers: usize,
    pub connections: usize,
    pub workers: usize,
    /// Checks running and waiting, and the most that may wait.
    pub running: usize,
    pub queued: usize,
    pub queue_capacity: usize,
    /// Checks that may run at once now, from the machine's load and free memory.
    #[serde(default)]
    pub limit: usize,
    #[serde(default)]
    pub load: f64,
    #[serde(default)]
    pub mem_free_pct: Option<u8>,
    /// Machine-wide check slots, shared by all daemons and `--no-daemon` runs, and how many are held.
    #[serde(default)]
    pub permits: usize,
    #[serde(default)]
    pub permits_held: usize,
    pub worktrees: Vec<WorktreeState>,
}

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
