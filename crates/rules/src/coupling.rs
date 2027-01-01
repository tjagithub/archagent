//! Imports between files that different rule files judge (ADR 19). It states the fact: no fix, no verdict.

use std::collections::BTreeSet;

use archagent_core::{Finding, Level, Policy, scope};

use crate::Target;
use crate::graph::Graph;

const MODULE: &str = "coupling";

#[hotpath::measure]
pub fn check(graph: &Graph, policy: &Policy) -> Vec<Finding> {
    let folders = &policy.config.folders;
    let layers = |path: &str| policy.effective("layers", path).level.as_str();
    let mut out = Vec::new();
    for (path, edges) in &graph.imports {
        let eff = policy.effective(MODULE, path);
        if eff.level == Level::Off {
            continue;
        }
        let mut seen = BTreeSet::new();
        for (target, line) in edges {
            let Target::File(to) = target else { continue };
            let theirs = scope::owner(folders, to);
            if theirs == scope::owner(folders, path) || !seen.insert(to) {
                continue;
            }
            // A folder is named for its files; the root's files have no folder to name.
            let on = if theirs.is_empty() { to.clone() } else { format!("{theirs}/") };
            out.push(Finding {
                module: MODULE.into(),
                name: MODULE.into(),
                key: format!("{MODULE}:{path}:{to}"),
                path: path.clone(),
                line: *line,
                symbol: None,
                message: format!(
                    "New coupling: {path} ({}) now depends on {on} ({}), so {on}'s limits propagate to {path}.",
                    layers(path),
                    layers(to)
                ),
                fix: None,
                metric: None,
                related: vec![],
                level: eff.level,
                views: eff.views.clone(),
            });
        }
    }
    out
}
