//! The last check of a worktree against its base.

use std::cmp::Reverse;
use std::collections::BTreeMap;

use archagent_core::Compared;
use archagent_core::delivery::{Extent, Summary};
use archagent_engine::Report;

#[derive(Debug, Clone)]
pub(crate) struct LastCheck {
    /// New or worse, by key.
    pub findings: BTreeMap<String, Compared>,
    pub summary: Summary,
    pub fails: bool,
    /// Source files that differ from the base.
    pub files: usize,
}

impl LastCheck {
    pub fn of(report: &Report) -> Self {
        let sel = report.select(Extent::Change, 0, 1);
        let findings = sel.groups.into_iter().flat_map(|g| g.findings).map(|c| (c.finding.key.clone(), c)).collect();
        Self { findings, summary: sel.summary, fails: sel.fails, files: report.touched.len() }
    }
}

pub(crate) fn severe_first(findings: &mut [Compared]) {
    findings.sort_by(|a, b| {
        let rank = |c: &Compared| (Reverse(c.finding.level), c.finding.path.clone(), c.finding.line);
        rank(a).cmp(&rank(b))
    });
}
