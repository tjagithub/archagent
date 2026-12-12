//! Resolves Rust paths (`crate::a::b`, `super::x`, `other_crate::y`) to the file of the module they name.
//! Crate names come from the snapshot's Cargo manifests; `#[path]` attributes are not followed.

use std::collections::{BTreeMap, BTreeSet};

use crate::{Analysis, Target};

#[cfg(test)]
mod tests;

/// Workspace crates: manifest directory (`""` at the root) and the name code uses.
#[derive(Debug, Default)]
pub struct Crates {
    by_dir: BTreeMap<String, String>,
}

impl Crates {
    pub fn new(analysis: &Analysis) -> Self {
        let by_dir = analysis
            .files
            .iter()
            .filter_map(|(path, facts)| {
                let dir = path.strip_suffix("Cargo.toml")?.trim_end_matches('/');
                Some((dir.to_string(), facts.package.clone()?))
            })
            .collect();
        Self { by_dir }
    }

    /// The innermost crate whose directory holds `path`.
    fn dir_of(&self, path: &str) -> Option<&str> {
        self.by_dir
            .keys()
            .filter(|d| d.is_empty() || path.starts_with(&format!("{d}/")))
            .max_by_key(|d| d.len())
            .map(String::as_str)
    }

    fn dir_named(&self, name: &str) -> Option<&str> {
        self.by_dir.iter().find(|(_, n)| *n == name).map(|(d, _)| d.as_str())
    }
}

fn join(dir: &str, rest: &str) -> String {
    if dir.is_empty() { rest.to_string() } else { format!("{dir}/{rest}") }
}

fn parent(path: &str) -> &str {
    path.rsplit_once('/').map_or("", |(d, _)| d)
}

/// The crate root file for `importer`: itself for tests, examples, benches and extra binaries, else
/// `src/lib.rs` (or `src/main.rs` without a library).
fn root_file(crate_dir: &str, importer: &str, files: &BTreeSet<&str>) -> Option<String> {
    let rel = importer.strip_prefix(crate_dir).unwrap_or(importer).trim_start_matches('/');
    let own_root = ["tests/", "examples/", "benches/", "src/bin/"]
        .iter()
        .any(|d| rel.strip_prefix(d).is_some_and(|f| !f.contains('/') || f.ends_with("/main.rs")));
    if own_root || rel == "src/main.rs" {
        return Some(importer.to_string());
    }
    ["src/lib.rs", "src/main.rs"].iter().map(|f| join(crate_dir, f)).find(|f| files.contains(f.as_str()))
}

/// The module path of `file` below its crate root, or none outside the root's directory.
fn module_of(file: &str, root: &str) -> Option<Vec<String>> {
    if file == root {
        return Some(vec![]);
    }
    let rel = file.strip_prefix(parent(root))?.trim_start_matches('/').strip_suffix(".rs")?;
    let rel = rel.strip_suffix("/mod").unwrap_or(rel);
    Some(rel.split('/').map(str::to_string).collect())
}

/// Walks module segments down from the crate root; the last file found holds the named item.
fn locate(root: &str, segs: &[String], files: &BTreeSet<&str>) -> String {
    let (mut file, mut dir) = (root.to_string(), parent(root).to_string());
    for s in segs {
        let next = [join(&dir, &format!("{s}.rs")), join(&dir, &format!("{s}/mod.rs"))];
        let Some(found) = next.into_iter().find(|f| files.contains(f.as_str())) else { break };
        (file, dir) = (found, join(&dir, s));
    }
    file
}

pub fn resolve(importer: &str, spec: &str, files: &BTreeSet<&str>, crates: &Crates) -> Target {
    let segs: Vec<String> = spec.split("::").filter(|s| !s.is_empty()).map(str::to_string).collect();
    let Some(first) = segs.first() else { return Target::Unresolved };
    let own = crates.dir_of(importer).and_then(|d| root_file(d, importer, files));
    let (root, path) = match first.as_str() {
        "crate" => (own, segs[1..].to_vec()),
        "self" | "super" => {
            let Some(root) = own else { return Target::Unresolved };
            let Some(mut path) = module_of(importer, &root) else { return Target::Unresolved };
            let ups = segs.iter().take_while(|s| *s == "super").count();
            for _ in 0..ups {
                if path.pop().is_none() {
                    return Target::Unresolved;
                }
            }
            let skip = if ups == 0 { 1 } else { ups };
            path.extend(segs[skip..].iter().cloned());
            (Some(root), path)
        }
        name => match crates.dir_named(name) {
            Some(dir) => (root_file(dir, &join(dir, "src/lib.rs"), files), segs[1..].to_vec()),
            None => return Target::Package(name.to_string()),
        },
    };
    root.map_or(Target::Unresolved, |r| Target::File(locate(&r, &path, files)))
}
