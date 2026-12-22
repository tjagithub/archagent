//! Workspace members and their dependencies, from Cargo.toml, pnpm-workspace.yaml and package.json.

use std::collections::BTreeSet;

use serde_json::Value;

use super::repository::Repository;
use crate::glob::compile_glob;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Cargo,
    Js,
}

/// A workspace package: its folder, and the other workspace packages it depends on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Package {
    pub name: String,
    pub dir: String,
    pub deps: Vec<String>,
}

fn manifest(kind: Kind) -> &'static str {
    match kind {
        Kind::Cargo => "Cargo.toml",
        Kind::Js => "package.json",
    }
}

/// Member patterns of the root file, and the patterns left out.
fn patterns(kind: Kind, repo: &Repository) -> (Vec<String>, Vec<String>) {
    match kind {
        Kind::Cargo => {
            let Some(root) = (repo.read)("Cargo.toml").and_then(|t| t.parse::<toml::Table>().ok()) else {
                return <_>::default();
            };
            let list = |key: &str| -> Vec<String> {
                let items = root.get("workspace").and_then(|w| w.get(key)).and_then(|v| v.as_array());
                items.into_iter().flatten().filter_map(|v| v.as_str().map(str::to_owned)).collect()
            };
            (list("members"), list("exclude"))
        }
        Kind::Js => {
            if let Some(text) = (repo.read)("pnpm-workspace.yaml") {
                return pnpm(&text);
            }
            let root: Value =
                (repo.read)("package.json").and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
            let ws = &root["workspaces"];
            let items = ws.as_array().or_else(|| ws["packages"].as_array());
            let all = items.into_iter().flatten().filter_map(|v| v.as_str().map(str::to_owned));
            let (out, keep): (Vec<_>, Vec<_>) = all.partition(|p| p.starts_with('!'));
            (keep, out.iter().map(|p| p[1..].to_owned()).collect())
        }
    }
}

/// The `packages:` list of pnpm-workspace.yaml; a `!` entry leaves a folder out.
fn pnpm(text: &str) -> (Vec<String>, Vec<String>) {
    let mut in_list = false;
    let (mut keep, mut out) = (vec![], vec![]);
    for line in text.lines().map(|l| l.split('#').next().unwrap_or("").trim_end()) {
        if line.trim().is_empty() {
            continue;
        }
        if !line.starts_with([' ', '-']) {
            in_list = line.trim_end() == "packages:";
            continue;
        }
        let Some(item) = line.trim().strip_prefix('-').filter(|_| in_list) else { continue };
        let item = item.trim().trim_matches(['\'', '"']);
        match item.strip_prefix('!') {
            Some(p) => out.push(p.to_owned()),
            None => keep.push(item.to_owned()),
        }
    }
    (keep, out)
}

pub fn is_workspace(kind: Kind, repo: &Repository) -> bool {
    !patterns(kind, repo).0.is_empty()
}

fn matches(pattern: &str, dir: &str) -> bool {
    let pattern = pattern.trim_start_matches("./").trim_end_matches('/');
    let same_depth = pattern.contains("**") || pattern.split('/').count() == dir.split('/').count();
    same_depth && compile_glob(pattern, "init").is_ok_and(|g| g.is_match(dir))
}

fn names_in(table: Option<&toml::Value>) -> Vec<String> {
    let Some(t) = table.and_then(|t| t.as_table()) else { return vec![] };
    let renamed = |k: &String, v: &toml::Value| v.get("package").and_then(|p| p.as_str()).unwrap_or(k).to_owned();
    t.iter().map(|(k, v)| renamed(k, v)).collect()
}

fn read_package(kind: Kind, text: &str) -> Option<(String, Vec<String>)> {
    match kind {
        Kind::Cargo => {
            let t: toml::Table = text.parse().ok()?;
            let name = t.get("package")?.get("name")?.as_str()?.to_owned();
            let deps =
                ["dependencies", "dev-dependencies", "build-dependencies"].iter().flat_map(|k| names_in(t.get(*k)));
            Some((name, deps.collect()))
        }
        Kind::Js => {
            let v: Value = serde_json::from_str(text).ok()?;
            let name = v["name"].as_str()?.to_owned();
            let kinds = ["dependencies", "devDependencies", "peerDependencies", "optionalDependencies"];
            let deps = kinds.iter().filter_map(|k| v[*k].as_object()).flat_map(|o| o.keys().cloned());
            Some((name, deps.collect()))
        }
    }
}

/// The members of the workspace, sorted by folder; `exclude` names packages to leave out.
pub fn packages(kind: Kind, repo: &Repository, exclude: &[String]) -> Vec<Package> {
    let (members, left_out) = patterns(kind, repo);
    let file = manifest(kind);
    let dirs = repo.files.iter().filter_map(|f| f.strip_suffix(file)?.strip_suffix('/'));
    let dirs: BTreeSet<&str> = dirs.collect();
    let mut found: Vec<(String, String, Vec<String>)> = vec![];
    for dir in dirs {
        let wanted = members.iter().any(|m| matches(m, dir)) && !left_out.iter().any(|m| matches(m, dir));
        let text = wanted.then(|| (repo.read)(&format!("{dir}/{file}"))).flatten();
        let Some((name, deps)) = text.and_then(|t| read_package(kind, &t)) else { continue };
        if !exclude.contains(&name) {
            found.push((dir.to_owned(), name, deps));
        }
    }
    let names: BTreeSet<String> = found.iter().map(|(_, n, _)| n.clone()).collect();
    found
        .into_iter()
        .map(|(dir, name, deps)| {
            let deps: BTreeSet<String> = deps.into_iter().filter(|d| *d != name && names.contains(d)).collect();
            Package { name, dir, deps: deps.into_iter().collect() }
        })
        .collect()
}
