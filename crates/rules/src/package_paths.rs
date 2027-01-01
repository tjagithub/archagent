//! Relative imports that reach into another workspace package, past its name and its exports.

use std::collections::{BTreeMap, BTreeSet};

use archagent_core::{Finding, Level, Policy};

use crate::specifier::{normalize, parent};
use crate::{Analysis, Target, resolve};

#[cfg(test)]
mod tests;

const MODULE: &str = "package-paths";

/// Package directory (`""` at the root) → name. A manifest without a name cannot be imported by one.
type Dirs<'a> = BTreeMap<&'a str, &'a str>;

/// The directory of the closest package at or above `path`.
fn owner<'a>(dirs: &Dirs<'a>, path: &str) -> Option<&'a str> {
    let mut at = path;
    loop {
        if let Some((dir, _)) = dirs.get_key_value(at) {
            return Some(dir);
        }
        if at.is_empty() {
            return None;
        }
        at = parent(at);
    }
}

/// The package that a relative `spec` enters from outside. A package around the importer is not entered: the
/// importer is inside it already, and seldom can name it.
fn entered<'a>(dirs: &Dirs<'a>, path: &str, spec: &str) -> Option<&'a str> {
    let to = owner(dirs, &normalize(&format!("{}/{spec}", parent(path)))?)?;
    let around = to.is_empty() || path.strip_prefix(to).is_some_and(|rest| rest.starts_with('/'));
    (!around).then_some(to)
}

#[hotpath::measure]
pub fn check(analysis: &Analysis, policy: &Policy) -> Vec<Finding> {
    let named = analysis.files.iter().filter(|(p, _)| p.ends_with("package.json"));
    let dirs: Dirs = named.filter_map(|(p, f)| Some((parent(p), f.package.as_deref()?))).collect();
    let files: BTreeSet<&str> = analysis.files.keys().map(String::as_str).collect();
    let mut out = Vec::new();
    for (path, facts) in &analysis.files {
        let mut seen = BTreeSet::new();
        for i in facts.imports.iter().filter(|i| i.specifier.starts_with('.')) {
            let Some(dir) = entered(&dirs, path, &i.specifier) else { continue };
            let Target::File(to) = resolve(path, &i.specifier, &files) else { continue };
            let eff = policy.effective(MODULE, path);
            if eff.level == Level::Off || !seen.insert(to.clone()) {
                continue;
            }
            let name = dirs[dir];
            out.push(Finding {
                module: MODULE.into(),
                name: MODULE.into(),
                key: format!("{MODULE}:{path}:{to}"),
                path: path.clone(),
                line: i.line,
                symbol: None,
                message: format!("{path} imports {to} by a relative path into package {name}"),
                fix: Some(format!("Import it as {name}/…, and add it to the exports of {dir}/package.json if needed.")),
                metric: None,
                related: vec![],
                level: eff.level,
                views: eff.views,
            });
        }
    }
    out
}
