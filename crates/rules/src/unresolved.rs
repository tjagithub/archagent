//! Imports of files that do not exist. Rust is left to its compiler.

use std::iter::successors;

use archagent_core::{Finding, Level, Policy};

use crate::graph::Graph;
use crate::specifier::join;
use crate::{Analysis, Target};

#[cfg(test)]
mod tests;

const MODULE: &str = "unresolved";

/// The missing path of an `unresolved` finding.
pub fn missing_target(f: &Finding) -> Option<&str> {
    f.key.strip_prefix(MODULE)?.strip_prefix(':')?.strip_prefix(f.path.as_str())?.strip_prefix(':')
}

/// Whether `target` is something the language adapters do not read: a data file, a declaration file, a directory
/// with its own manifest, or a path inside a submodule or a linked directory.
fn exists(target: &str, a: &Analysis) -> bool {
    let other = |p: &str| a.others.contains(p);
    let stem = [".js", ".jsx", ".mjs", ".cjs"].iter().find_map(|e| target.strip_suffix(e)).unwrap_or(target);
    successors(Some(target), |p| p.rsplit_once('/').map(|(d, _)| d)).any(other)
        || [".d.ts", ".d.mts", ".d.cts"].iter().any(|e| other(&format!("{stem}{e}")))
        || [".ts", ".json"].iter().any(|e| other(&format!("{target}{e}")))
        || other(&join(target, "index.d.ts"))
        || a.files.contains_key(&join(target, "package.json"))
}

#[hotpath::measure]
pub fn check(graph: &Graph, analysis: &Analysis, policy: &Policy) -> Vec<Finding> {
    let mut out = Vec::new();
    for (path, edges) in graph.imports.iter().filter(|(p, _)| !p.ends_with(".rs")) {
        for (target, line) in edges {
            let (Target::Missing(to) | Target::File(to)) = target else { continue };
            // SvelteKit makes `./$types` for the type checker only.
            if analysis.files.contains_key(to) || exists(to, analysis) || to.ends_with("/$types") {
                continue;
            }
            let eff = policy.effective(MODULE, path);
            if eff.level == Level::Off {
                break;
            }
            out.push(Finding {
                module: MODULE.into(),
                name: MODULE.into(),
                key: format!("{MODULE}:{path}:{to}"),
                path: path.clone(),
                line: *line,
                symbol: None,
                message: format!("{path} imports {to}, which does not exist"),
                fix: Some("Correct the path, or add the file.".into()),
                metric: None,
                related: vec![],
                level: eff.level,
                views: eff.views,
            });
        }
    }
    out
}
