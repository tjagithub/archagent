use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use crate::finding::{Compared, Status};
use crate::level::Level;

/// How much of a view an agent sees.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Extent {
    /// Findings the change introduced or made worse.
    #[default]
    Change,
    /// `Change`, plus pre-existing findings in touched files.
    Touched,
    /// Every current finding.
    Global,
}

/// Findings of one module and status, delivered as one item. Its JSON form is in `wire.rs`.
#[derive(Debug, Clone)]
pub struct Group {
    pub module: String,
    pub level: Level,
    pub status: Status,
    pub findings: Vec<Compared>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Summary {
    pub new: usize,
    pub worsened: usize,
    pub unchanged: usize,
    pub improved: usize,
    pub resolved: usize,
    /// New or worse findings that were accepted; they are also counted above.
    #[serde(default)]
    pub accepted: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Selection {
    pub groups: Vec<Group>,
    /// Groups left after this page.
    pub remaining: usize,
    pub page: usize,
    pub summary: Summary,
    pub fails: bool,
}

fn in_extent(c: &Compared, extent: Extent, touched: &BTreeSet<String>) -> bool {
    match (extent, c.status) {
        (_, Status::New | Status::Worsened) => true,
        (Extent::Change, _) | (_, Status::Resolved) => false,
        (Extent::Touched, _) => touched.contains(&c.finding.path),
        (Extent::Global, _) => true,
    }
}

/// Ranks, groups and pages the findings an agent should see. `budget` 0 means no limit.
pub fn select(
    compared: &[Compared],
    extent: Extent,
    touched: &BTreeSet<String>,
    budget: usize,
    page: usize,
) -> Selection {
    let delivered: Vec<&Compared> = compared.iter().filter(|c| c.finding.level.delivers()).collect();
    let mut summary = Summary::default();
    for c in &delivered {
        *match c.status {
            Status::New => &mut summary.new,
            Status::Worsened => &mut summary.worsened,
            Status::Unchanged => &mut summary.unchanged,
            Status::Improved => &mut summary.improved,
            Status::Resolved => &mut summary.resolved,
        } += 1;
        summary.accepted += usize::from(!c.accepted.is_empty());
    }

    let mut by_group: BTreeMap<(String, Status), Vec<Compared>> = BTreeMap::new();
    for c in delivered.into_iter().filter(|c| in_extent(c, extent, touched)) {
        by_group.entry((c.finding.module.clone(), c.status)).or_default().push(c.clone());
    }
    let mut groups: Vec<Group> = by_group
        .into_iter()
        .map(|((module, status), mut findings)| {
            findings.sort_by(|a, b| (&a.finding.path, a.finding.line).cmp(&(&b.finding.path, b.finding.line)));
            let level = findings.iter().map(|c| c.finding.level).max().unwrap_or(Level::Warn);
            Group { module, level, status, findings }
        })
        .collect();
    groups.sort_by(|a, b| {
        (std::cmp::Reverse(a.level), a.status, &a.findings[0].finding.path).cmp(&(
            std::cmp::Reverse(b.level),
            b.status,
            &b.findings[0].finding.path,
        ))
    });

    let fails = compared.iter().any(Compared::fails);
    let page = page.max(1);
    if budget == 0 {
        return Selection { groups, remaining: 0, page, summary, fails };
    }
    let start = (page - 1).saturating_mul(budget);
    let remaining = groups.len().saturating_sub(start.saturating_add(budget));
    let groups = groups.into_iter().skip(start).take(budget).collect();
    Selection { groups, remaining, page, summary, fails }
}

#[cfg(test)]
mod tests;
