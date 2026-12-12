//! Messages between clients and the daemon.

mod notice;
mod overview;

use std::path::PathBuf;

use archagent_core::delivery::{Extent, Summary};
use archagent_core::runtime::ViewSettings;
use serde::{Deserialize, Serialize};
use serde_json::Value;

pub use archagent_store::{Claim, Closed, EndReason, Session, View};
pub use notice::{Event, Notice, ViewClosed};
pub use overview::{Change, Open, Overview, Place, Rules};

pub const PARSE_ERROR: i64 = -32700;
pub const METHOD_NOT_FOUND: i64 = -32601;
pub const INVALID_PARAMS: i64 = -32602;
pub const ENGINE_ERROR: i64 = -32000;
/// The work queue stayed full, or there are too many connections. Retry later.
pub const BUSY: i64 = -32001;

/// A request, or a notification when `id` is absent. `"id": null` is a request (JSON-RPC 2.0).
#[derive(Debug, Serialize, Deserialize)]
pub struct Message {
    pub jsonrpc: String,
    #[serde(default, deserialize_with = "present", skip_serializing_if = "Option::is_none")]
    pub id: Option<Value>,
    pub method: String,
    #[serde(default)]
    pub params: Value,
}

fn present<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Option<Value>, D::Error> {
    Value::deserialize(d).map(Some)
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

/// `edit.check`: the text a file would have, judged before it is written. The session then works in that worktree too.
#[derive(Debug, Serialize, Deserialize)]
pub struct EditParams {
    pub dir: PathBuf,
    pub session: Option<String>,
    /// Relative to the worktree root.
    pub path: String,
    pub text: String,
}

/// `hook.claude`: a Claude Code hook event, sent to the daemon of the worktree it concerns. Answers the hook's output.
#[derive(Debug, Serialize, Deserialize)]
pub struct HookParams {
    pub dir: PathBuf,
    pub session: Option<String>,
    pub event: Value,
}

/// `findings.next`: findings go to the view if given, else to the session, whose work began at its first commit.
/// `findings.hidden`: what the rules at that base still report; reads `dir`, `budget` and the recipient.
#[derive(Debug, Default, Serialize, Deserialize)]
pub struct FindingsParams {
    pub dir: PathBuf,
    #[serde(default)]
    pub range: Vec<String>,
    pub extent: Option<Extent>,
    pub budget: Option<usize>,
    pub view: Option<String>,
    pub session: Option<String>,
    /// A turn of the session ends here: the answer tells if the files are those of the turn before.
    #[serde(default)]
    pub turn_end: bool,
}

/// `session.enter`: the session works in the worktree of `dir`.
#[derive(Debug, Serialize, Deserialize)]
pub struct EnterParams {
    pub dir: PathBuf,
    pub session: String,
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
