//! One proposed edit, judged before it is written.

use std::sync::Arc;

use archagent_core::Compared;
use archagent_core::finding::compare;
use archagent_rules::gate;
use archagent_snapshot::Spec;

use crate::{Engine, Result, analyze, is_read, is_source};

impl Engine {
    /// Enforced findings of the `GATED` modules that writing `text` to `path` would add to the worktree.
    /// Nothing is written. Findings that are there already do not count, so a file can be fixed in steps.
    #[hotpath::measure]
    pub fn check_edit(&self, path: &str, text: &str) -> Result<Vec<Compared>> {
        if !is_read(path) {
            return Ok(vec![]);
        }
        let snap = self.snapshot(&Spec::Worktree)?;
        if !snap.files.contains_key(path) && !self.repo.ignored(&[path].into())?.is_empty() {
            return Ok(vec![]);
        }
        let mut analysis = self.analyze(&snap)?;
        let before = gate(&analysis, &self.policy)?;
        let side = if is_source(path) { &mut analysis.files } else { &mut analysis.docs };
        side.insert(path.into(), Arc::new(analyze(path, text)));
        let after = gate(&analysis, &self.policy)?;
        Ok(compare(&before, &after).into_iter().filter(Compared::fails).collect())
    }
}
