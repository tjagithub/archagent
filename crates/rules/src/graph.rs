use std::collections::{BTreeMap, BTreeSet};

use crate::packages::Packages;
use crate::rust_paths::{self, Crates};
use crate::specifier::{package_name, probe};
use crate::{Analysis, Target};

/// Import edges between files of one snapshot.
#[derive(Debug, Default)]
pub struct Graph {
    /// importer → (target, line)
    pub imports: BTreeMap<String, Vec<(Target, u32)>>,
    pub file_edges: BTreeSet<(String, String)>,
}

impl Graph {
    pub fn build(analysis: &Analysis) -> Self {
        let files: BTreeSet<&str> = analysis.files.keys().map(String::as_str).collect();
        let crates = Crates::new(analysis);
        let packages = Packages::new(analysis);
        let mut g = Graph::default();
        for (path, facts) in &analysis.files {
            let rust = path.ends_with(".rs");
            let mut edges: Vec<(Target, u32)> = Vec::new();
            for i in &facts.imports {
                let t = if rust {
                    rust_paths::resolve(path, &i.specifier, &files, &crates)
                } else {
                    resolve_ts(path, &i.specifier, &files, &packages)
                };
                // One edge per target: Rust names a module in many paths. An item of this file is no edge.
                if matches!(&t, Target::File(f) if f == path) || edges.iter().any(|(e, _)| *e == t) {
                    continue;
                }
                if let Target::File(f) = &t {
                    g.file_edges.insert((path.clone(), f.clone()));
                }
                edges.push((t, i.line));
            }
            g.imports.insert(path.clone(), edges);
        }
        g
    }

    pub fn imports_file(&self, from: &str, to: &str) -> bool {
        self.file_edges.contains(&(from.to_string(), to.to_string()))
    }
}

/// A relative specifier, or a bare one that names a workspace package; other bare ones stay packages.
fn resolve_ts(importer: &str, spec: &str, files: &BTreeSet<&str>, packages: &Packages) -> Target {
    match resolve(importer, spec, files) {
        Target::Package(p) => packages.resolve(spec, files).unwrap_or(Target::Package(p)),
        t => t,
    }
}

/// Resolves a relative specifier against the snapshot's files. Bare specifiers are packages.
pub fn resolve(importer: &str, spec: &str, files: &BTreeSet<&str>) -> Target {
    if !spec.starts_with('.') {
        return if spec.starts_with('/') { Target::Unresolved } else { Target::Package(package_name(spec)) };
    }
    let dir = importer.rsplit_once('/').map_or("", |(d, _)| d);
    probe(&format!("{dir}/{spec}"), files).map_or(Target::Unresolved, Target::File)
}
