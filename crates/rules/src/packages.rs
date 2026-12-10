//! Resolves bare imports of workspace packages (`zod/v4`) through their `package.json` exports to source files.

use std::collections::{BTreeMap, BTreeSet};

use archagent_core::facts::FileFacts;

use crate::specifier::{capture, data_file, join, package_name, probe};
use crate::{Analysis, Target};

/// Workspace packages by name: manifest directory (`""` at the root) and its facts.
#[derive(Debug, Default)]
pub struct Packages<'a> {
    by_name: BTreeMap<&'a str, (&'a str, &'a FileFacts)>,
}

impl<'a> Packages<'a> {
    pub fn new(analysis: &'a Analysis) -> Self {
        let mut by_name = BTreeMap::new();
        for (path, facts) in &analysis.files {
            let Some(dir) = path.strip_suffix("package.json") else { continue };
            if let Some(name) = facts.package.as_deref() {
                by_name.entry(name).or_insert((dir.trim_end_matches('/'), &**facts));
            }
        }
        Self { by_name }
    }

    /// The file a bare specifier leads to, when it names a workspace package and a target exists.
    pub fn resolve(&self, spec: &str, files: &BTreeSet<&str>) -> Option<Target> {
        let name = package_name(spec);
        let &(dir, facts) = self.by_name.get(name.as_str())?;
        let subpath = format!(".{}", &spec[name.len()..]);
        let join = |t: &str| join(dir, t.trim_start_matches("./"));
        let exported = facts.exports.iter().filter_map(|(key, targets)| Some((capture(key, &subpath)?, targets)));
        let mut candidates: Vec<String> =
            exported.flat_map(|(star, targets)| targets.iter().map(move |t| join(&t.replace('*', star)))).collect();
        candidates.push(join(&subpath));
        let found = candidates.iter().find_map(|c| probe(c, files)).or_else(|| data_file(candidates.first()?));
        Some(found.map_or(Target::Package(name), Target::File))
    }
}
