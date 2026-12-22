//! Claim scopes (ADR 7): `layer:<name>`, `context:<name>`, `symbol:<path>#<name>`, `lines:<path>:<first>-<last>`
//! or a path glob, resolved to the files they cover. The two middle ones cover only some lines of their file.

use std::collections::BTreeSet;
use std::path::PathBuf;

use crate::config::Config;
use crate::contexts::Contexts;
use crate::view::compile_glob;

fn matching(globs: &[String], scope: &str, paths: &[&str]) -> Result<BTreeSet<String>, String> {
    let matchers = globs.iter().map(|g| compile_glob(g, scope)).collect::<Result<Vec<_>, _>>();
    let matchers = matchers.map_err(|e| e.to_string())?;
    Ok(paths.iter().filter(|p| matchers.iter().any(|m| m.is_match(p))).map(|p| p.to_string()).collect())
}

/// A `[[context]]` name, else a package or crate directory; its final `/` is optional.
fn context(name: &str, config: &Config, paths: &[&str]) -> Result<BTreeSet<String>, String> {
    let contexts =
        Contexts::new(paths.iter().copied(), &config.contexts, &config.folders).map_err(|e| e.to_string())?;
    let files = |name: &str| contexts.files(name).map(str::to_string).collect::<BTreeSet<_>>();
    if config.contexts.iter().any(|c| c.name == name) {
        return Ok(files(name));
    }
    let found = files(&format!("{}/", name.trim_end_matches('/')));
    if found.is_empty() || name.is_empty() {
        return Err(format!(
            "no context {name}: not a [[context]] in archagent.toml, nor a package or crate directory"
        ));
    }
    Ok(found)
}

/// The scope that covers one file: its path, as a glob that matches nothing else.
pub fn file(path: &str) -> String {
    globset::escape(path)
}

/// Another session's claim that covers an edit, and who holds it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Holder {
    pub claim: String,
    pub scope: String,
    pub session: String,
    pub title: Option<String>,
    pub worktree: PathBuf,
    /// Unix seconds.
    pub since: i64,
    pub reason: Option<String>,
}

/// A session the user let edit in one of the caller's claims.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Joined {
    pub claim: String,
    pub scope: String,
    pub session: String,
    pub title: Option<String>,
}

/// The paths a scope covers.
pub fn files<'a>(
    scope: &str,
    config: &Config,
    paths: impl IntoIterator<Item = &'a str>,
) -> Result<BTreeSet<String>, String> {
    let paths: Vec<&str> = paths.into_iter().collect();
    if let Some(name) = scope.strip_prefix("context:") {
        return context(name, config, &paths);
    }
    if let Some(name) = scope.strip_prefix("layer:") {
        let layer = config.layers.iter().find(|l| l.name == name);
        return matching(&layer.ok_or_else(|| format!("no layer {name} in archagent.toml"))?.paths, scope, &paths);
    }
    let part = crate::symbols::scope(scope).map(|(p, _)| p).or_else(|| crate::lines::scope(scope).map(|(p, _)| p));
    if part.is_none() && scope.starts_with("lines:") {
        return Err(format!("{scope} is not lines:<path>:<first>-<last>"));
    }
    if let Some(path) = part {
        if !paths.contains(&path) {
            return Err(format!("no file {path} for {scope}"));
        }
        return Ok([path.to_string()].into());
    }
    if scope.trim().is_empty() {
        return Err("a claim needs a scope".into());
    }
    matching(&[scope.to_string()], scope, &paths)
}

#[cfg(test)]
mod tests;
