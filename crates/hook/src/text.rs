//! Findings as text, for the agent and for `archagent check run`.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write;

use archagent_core::{Compared, Finding, Status};
use archagent_engine::CheckOutput;

/// A warning that says the same in this many places is one line.
const REPEATED: usize = 3;

pub fn count(n: usize, what: &str) -> String {
    format!("{n} {what}{}", if n == 1 { "" } else { "s" })
}

fn number(v: f64) -> String {
    if v.fract() == 0.0 { format!("{v:.0}") } else { format!("{v:.1}") }
}

/// What is wrong, then the name that `archagent.toml` and `archagent explain` know it by.
pub fn wrong(f: &Finding) -> String {
    match f.own_name().filter(|n| !f.message.contains(&format!("`{n}`"))) {
        Some(name) => format!("{} [{name}]", f.message),
        None => f.message.clone(),
    }
}

pub fn finding(out: &mut String, c: &Compared) {
    let f = &c.finding;
    let _ = writeln!(out, "  {}:{}  {}", f.path, f.line, wrong(f));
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

/// What a warning says, when its place is all that tells it from others. Findings that must pass are always listed.
fn says(c: &Compared) -> Option<(&str, &str, Option<&str>)> {
    let f = &c.finding;
    let plain = f.metric.is_none() && f.related.is_empty() && c.accepted.is_empty();
    (plain && c.is_regression() && !c.fails()).then_some((&f.module, &f.message, f.fix.as_deref()))
}

/// Writes each finding, but a repeated warning as one line unless `verbose`. Returns whether any was shortened.
pub fn findings<'a>(out: &mut String, found: impl IntoIterator<Item = &'a Compared>, verbose: bool) -> bool {
    let found: Vec<&Compared> = found.into_iter().collect();
    let mut places: BTreeMap<_, Vec<&Compared>> = BTreeMap::new();
    for c in found.iter().filter(|_| !verbose) {
        if let Some(said) = says(c) {
            places.entry(said).or_default().push(c);
        }
    }
    places.retain(|_, all| all.len() >= REPEATED);
    let shortened = !places.is_empty();
    for c in found {
        let Some(said) = says(c).filter(|s| places.contains_key(s)) else {
            finding(out, c);
            continue;
        };
        // The first place writes the line for all; the later ones find an empty list.
        let all = places.insert(said, vec![]).unwrap_or_default();
        if let Some(first) = all.first().map(|c| &c.finding) {
            let files: BTreeSet<&str> = all.iter().map(|c| c.finding.path.as_str()).collect();
            let fix = first.fix.as_deref().map(|f| format!(". fix: {f}")).unwrap_or_default();
            let (n, files) = (all.len(), count(files.len(), "file"));
            let _ = writeln!(out, "  {n} times in {files}, first {}:{}  {}{fix}", first.path, first.line, wrong(first));
        }
    }
    shortened
}

pub fn check(report: &CheckOutput, range: &[String], verbose: bool) -> String {
    let command = range.iter().fold(String::from("archagent check run"), |c, r| c + " " + r);
    let mut shortened = false;
    let sel = &report.selection;
    let mut out = format!("archagent check: {} → {}\n", report.original, report.changed);
    for g in &sel.groups {
        let _ = writeln!(out, "\n{} {} {} ({})", g.level.as_str(), g.module, g.status.as_str(), g.findings.len());
        shortened |= findings(&mut out, &g.findings, verbose);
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
        let _ = write!(out, " {} more groups: {command} --page {}", sel.remaining, sel.page + 1);
    }
    out.push('\n');
    if shortened {
        let _ = writeln!(out, "Repeated warnings are one line each. All places: {command} --budget 0 --verbose");
    }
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
