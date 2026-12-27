//! Where a change meets a symbol that another session changes: in its own lines, or in lines that use it (ADR 18).

use std::collections::{BTreeMap, BTreeSet, HashSet};

use archagent_core::symbols;
use archagent_rules::Graph;
use archagent_snapshot::{Snapshot, line_changes};

use crate::{Engine, Report, Result, facts};

/// The touched files of a report with both texts, and the imports of the changed side.
pub struct Changes {
    graph: Graph,
    before: BTreeMap<String, String>,
    after: BTreeMap<String, String>,
}

impl Engine {
    /// Reads the touched files. The facts of the others are cached since the check.
    #[hotpath::measure]
    pub fn changes(&self, report: &Report) -> Result<Changes> {
        let graph = Graph::build(&self.analyze(&report.after)?);
        let (before, after) =
            (self.texts(&report.before, &report.touched)?, self.texts(&report.after, &report.touched)?);
        Ok(Changes { graph, before, after })
    }

    fn texts(&self, snap: &Snapshot, paths: &BTreeSet<String>) -> Result<BTreeMap<String, String>> {
        let paths: Vec<&str> = paths.iter().map(String::as_str).filter(|p| snap.files.contains_key(*p)).collect();
        let mut out = BTreeMap::new();
        self.repo.contents(snap, &paths, &mut |path, _, text| drop(out.insert(path.into(), text.into())))?;
        Ok(out)
    }
}

impl Changes {
    /// A change falls in the lines of `name`, as `path` was before it. A file added or deleted changes whole.
    pub fn edits(&self, path: &str, name: &str) -> bool {
        match (self.before.get(path), self.after.get(path)) {
            (Some(old), Some(new)) => {
                let spans = symbols::spans(&facts(path, old).symbols, name);
                line_changes(old, new).iter().any(|c| spans.iter().any(|s| c.hits(*s)))
            }
            (old, new) => old.is_some() || new.is_some(),
        }
    }

    /// Both texts of a touched file that was and still is.
    pub fn texts(&self, path: &str) -> Option<(&str, &str)> {
        self.before.get(path).map(String::as_str).zip(self.after.get(path).map(String::as_str))
    }

    /// Touched files that import `path` and have a line that names `name` and that the file did not have before.
    pub fn uses(&self, path: &str, name: &str) -> Vec<&str> {
        let added = |file: &str| {
            let old: HashSet<&str> = self.before.get(file).map(|t| t.lines().collect()).unwrap_or_default();
            self.after.get(file).is_some_and(|t| t.lines().any(|l| !old.contains(l) && symbols::named(l, name)))
        };
        self.graph.importers(path).into_iter().filter(|f| added(f)).collect()
    }
}
