use std::fmt::Write;

use archagent_core::delivery::Summary;
use archagent_core::runtime::Rollup;
use archagent_daemon::protocol::{EndReason, Event, Notice, Session, Status as DaemonStatus, WorktreeState};
use archagent_engine::{ModuleInfo, Recorded, ViewRow};
pub use archagent_hook::text::check;
use archagent_hook::text::finding;

pub fn checked(c: &archagent_daemon::Checked) -> String {
    let from = c.from.as_deref().unwrap_or("an unknown source");
    match &c.installed {
        Some(to) => format!("archagent: updated from {from} to {to}; each daemon switches at its next call\n"),
        None => format!("archagent is up to date ({from})\n"),
    }
}

pub fn modules(modules: &[ModuleInfo]) -> String {
    let mut out = String::new();
    for m in modules {
        let _ = write!(out, "{:<8} {}", m.level.as_str(), m.name);
        if !m.requires.is_empty() {
            let _ = write!(out, "  requires {}", m.requires.join(", "));
        }
        if let Some(why) = &m.inactive {
            let _ = write!(out, "  (inactive: {why})");
        }
        out.push('\n');
    }
    out
}

pub fn view(path: &str, rows: &[ViewRow]) -> String {
    let mut out = format!("{path}\n");
    for r in rows {
        let _ = write!(out, "  {:<8} {}", r.level.as_str(), r.module);
        if !r.views.is_empty() {
            let _ = write!(out, "  from {}", r.views.join(" > "));
        }
        if !r.params.is_empty() {
            let params: Vec<String> = r.params.iter().map(|(k, v)| format!("{k}={v}")).collect();
            let _ = write!(out, "  {}", params.join(" "));
        }
        out.push('\n');
    }
    out
}

pub(crate) fn summary(s: &Summary) -> String {
    format!("{} new, {} worsened, {} resolved", s.new, s.worsened, s.resolved)
}

fn worktree_line(out: &mut String, w: &WorktreeState) {
    let branch = w.branch.as_deref().unwrap_or("detached");
    let _ = write!(out, "  {} ({branch})", w.root.display());
    match (&w.error, &w.summary) {
        (Some(e), _) => drop(write!(out, "  error: {e}")),
        (None, Some(s)) => drop(write!(out, "  {}{}", summary(s), if w.fails { "  FAIL" } else { "" })),
        (None, None) => out.push_str("  not checked yet"),
    }
    out.push('\n');
}

pub fn worktrees(list: &[WorktreeState]) -> String {
    let mut out = String::new();
    list.iter().for_each(|w| worktree_line(&mut out, w));
    out
}

pub fn recorded_one(r: &Recorded) -> String {
    format!("recorded {} findings on {} (build {}, policy {})\n", r.findings.len(), short(&r.commit), r.tool, r.policy)
}

pub fn recorded(sets: &[Recorded], rev: &str) -> String {
    if sets.is_empty() {
        return format!("nothing recorded on {rev}\n");
    }
    let mut out = String::new();
    for r in sets {
        let reuse = if r.current { "reused by checks" } else { "another build or policy" };
        let (c, n) = (short(&r.commit), r.findings.len());
        let _ = writeln!(out, "{c}: {n} findings, build {}, policy {} ({reuse})", r.tool, r.policy);
        let mut modules = std::collections::BTreeMap::<&str, usize>::new();
        r.findings.iter().for_each(|f| *modules.entry(f.module.as_str()).or_default() += 1);
        for (m, n) in modules {
            let _ = writeln!(out, "  {m}: {n}");
        }
    }
    out
}

fn short(sha: &str) -> &str {
    &sha[..sha.len().min(10)]
}

pub fn status(s: &DaemonStatus) -> String {
    let mut out = format!(
        "daemon pid {} build {}, up {}s, idle {}s, {} subscribers, {} connections\n\
         workers {} (limit {} at load {:.1}, {} memory free): {} running, {} queued of {}\n\
         machine permits: {} of {} held\nsocket {}\nworktrees:\n",
        s.pid,
        s.build,
        s.uptime_secs,
        s.idle_secs,
        s.subscribers,
        s.connections,
        s.workers,
        s.limit,
        s.load,
        s.mem_free_pct.map_or("unknown".to_string(), |p| format!("{p}%")),
        s.running,
        s.queued,
        s.queue_capacity,
        s.permits_held,
        s.permits,
        s.socket.display()
    );
    s.worktrees.iter().for_each(|w| worktree_line(&mut out, w));
    out
}

pub fn notice(n: &Notice) -> String {
    match n {
        Notice::FindingsChanged(e) => event(e),
        Notice::ViewClosed(v) => {
            let rollup = v.view.rollup.as_ref().map(rollup).unwrap_or_default();
            let mut out = format!("#{} {}: view {} closed: {rollup}\n", v.seq, v.view.worktree.display(), v.view.id);
            if v.missed > 0 {
                let _ = writeln!(out, "! {} earlier events missed: archagent check run", v.missed);
            }
            out
        }
    }
}

pub(crate) fn rollup(r: &Rollup) -> String {
    if let Some(e) = &r.error {
        return format!("not checked: {e}");
    }
    let modules: Vec<String> = r.modules.iter().map(|(m, n)| format!("{m} {n}")).collect();
    let fails = if r.fails { ", fails" } else { "" };
    let by = if modules.is_empty() { String::new() } else { format!(" ({})", modules.join(", ")) };
    format!("{}{fails}{by}", summary(&r.summary))
}

fn event(e: &Event) -> String {
    let branch = e.branch.as_deref().unwrap_or("detached");
    let fail = if e.fails { "  FAIL" } else { "" };
    let mut out = format!("#{} {} ({branch}): {}{fail}\n", e.seq, e.worktree.display(), summary(&e.summary));
    for c in &e.appeared {
        let _ = writeln!(out, "+ {} {}", c.finding.level.as_str(), c.finding.module);
        finding(&mut out, c);
    }
    if e.more > 0 {
        let _ = writeln!(out, "+ {} more: archagent check run", e.more);
    }
    if e.missed > 0 {
        let _ = writeln!(out, "! {} earlier events missed: archagent check run", e.missed);
    }
    for c in &e.cleared {
        let _ = writeln!(out, "- {} {}:{} cleared", c.finding.module, c.finding.path, c.finding.line);
    }
    out
}

fn session_line(s: &Session) -> String {
    let label = s.label.as_deref().map(|l| format!("  {l}")).unwrap_or_default();
    let agent = match (&s.harness, s.pid) {
        (Some(h), Some(pid)) => format!("  {h} pid {pid}"),
        (None, Some(pid)) => format!("  pid {pid}"),
        (h, None) => h.as_deref().map(|h| format!("  {h}")).unwrap_or_default(),
    };
    let ended = match (s.ended, s.end_reason) {
        (None, _) => "",
        (Some(_), Some(EndReason::ProcessExited)) => "  (ended: process exited)",
        (Some(_), _) => "  (ended)",
    };
    format!("{}  {}{agent}{label}{ended}", s.id, s.worktree.display())
}

pub fn sessions(list: &[Session]) -> String {
    if list.is_empty() {
        return "no sessions\n".into();
    }
    list.iter().map(|s| session_line(s) + "\n").collect()
}

/// Children under their parent; a session whose parent is not listed starts a tree.
pub fn session_tree(list: &[Session]) -> String {
    fn walk(out: &mut String, list: &[Session], s: &Session, depth: usize) {
        let _ = writeln!(out, "{}{}", "  ".repeat(depth), session_line(s));
        for c in list.iter().filter(|c| c.parent.as_deref() == Some(s.id.as_str())) {
            walk(out, list, c, depth + 1);
        }
    }
    let mut out = String::new();
    let listed = |id: &Option<String>| id.as_ref().is_some_and(|p| list.iter().any(|s| &s.id == p));
    for root in list.iter().filter(|s| !listed(&s.parent)) {
        walk(&mut out, list, root, 0);
    }
    if out.is_empty() { "no sessions\n".into() } else { out }
}
