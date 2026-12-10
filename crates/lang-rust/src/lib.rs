//! Rust facts: `use` and qualified paths, top-level items and complexity.
//! Parsing uses syn, as cccc-rs does for complexity. Cargo manifests give crate names.

mod collect;
mod members;

use std::path::Path;

use archagent_core::facts::{FileFacts, FnMetric};

pub fn is_manifest(path: &str) -> bool {
    path == "Cargo.toml" || path.ends_with("/Cargo.toml")
}

pub fn is_source(path: &str) -> bool {
    path.ends_with(".rs") || is_manifest(path)
}

pub fn analyze(path: &str, src: &str) -> FileFacts {
    if is_manifest(path) {
        return manifest(src);
    }
    let mut facts = match syn::parse_file(src) {
        Ok(file) => collect::facts(&file, src),
        Err(e) => {
            let line = e.span().start().line;
            FileFacts { parse_errors: vec![format!("line {line}: {e}")], ..FileFacts::default() }
        }
    };
    let report = cccc_rs::analyze_source(Path::new(path), src);
    cccc_core::report::for_each_function(&report.functions, &mut |f| {
        facts.functions.push(FnMetric {
            name: f.name.clone(),
            kind: f.kind.clone(),
            line: f.line,
            cognitive: f.cognitive,
            cyclomatic: f.cyclomatic,
        });
    });
    facts
}

/// The library crate name: `[lib] name`, else the package name with `-` as `_`.
fn manifest(src: &str) -> FileFacts {
    let Ok(doc) = src.parse::<toml::Table>() else {
        return FileFacts { parse_errors: vec!["Cargo.toml does not parse".into()], ..FileFacts::default() };
    };
    let name = |section: &str| doc.get(section)?.get("name")?.as_str().map(str::to_string);
    let package = name("lib").or_else(|| name("package")).map(|n| n.replace('-', "_"));
    FileFacts { package, ..FileFacts::default() }
}

#[cfg(test)]
mod tests;
