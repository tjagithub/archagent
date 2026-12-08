//! Who the calling agent is, and whether its process still runs (after jouet's `claim::agent`).

use std::collections::HashMap;
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Agent {
    /// `<harness>:<its session ID>`, the client key of the agent's top-level session.
    pub client: String,
    pub harness: String,
    pub pid: Option<u32>,
    pub pid_start: Option<String>,
}

impl Agent {
    /// The agent from its harness's environment: Claude Code or Codex.
    pub fn from_env() -> Option<Self> {
        let var = |k: &str| std::env::var(k).ok().filter(|v| !v.is_empty());
        let (id, harness, pid) = if let Some(id) = var("CLAUDE_CODE_SESSION_ID") {
            (id, "claude", var("CLAUDE_PID").and_then(|p| p.parse().ok()))
        } else {
            (var("CODEX_THREAD_ID")?, "codex", ancestor("codex"))
        };
        let pid_start = pid.and_then(start_time);
        Some(Self { client: format!("{harness}:{id}"), harness: harness.into(), pid, pid_start })
    }
}

/// When the process started, or none if it is gone or a zombie.
pub fn start_time(pid: u32) -> Option<String> {
    start_times(&[pid]).remove(&pid)
}

/// Start times of the processes that still run, in one call.
#[cfg(target_os = "linux")]
pub fn start_times(pids: &[u32]) -> HashMap<u32, String> {
    let one = |pid: u32| {
        let stat = std::fs::read_to_string(format!("/proc/{pid}/stat")).ok()?;
        let fields: Vec<&str> = stat.rsplit_once(')')?.1.split_whitespace().collect();
        (fields.first() != Some(&"Z")).then(|| fields.get(19).map(|s| (*s).to_string()))?
    };
    pids.iter().filter_map(|&p| Some((p, one(p)?))).collect()
}

#[cfg(not(target_os = "linux"))]
pub fn start_times(pids: &[u32]) -> HashMap<u32, String> {
    if pids.is_empty() {
        return HashMap::new();
    }
    let list = pids.iter().map(u32::to_string).collect::<Vec<_>>().join(",");
    let Some(out) = ps(&["-o", "pid=,stat=,lstart=", "-p", &list]) else { return HashMap::new() };
    out.lines()
        .filter_map(|line| {
            let mut words = line.split_whitespace();
            let (pid, stat) = (words.next()?.parse().ok()?, words.next()?);
            (!stat.starts_with('Z')).then(|| (pid, words.collect::<Vec<_>>().join(" ")))
        })
        .collect()
}

fn ps(args: &[&str]) -> Option<String> {
    let out = Command::new("ps").args(args).stdin(Stdio::null()).stderr(Stdio::null()).output().ok()?;
    String::from_utf8(out.stdout).ok()
}

/// The nearest ancestor process with this command name.
fn ancestor(name: &str) -> Option<u32> {
    let mut pid = std::process::id();
    for _ in 0..16 {
        let out = ps(&["-o", "ppid=,comm=", "-p", &pid.to_string()])?;
        let (ppid, _) = out.trim().split_once(char::is_whitespace)?;
        pid = ppid.parse().ok().filter(|&p| p > 1)?;
        let comm = ps(&["-o", "comm=", "-p", &pid.to_string()])?;
        if std::path::Path::new(comm.trim()).file_name().is_some_and(|f| f == name) {
            return Some(pid);
        }
    }
    None
}

/// The daemon's count of live agents; see `liveness`.
#[derive(Default)]
pub(crate) struct Agents {
    live: AtomicUsize,
    /// Some agent was live once; when none is left, the daemon stops after `linger`.
    seen: AtomicBool,
}

impl Agents {
    pub fn live(&self) -> usize {
        self.live.load(Ordering::SeqCst)
    }

    pub fn seen(&self) -> bool {
        self.seen.load(Ordering::SeqCst)
    }

    /// A session was registered with a process; the next sweep corrects the count.
    pub fn set(&self, live: usize) {
        if live > 0 {
            self.seen.store(true, Ordering::SeqCst);
        }
        self.live.store(live, Ordering::SeqCst);
    }

    pub fn note(&self) {
        self.live.fetch_max(1, Ordering::SeqCst);
        self.seen.store(true, Ordering::SeqCst);
    }
}
