use std::fmt::Write;

use archagent_core::delivery::Selection;
use archagent_core::{Compared, Status};
use archagent_engine::{ModuleInfo, Report};
use serde_json::Value;

fn number(v: f64) -> String {
    if v.fract() == 0.0 { format!("{v:.0}") } else { format!("{v:.1}") }
}

fn finding(out: &mut String, c: &Compared) {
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
    if !f.views.is_empty() {
        let _ = writeln!(out, "    views: {}", f.views.join(" > "));
    }
}

pub fn check(report: &Report, sel: &Selection, range: &[String]) -> String {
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
    out.push_str(if sel.fails { "FAIL: an enforced rule is new or worse\n" } else { "ok\n" });
    out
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

pub fn view(path: &str, rows: &[Value]) -> String {
    let mut out = format!("{path}\n");
    for r in rows {
        let views: Vec<&str> = r["views"].as_array().into_iter().flatten().filter_map(Value::as_str).collect();
        let _ = write!(out, "  {:<8} {}", r["level"].as_str().unwrap_or("?"), r["module"].as_str().unwrap_or("?"));
        if !views.is_empty() {
            let _ = write!(out, "  from {}", views.join(" > "));
        }
        if let Some(p) = r["params"].as_object().filter(|p| !p.is_empty()) {
            let _ = write!(out, "  {}", Value::Object(p.clone()));
        }
        out.push('\n');
    }
    out
}
