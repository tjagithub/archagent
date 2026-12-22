//! `markdown:skill` and `markdown:changelog`: documents that a tool or a convention reads by name (ADR 17).

use std::collections::BTreeMap;

use archagent_core::doc::Doc;
use archagent_core::{Effective, Finding, Policy};

use crate::Analysis;

mod adr;
mod changelog;
mod skill;

mod problem;

use problem::Problem;

fn run(
    analysis: &Analysis,
    policy: &Policy,
    module: &str,
    is_kind: fn(&str) -> bool,
    find: fn(&str, &Doc) -> Vec<Problem>,
) -> Vec<Finding> {
    let mut out = Vec::new();
    for (path, facts) in analysis.docs.iter().filter(|(path, _)| is_kind(path)) {
        let Some(doc) = &facts.doc else { continue };
        let eff: Effective = policy.effective(module, path);
        if eff.level == archagent_core::Level::Off {
            continue;
        }
        let mut seen: BTreeMap<String, usize> = BTreeMap::new();
        for (part, line, symbol, message, fix) in find(path, doc) {
            let n = seen.entry(part.clone()).or_default();
            *n += 1;
            out.push(Finding {
                module: module.into(),
                key: format!("{module}:{path}:{part}#{n}"),
                path: path.clone(),
                line,
                symbol,
                message,
                fix: Some(fix.into()),
                metric: None,
                related: vec![],
                level: eff.level,
                views: eff.views.clone(),
            });
        }
    }
    out
}

#[hotpath::measure]
pub fn check_skill(analysis: &Analysis, policy: &Policy) -> Vec<Finding> {
    run(analysis, policy, skill::MODULE, skill::is_kind, skill::problems)
}

#[hotpath::measure]
pub fn check_adr(analysis: &Analysis, policy: &Policy) -> Vec<Finding> {
    run(analysis, policy, adr::MODULE, adr::is_kind, adr::problems)
}

#[hotpath::measure]
pub fn check_changelog(analysis: &Analysis, policy: &Policy) -> Vec<Finding> {
    run(analysis, policy, changelog::MODULE, changelog::is_kind, changelog::problems)
}

#[cfg(test)]
mod tests;
