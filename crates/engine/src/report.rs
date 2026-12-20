//! What a check found: the compared findings, the files of both sides, and the page that is delivered.

use std::collections::BTreeSet;

use archagent_core::Compared;
use archagent_core::delivery::{self, Extent, Selection};
use archagent_rules::Notice;
use archagent_snapshot::{Snapshot, blob_id};
use serde::{Deserialize, Serialize};

/// One comparison of two snapshots.
#[derive(Debug, Clone)]
pub struct Report {
    pub original: String,
    pub changed: String,
    pub compared: Vec<Compared>,
    /// Paths whose content differs between the two snapshots.
    pub touched: BTreeSet<String>,
    /// The files of the original side.
    pub before: Snapshot,
    /// The files of the changed side.
    pub after: Snapshot,
    /// The changed side is this worktree, its index or its HEAD, not a revision named by the caller.
    pub current: bool,
    pub notices: Vec<Notice>,
}

pub struct Prepared {
    pub report: Report,
    pub extent: Extent,
    pub budget: usize,
}

/// What `check run` prints and `check.run` returns.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CheckOutput {
    pub original: String,
    pub changed: String,
    pub extent: Extent,
    pub selection: Selection,
    /// How many files the rules read differ between the two sides.
    #[serde(default)]
    pub files: usize,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub notices: Vec<Notice>,
    /// `findings next`: keys sent before that changed since.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub redelivered: Vec<String>,
    /// `findings next` at the end of a turn: the files are those of the turn before.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub repeat: bool,
    /// `findings next`: new or worse findings that are still open and were sent before.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub open: Vec<Compared>,
}

impl CheckOutput {
    /// The findings on this page that must pass.
    pub fn failing(&self) -> usize {
        self.selection.groups.iter().flat_map(|g| &g.findings).filter(|c| c.fails()).count()
    }
}

impl Report {
    pub fn select(&self, extent: Extent, budget: usize, page: usize) -> Selection {
        delivery::select(&self.compared, extent, &self.touched, budget, page)
    }

    pub fn output(&self, extent: Extent, budget: usize, page: usize) -> CheckOutput {
        CheckOutput {
            original: self.original.clone(),
            changed: self.changed.clone(),
            extent,
            selection: self.select(extent, budget, page),
            files: self.touched.len(),
            notices: self.notices.clone(),
            redelivered: vec![],
            repeat: false,
            open: vec![],
        }
    }

    /// A hash of the changed files and their content.
    pub fn work(&self) -> String {
        let blob = |p: &String| self.after.files.get(p).map_or("-", |f| f.blob.as_str());
        let files: Vec<String> = self.touched.iter().map(|p| format!("{p} {}", blob(p))).collect();
        blob_id(files.join("\n").as_bytes())
    }
}
