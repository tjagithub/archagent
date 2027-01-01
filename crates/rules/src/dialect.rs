//! `markdown:dialect`: syntax that the file's renderer does not show (ADR 17).

use std::collections::BTreeMap;

use archagent_core::dialect::{Rendering, find};
use archagent_core::{Finding, Policy};

use crate::Analysis;

const MODULE: &str = "markdown:dialect";

#[hotpath::measure]
pub fn check(analysis: &Analysis, policy: &Policy) -> Vec<Finding> {
    let mut out = Vec::new();
    for (path, facts) in analysis.docs.iter() {
        let Some(doc) = &facts.doc else { continue };
        let Some(levels) = policy.levels(MODULE, path) else { continue };
        let rendering = policy.dialects.rendering(path, &analysis.site);
        let mut seen: BTreeMap<&str, usize> = BTreeMap::new();
        for used in doc.syntax.iter().filter(|s| !rendering.renders(s.feature)) {
            let Some(feature) = find(used.feature) else { continue };
            let n = seen.entry(feature.id).or_default();
            *n += 1;
            let Some(eff) = levels.of(feature.id) else { continue };
            out.push(Finding {
                module: MODULE.into(),
                name: feature.id.into(),
                key: format!("{MODULE}:{path}:{}#{n}", feature.id),
                path: path.clone(),
                line: used.span.line,
                symbol: Some(feature.id.into()),
                message: message(feature.what, feature.id, &rendering),
                fix: Some(feature.fix.into()),
                metric: None,
                related: vec![],
                level: eff.level,
                views: eff.views.clone(),
            });
        }
    }
    out
}

fn message(what: &str, id: &str, rendering: &Rendering) -> String {
    if rendering.denies(id) {
        format!("{what} (`{id}`) is refused here by archagent.toml")
    } else {
        format!("{what} (`{id}`) does not render in this file's dialect, {rendering}")
    }
}

#[cfg(test)]
mod tests;
