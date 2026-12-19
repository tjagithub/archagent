//! Recorded findings: the set one build found at a commit under one policy, in a git note (ADR 16).
//! Every line names its build and policy, so notes merged with `cat_sort_uniq` stay readable.

use std::collections::{BTreeMap, BTreeSet};
use std::time::UNIX_EPOCH;

use archagent_core::Finding;
use archagent_rules::evaluate;
use archagent_snapshot::Spec;
use serde::{Deserialize, Serialize};

use crate::{Engine, EngineError, Result};

#[cfg(test)]
mod tests;

const SCHEMA: u32 = 1;

#[derive(Serialize, Deserialize)]
struct Line {
    v: u32,
    tool: String,
    policy: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    count: Option<usize>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    finding: Option<Finding>,
}

/// One recorded set. `current` when this build under this policy computes the same findings.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Recorded {
    pub commit: String,
    pub tool: String,
    pub policy: String,
    pub current: bool,
    pub findings: Vec<Finding>,
}

/// This build: its version, plus the binary's time in a debug build, whose rules change without a new version.
pub fn tool_id() -> String {
    let version = env!("CARGO_PKG_VERSION");
    if !cfg!(debug_assertions) {
        return version.into();
    }
    let modified = std::env::current_exe()
        .and_then(|e| e.metadata())
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map_or(0, |d| d.as_secs());
    format!("{version}-dev+{modified}")
}

/// FNV-1a of the policy file, so a set recorded under another policy is never reused.
pub(crate) fn policy_id(text: &[u8]) -> String {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in text {
        h = (h ^ u64::from(*b)).wrapping_mul(0x0100_0000_01b3);
    }
    format!("{h:016x}")
}

type Set = (String, String, Vec<Finding>);

/// The complete sets in a note: a set's count line must match its findings. Other lines are skipped.
fn parse(note: &str) -> Vec<Set> {
    let mut sets: BTreeMap<(String, String), (Option<usize>, Vec<Finding>)> = BTreeMap::new();
    for line in note.lines().filter_map(|l| serde_json::from_str::<Line>(l).ok()).filter(|l| l.v == SCHEMA) {
        let set = sets.entry((line.tool, line.policy)).or_default();
        set.0 = line.count.or(set.0);
        set.1.extend(line.finding);
    }
    sets.into_iter().filter(|(_, (n, f))| *n == Some(f.len())).map(|((t, p), (_, f))| (t, p, f)).collect()
}

/// `existing` with this build's set under this policy replaced. Sorted, as `cat_sort_uniq` leaves it.
fn render(existing: &str, tool: &str, policy: &str, findings: &[Finding]) -> String {
    let ours = |l: &str| serde_json::from_str::<Line>(l).is_ok_and(|p| p.tool == tool && p.policy == policy);
    let mut lines: Vec<String> = existing.lines().filter(|l| !l.is_empty() && !ours(l)).map(String::from).collect();
    let line = |count, finding| {
        let l = Line { v: SCHEMA, tool: tool.into(), policy: policy.into(), count, finding };
        serde_json::to_string(&l).expect("a finding serializes")
    };
    lines.push(line(Some(findings.len()), None));
    lines.extend(findings.iter().map(|f| line(None, Some(f.clone()))));
    lines.sort();
    lines.dedup();
    lines.join("\n") + "\n"
}

impl Engine {
    /// Evaluates commit `rev` and records its findings in the commit's note. Imports of files that git ignores are
    /// recorded too, and dropped by each reader: the ignore rules of the worktree can change later.
    pub fn record(&self, rev: &str) -> Result<Recorded> {
        let spec = Spec::Rev(rev.into());
        let commit = self.commit(&spec)?;
        let mut findings = evaluate(&self.analyze(&self.snapshot(&spec)?)?, &self.policy)?.findings;
        let mut keys = BTreeSet::new();
        findings.retain(|f| keys.insert(f.key.clone()));
        let tool = tool_id();
        let text = render(&self.repo.note(&commit).unwrap_or_default(), &tool, &self.policy_id, &findings);
        self.repo.set_note(&commit, &text)?;
        self.drop_generated(&mut findings)?;
        Ok(Recorded { commit, tool, policy: self.policy_id.clone(), current: true, findings })
    }

    /// Every complete set recorded on commit `rev`.
    pub fn recorded(&self, rev: &str) -> Result<Vec<Recorded>> {
        let commit = self.commit(&Spec::Rev(rev.into()))?;
        let tool = tool_id();
        let sets = parse(&self.repo.note(&commit).unwrap_or_default());
        let set = |(t, p, mut findings): Set| {
            let current = t == tool && p == self.policy_id;
            self.drop_generated(&mut findings)?;
            Ok(Recorded { commit: commit.clone(), tool: t, policy: p, current, findings })
        };
        sets.into_iter().map(set).collect()
    }

    /// The findings this build recorded on `commit` under this policy.
    #[hotpath::measure]
    pub(crate) fn reuse(&self, commit: &str) -> Option<Vec<Finding>> {
        let tool = tool_id();
        parse(&self.repo.note(commit)?).into_iter().find(|(t, p, _)| *t == tool && *p == self.policy_id).map(|s| s.2)
    }

    fn commit(&self, spec: &Spec) -> Result<String> {
        self.repo.commit_of(spec)?.ok_or_else(|| EngineError::Range(format!("{} names no commit", spec.name())))
    }
}
