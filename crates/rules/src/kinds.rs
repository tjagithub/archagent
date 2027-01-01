//! Documents that a tool or a convention reads by name, one module each (ADR 17).

use std::collections::BTreeMap;

use archagent_core::doc::Doc;
use archagent_core::{Effective, Finding, Policy};

use crate::Analysis;

mod adr;
mod agent_file;
mod changelog;
mod llms;
pub(crate) mod problem;
mod site;
mod skill;
mod template;

use problem::{Problem, at};

type Kind<'a> = &'a dyn Fn(&str) -> bool;
type Find<'a> = &'a dyn Fn(&str, &Doc) -> Vec<Problem>;

fn finding(module: &str, path: &str, eff: &Effective, n: usize, p: Problem) -> Finding {
    Finding {
        module: module.into(),
        name: p.name.into(),
        key: format!("{module}:{path}:{}#{n}", p.part),
        path: path.into(),
        line: p.line,
        symbol: p.symbol,
        message: p.message,
        fix: Some(p.fix.into()),
        metric: None,
        related: vec![],
        level: eff.level,
        views: eff.views.clone(),
    }
}

/// Judges the documents that `is_kind` takes. Each problem counts in its key, also where its name is off.
pub(crate) fn run(analysis: &Analysis, policy: &Policy, module: &str, is_kind: Kind, find: Find) -> Vec<Finding> {
    let mut out = Vec::new();
    for (path, facts) in analysis.docs.iter().filter(|(path, _)| is_kind(path)) {
        let Some(doc) = &facts.doc else { continue };
        let Some(levels) = policy.levels(module, path) else { continue };
        let mut seen: BTreeMap<String, usize> = BTreeMap::new();
        for problem in find(path, doc) {
            let n = seen.entry(problem.part.clone()).or_default();
            *n += 1;
            if let Some(eff) = levels.of(problem.name) {
                out.push(finding(module, path, eff, *n, problem));
            }
        }
    }
    out
}

#[hotpath::measure]
pub fn check_skill(analysis: &Analysis, policy: &Policy) -> Vec<Finding> {
    run(analysis, policy, skill::MODULE, &skill::is_kind, &skill::problems)
}

#[hotpath::measure]
pub fn check_changelog(analysis: &Analysis, policy: &Policy) -> Vec<Finding> {
    run(analysis, policy, changelog::MODULE, &changelog::is_kind, &changelog::problems)
}

#[hotpath::measure]
pub fn check_llms(analysis: &Analysis, policy: &Policy) -> Vec<Finding> {
    run(analysis, policy, llms::MODULE, &llms::is_kind, &llms::problems)
}

#[hotpath::measure]
pub fn check_agent_file(analysis: &Analysis, policy: &Policy) -> Vec<Finding> {
    run(analysis, policy, agent_file::MODULE, &agent_file::is_kind, &agent_file::problems)
}

#[hotpath::measure]
pub fn check_template(analysis: &Analysis, policy: &Policy) -> Vec<Finding> {
    run(analysis, policy, template::MODULE, &template::is_kind, &template::problems)
}

#[hotpath::measure]
pub fn check_site(analysis: &Analysis, policy: &Policy) -> Vec<Finding> {
    let site = &analysis.site;
    run(analysis, policy, site::MODULE, &|p| site::is_kind(p, site), &|p, d| site::problems(p, d, site))
}

/// Records of one directory that share a number are decisions that cannot both be the one with it.
#[hotpath::measure]
pub fn check_adr(analysis: &Analysis, policy: &Policy) -> Vec<Finding> {
    let mut first: BTreeMap<(String, u64), String> = BTreeMap::new();
    let mut twice: BTreeMap<String, String> = BTreeMap::new();
    for path in analysis.docs.keys().filter(|p| adr::is_kind(p)) {
        let (dir, number) = (path.rsplit_once('/').map_or("", |(d, _)| d).to_string(), adr::number(path).unwrap_or(0));
        if let Some(other) = first.get(&(dir.clone(), number)) {
            twice.insert(path.clone(), other.clone());
        } else {
            first.insert((dir, number), path.clone());
        }
    }
    run(analysis, policy, adr::MODULE, &adr::is_kind, &|path, doc| {
        let mut out = adr::problems(path, doc);
        if let Some(other) = twice.get(path) {
            let message = format!("the number is the one of `{other}` too");
            let fix = "Give the later record the next free number.";
            out.push(at("duplicate-adr-numbers", "number-twice", 1, message, fix));
        }
        out
    })
}

#[cfg(test)]
mod tests;
