//! Findings as text, for the agent and for `archagent check run`.

use std::fmt::Write;

use archagent_core::{Compared, Status};
use archagent_engine::CheckOutput;

pub fn count(n: usize, what: &str) -> String {
    format!("{n} {what}{}", if n == 1 { "" } else { "s" })
}

fn number(v: f64) -> String {
    if v.fract() == 0.0 { format!("{v:.0}") } else { format!("{v:.1}") }
}

pub fn finding(out: &mut String, c: &Compared) {
    let f = &c.finding;
    let _ = writeln!(out, "  {}:{}  {}", f.path, f.line, f.message);
    if let Some(m) = &f.metric {
        let value = match (c.status, c.before) {
            (Status::Resolved, Some(b)) => format!("{} → gone", number(b)),
            (_, Some(b)) => format!("{} → {}", number(b), number(m.value)),
            (_, None) => number(m.value),
        };
        let _ = writeln!(out, "    {}: {value} (budget {})", m.name, number(m.budget));
    }
    for r in &f.related {
        let note = r.note.as_deref().map(|n| format!(" ({n})")).unwrap_or_default();
        let _ = writeln!(out, "    see {}:{}{note}", r.path, r.line);
    }
    if let Some(fix) = &f.fix {
        let _ = writeln!(out, "    fix: {fix}");
    }
    if !c.accepted.is_empty() {
        let _ = writeln!(out, "    accepted: {}", c.accepted.join(", "));
    } else if c.is_regression() {
        let _ = writeln!(out, "    key: {}", f.key);
    }
    if !f.views.is_empty() {
        let _ = writeln!(out, "    views: {}", f.views.join(" > "));
    }
}

pub fn check(report: &CheckOutput, range: &[String]) -> String {
    let sel = &report.selection;
    let mut out = format!("archagent check: {} → {}\n", report.original, report.changed);
    for g in &sel.groups {
        let _ = writeln!(out, "\n{} {} {} ({})", g.level.as_str(), g.module, g.status.as_str(), g.findings.len());
        for c in &g.findings {
            finding(&mut out, c);
        }
    }
    let s = &sel.summary;
    let _ = write!(
        out,
        "\n{} new, {} worsened, {} improved, {} resolved, {} unchanged.",
        s.new, s.worsened, s.improved, s.resolved, s.unchanged
    );
    if s.accepted > 0 {
        let _ = write!(out, " {} accepted.", s.accepted);
    }
    if sel.remaining > 0 {
        let mut next = String::from("archagent check run");
        for r in range {
            let _ = write!(next, " {r}");
        }
        let _ = write!(out, " {} more groups: {next} --page {}", sel.remaining, sel.page + 1);
    }
    out.push('\n');
    for n in &report.notices {
        let _ = writeln!(out, "notice: {}: {}", n.module, n.message);
    }
    let shown = sel.groups.iter().flat_map(|g| &g.findings).any(Compared::fails);
    out.push_str(match (sel.fails, shown) {
        (true, true) => "FAIL: an enforced rule is new or worse\n",
        (true, false) => "FAIL: an enforced rule is new or worse, but not shown here: archagent check run --budget 0\n",
        (false, _) if s.new + s.worsened > s.accepted => "ok: only warnings are new or worse\n",
        (false, _) => "ok\n",
    });
    out
}

#[cfg(test)]
mod tests;
