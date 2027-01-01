//! Snapshots built from facts directly, without a parser, so properties stay fast.
#![allow(dead_code)]

use std::sync::Arc;

use archagent_core::facts::{Def, DefKind, FileFacts, FnMetric, Import};
use archagent_core::{Config, Finding, Policy};
use archagent_rules::{Analysis, evaluate};

pub fn import(specifier: &str, line: u32) -> Import {
    Import { specifier: specifier.into(), line, names: None, reexport: false, type_only: false }
}

/// A file that imports each specifier on its own line.
pub fn imports(specs: &[String]) -> FileFacts {
    FileFacts { imports: specs.iter().zip(1..).map(|(s, l)| import(s, l)).collect(), ..FileFacts::default() }
}

pub fn def(name: &str, kind: DefKind, line: u32, exported: bool, value: Option<&str>) -> Def {
    let value = value.map(str::to_string);
    Def { name: name.into(), kind, line, exported, fixed: value.is_some(), value, members: vec![] }
}

pub fn function(name: &str, line: u32, cognitive: u32) -> FnMetric {
    FnMetric { name: name.into(), kind: "function".into(), line, cognitive, cyclomatic: 1 }
}

pub fn analysis(files: impl IntoIterator<Item = (String, FileFacts)>) -> Analysis {
    Analysis { files: files.into_iter().map(|(p, f)| (p, Arc::new(f))).collect(), ..Analysis::default() }
}

pub fn policy(toml: &str) -> Policy {
    Policy::new(Config::parse(toml, "test").unwrap()).unwrap()
}

pub fn findings(a: &Analysis, toml: &str, module: &str) -> Vec<Finding> {
    evaluate(a, &policy(toml)).unwrap().findings.into_iter().filter(|f| f.module == module).collect()
}

/// The path of file `i` of a graph: files spread over two directories.
pub fn node(i: usize) -> String {
    format!("src/{}/f{i}.ts", ["a", "b"][i % 2])
}

/// The relative specifier from any node to node `j`.
pub fn spec(j: usize) -> String {
    format!("../{}/f{j}", ["a", "b"][j % 2])
}

/// A snapshot of `n` files where each `(i, j)` is an import of j by i.
pub fn graph(n: usize, edges: &[(usize, usize)]) -> Analysis {
    let specs = |i: usize| edges.iter().filter(|e| e.0 == i).map(|e| spec(e.1)).collect::<Vec<_>>();
    analysis((0..n).map(|i| (node(i), imports(&specs(i)))))
}
