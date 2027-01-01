//! `types:any-crossing`: an `any` that enters a covered path from outside (ADR 20). The types come from the caller.

use std::collections::{BTreeMap, BTreeSet};

use archagent_core::config::ConfigError;
use archagent_core::facts::{Entry, EntryKind};
use archagent_core::{Effective, Finding, Level, Policy};

use crate::graph::Graph;
use crate::layers::Layering;
use crate::{Analysis, Target};

pub const ANY_CROSSING: &str = "types:any-crossing";
const CROSSINGS: &str = "any-crossings";
const UNCHECKED: &str = "unchecked-files";

/// The TypeScript files the rule covers. JavaScript has too few types to judge.
pub fn covered<'a>(analysis: &'a Analysis, policy: &Policy) -> Vec<&'a str> {
    let typed = |p: &str| [".ts", ".tsx", ".mts", ".cts"].iter().any(|e| p.ends_with(e));
    let on = |p: &str| policy.levels(ANY_CROSSING, p).is_some();
    analysis.files.keys().map(String::as_str).filter(|p| typed(p) && on(p)).collect()
}

/// Tells which entries of a file come from outside it: another layer, a package or a global.
pub struct Boundary<'a> {
    graph: Graph,
    layering: Layering<'a>,
    policy: &'a Policy,
}

impl<'a> Boundary<'a> {
    pub fn new(analysis: &Analysis, policy: &'a Policy) -> Result<Self, ConfigError> {
        Ok(Self { graph: Graph::build(analysis), layering: Layering::new(policy)?, policy })
    }

    pub fn crosses(&self, path: &str, entry: &Entry) -> bool {
        let Some(from) = &entry.from else { return true };
        match self.graph.target(path, from) {
            Some(Target::File(file)) => {
                self.layering.apart(path, file).unwrap_or_else(|| self.policy.levels(ANY_CROSSING, file).is_none())
            }
            // A file that is not there is the business of `unresolved`.
            Some(Target::Missing(_)) => false,
            _ => true,
        }
    }
}

/// An entry that the checker found loose.
#[derive(Debug, Clone, Copy)]
pub struct Loose<'e> {
    pub entry: &'e Entry,
    /// It is a function that returns `any`, not itself `any`.
    pub returns: bool,
}

/// One finding per entry, numbered by name so that a second one of a name is new. A result of an import that is already reported is the same cause.
pub fn findings(path: &str, loose: &[Loose], policy: &Policy) -> Vec<Finding> {
    let imported: BTreeSet<&str> =
        loose.iter().filter(|l| l.entry.kind == EntryKind::Import).map(|l| l.entry.name.as_str()).collect();
    let root = |callee: &str| callee.split(['.', '(', '[', '!', '?']).next().unwrap_or("").to_string();
    let levels = policy.levels(ANY_CROSSING, path);
    let Some(effective) = levels.as_ref().and_then(|l| l.of(CROSSINGS)) else { return vec![] };
    let mut seen = BTreeMap::<&str, u32>::new();
    loose
        .iter()
        .filter(|l| !l.entry.callee.as_deref().is_some_and(|c| imported.contains(root(c).as_str())))
        .map(|l| {
            let (message, fix) = wording(l);
            let n = seen.entry(l.entry.name.as_str()).or_default();
            *n += 1;
            let mut found = finding(CROSSINGS, path, &l.entry.name, l.entry.line, message, fix, effective);
            found.key = format!("{}#{n}", found.key);
            found
        })
        .collect()
}

fn wording(loose: &Loose) -> (String, String) {
    let Entry { kind, name, from, callee, .. } = loose.entry;
    let (from, callee) = (from.as_deref().unwrap_or(""), callee.as_deref().unwrap_or(""));
    match kind {
        EntryKind::Import => {
            let verb = if loose.returns { "returns" } else { "is" };
            (
                format!("`{name}` from '{from}' {verb} `any`. This path requires strict types."),
                format!("what this file receives from `{name}` has a type that is not `any`"),
            )
        }
        EntryKind::Result => (
            format!("`{name}` takes `any` from `{callee}`. This path requires strict types."),
            format!("`{name}` has a type that is not `any`"),
        ),
        EntryKind::Parameter => (
            format!("Parameter `{name}` of an export is `any`. This path requires strict types."),
            format!("`{name}` has a type that is not `any`"),
        ),
    }
}

/// A covered file that no `tsconfig.json` includes would pass unchecked.
pub fn unchecked(path: &str, policy: &Policy) -> Option<Finding> {
    let levels = policy.levels(ANY_CROSSING, path)?;
    let effective = levels.of(UNCHECKED)?;
    let message = "No TypeScript project includes this file, so its types are not checked.".to_string();
    let fix = "a `tsconfig.json` includes this file".to_string();
    Some(finding(UNCHECKED, path, "project", 1, message, fix, effective))
}

/// The rule could not run. At `enforce` this fails a check, as a finding does: a check that did not run is no pass.
pub fn unavailable(cause: &str, level: Level) -> Finding {
    let effective = Effective { level, params: Default::default(), views: Vec::new() };
    let message = format!("Types are unavailable, so `{ANY_CROSSING}` did not run: {cause}");
    let fix = "TypeScript's server answers for this repository".to_string();
    finding(ANY_CROSSING, "archagent.toml", "unavailable", 1, message, fix, &effective)
}

fn finding(
    name: &str,
    path: &str,
    symbol: &str,
    line: u32,
    message: String,
    fix: String,
    effective: &Effective,
) -> Finding {
    Finding {
        module: ANY_CROSSING.into(),
        name: name.into(),
        key: format!("{ANY_CROSSING}:{path}:{symbol}"),
        path: path.into(),
        line,
        symbol: Some(symbol.into()),
        message,
        fix: Some(fix),
        metric: None,
        related: vec![],
        level: effective.level,
        views: effective.views.clone(),
    }
}

#[cfg(test)]
mod tests;
