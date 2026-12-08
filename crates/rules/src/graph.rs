use std::collections::{BTreeMap, BTreeSet};

use crate::Analysis;

const RESOLVE_EXTS: &[&str] = &["ts", "tsx", "mts", "cts", "js", "jsx", "mjs", "cjs"];

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Target {
    File(String),
    Package(String),
    Unresolved,
}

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
        let mut g = Graph::default();
        for (path, facts) in &analysis.files {
            let edges: Vec<(Target, u32)> =
                facts.imports.iter().map(|i| (resolve(path, &i.specifier, &files), i.line)).collect();
            for (t, _) in &edges {
                if let Target::File(t) = t {
                    g.file_edges.insert((path.clone(), t.clone()));
                }
            }
            g.imports.insert(path.clone(), edges);
        }
        g
    }

    pub fn imports_file(&self, from: &str, to: &str) -> bool {
        self.file_edges.contains(&(from.to_string(), to.to_string()))
    }
}

fn normalize(path: &str) -> Option<String> {
    let mut parts: Vec<&str> = Vec::new();
    for seg in path.split('/') {
        match seg {
            "" | "." => {}
            ".." => {
                parts.pop()?;
            }
            s => parts.push(s),
        }
    }
    Some(parts.join("/"))
}

fn package_name(spec: &str) -> String {
    let mut segs = spec.split('/');
    match (segs.next(), segs.next()) {
        (Some(scope), Some(name)) if scope.starts_with('@') => format!("{scope}/{name}"),
        (Some(first), _) => first.to_string(),
        _ => spec.to_string(),
    }
}

/// Resolves a relative specifier against the snapshot's files. Bare specifiers are packages.
pub fn resolve(importer: &str, spec: &str, files: &BTreeSet<&str>) -> Target {
    if !spec.starts_with('.') {
        return if spec.starts_with('/') { Target::Unresolved } else { Target::Package(package_name(spec)) };
    }
    let dir = importer.rsplit_once('/').map_or("", |(d, _)| d);
    let Some(base) = normalize(&format!("{dir}/{spec}")) else { return Target::Unresolved };
    let mut candidates = vec![base.clone()];
    for (js, ts) in [(".js", ".ts"), (".jsx", ".tsx"), (".mjs", ".mts"), (".cjs", ".cts")] {
        if let Some(stem) = base.strip_suffix(js) {
            candidates.push(format!("{stem}{ts}"));
        }
    }
    candidates.extend(RESOLVE_EXTS.iter().map(|e| format!("{base}.{e}")));
    candidates.extend(RESOLVE_EXTS.iter().map(|e| format!("{base}/index.{e}")));
    candidates.into_iter().find(|c| files.contains(c.as_str())).map_or(Target::Unresolved, Target::File)
}
