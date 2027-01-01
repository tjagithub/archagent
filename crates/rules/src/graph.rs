use std::collections::{BTreeMap, BTreeSet};

use archagent_core::contexts::Contexts;
use archagent_core::facts::Import;

use crate::aliases::Aliases;
use crate::packages::Packages;
use crate::rust_paths::{self, Crates};
use crate::specifier::{data_file, normalize, package_name, probe};
use crate::{Analysis, Target};

/// Import edges between files of one snapshot.
#[derive(Debug, Default)]
pub struct Graph {
    /// importer → (target, line)
    pub imports: BTreeMap<String, Vec<(Target, u32)>>,
    pub file_edges: BTreeSet<(String, String)>,
    /// importer → file → the first line that imports more than types from it
    pub runtime: BTreeMap<String, BTreeMap<String, u32>>,
    /// The file edges that pass the target's names on.
    reexports: BTreeSet<(String, String)>,
    /// (importer, file) → the names the importer binds from it unqualified; `None` for all.
    names: BTreeMap<(String, String), Option<BTreeSet<String>>>,
    pub contexts: Contexts,
    /// (importer, specifier) → where it leads.
    targets: BTreeMap<(String, String), Target>,
}

impl Graph {
    #[hotpath::measure]
    pub fn build(analysis: &Analysis) -> Self {
        let files: BTreeSet<&str> = analysis.files.keys().map(String::as_str).collect();
        let crates = Crates::new(analysis);
        let packages = Packages::new(analysis);
        let aliases = Aliases::new(&analysis.files);
        let mut g = Graph::default();
        for (path, facts) in &analysis.files {
            let rust = path.ends_with(".rs");
            let mut edges: Vec<(Target, u32)> = Vec::new();
            for i in &facts.imports {
                let t = if rust {
                    rust_paths::resolve(path, &i.specifier, &files, &crates)
                } else {
                    resolve_ts(path, &i.specifier, &files, (&aliases, &packages))
                };
                g.link(path, &t, i);
                g.targets.insert((path.clone(), i.specifier.clone()), t.clone());
                // One edge per target: Rust names a module in many paths. An item of this file is no edge.
                if matches!(&t, Target::File(f) if f == path) || edges.iter().any(|(e, _)| *e == t) {
                    continue;
                }
                edges.push((t, i.line));
            }
            g.imports.insert(path.clone(), edges);
        }
        g
    }

    fn link(&mut self, from: &str, target: &Target, import: &Import) {
        let Target::File(to) = target else { return };
        if to != from {
            self.file_edges.insert((from.to_string(), to.clone()));
            if !import.type_only {
                self.runtime.entry(from.into()).or_default().entry(to.clone()).or_insert(import.line);
            }
            if import.reexport {
                self.reexports.insert((from.to_string(), to.clone()));
            }
        }
        self.bind(from, to, import.names.as_deref());
    }

    pub fn target(&self, from: &str, specifier: &str) -> Option<&Target> {
        self.targets.get(&(from.to_string(), specifier.to_string()))
    }

    /// Files that import `file`, directly or through files that re-export it.
    pub fn importers(&self, file: &str) -> BTreeSet<&str> {
        let mut sources = BTreeSet::from([file]);
        let mut next = vec![file];
        while let Some(source) = next.pop() {
            let passing = self.reexports.iter().filter(|(_, to)| to == source).map(|(from, _)| from.as_str());
            next.extend(passing.filter(|from| sources.insert(from)));
        }
        let into = self.file_edges.iter().filter(|(from, to)| from != file && sources.contains(to.as_str()));
        into.map(|(from, _)| from.as_str()).collect()
    }

    fn bind(&mut self, from: &str, to: &str, names: Option<&[String]>) {
        let entry = self.names.entry((from.to_string(), to.to_string())).or_insert_with(|| Some(BTreeSet::new()));
        match (entry.as_mut(), names) {
            (Some(set), Some(names)) => set.extend(names.iter().cloned()),
            (Some(_), None) => *entry = None,
            (None, _) => {}
        }
    }

    /// Whether `from` can use `name` from `to` without a qualifier.
    pub fn imports_name(&self, from: &str, to: &str, name: &str) -> bool {
        match self.names.get(&(from.to_string(), to.to_string())) {
            Some(None) => true,
            Some(Some(set)) => set.contains(name),
            None => false,
        }
    }

    pub fn imports_file(&self, from: &str, to: &str) -> bool {
        self.file_edges.contains(&(from.to_string(), to.to_string()))
    }
}

/// A relative specifier, then for a bare one an alias, then a workspace package; other bare ones stay packages.
fn resolve_ts(
    importer: &str,
    spec: &str,
    files: &BTreeSet<&str>,
    (aliases, packages): (&Aliases, &Packages),
) -> Target {
    match resolve(importer, spec, files) {
        Target::Package(p) => aliases
            .resolve(importer, spec, files)
            .map(Target::File)
            .or_else(|| packages.resolve(spec, files))
            .or_else(|| aliases.missing(importer, spec).map(Target::Missing))
            .unwrap_or(Target::Package(p)),
        t => t,
    }
}

/// Resolves a relative specifier against the snapshot's files. Bare specifiers are packages.
pub fn resolve(importer: &str, spec: &str, files: &BTreeSet<&str>) -> Target {
    if !spec.starts_with('.') {
        return if spec.starts_with('/') { Target::Unresolved } else { Target::Package(package_name(spec)) };
    }
    let dir = importer.rsplit_once('/').map_or("", |(d, _)| d);
    let base = format!("{dir}/{spec}");
    match probe(&base, files).or_else(|| data_file(&base)) {
        Some(file) => Target::File(file),
        None => normalize(&base).map_or(Target::Unresolved, Target::Missing),
    }
}

#[cfg(test)]
mod tests;
