//! Claim scopes (ADR 7): `layer:<name>` or a path glob, resolved to the files they cover.

use std::collections::BTreeSet;

use crate::config::Config;
use crate::view::compile_glob;

/// The globs a scope stands for: a layer's paths, or the scope itself.
pub fn globs(scope: &str, config: &Config) -> Result<Vec<String>, String> {
    match scope.strip_prefix("layer:") {
        Some(name) => config
            .layers
            .iter()
            .find(|l| l.name == name)
            .map(|l| l.paths.clone())
            .ok_or_else(|| format!("no layer {name} in archagent.toml")),
        None if scope.trim().is_empty() => Err("a claim needs a scope".into()),
        None => Ok(vec![scope.to_string()]),
    }
}

/// The paths a scope covers.
pub fn files<'a>(
    scope: &str,
    config: &Config,
    paths: impl IntoIterator<Item = &'a str>,
) -> Result<BTreeSet<String>, String> {
    let matchers: Vec<_> = globs(scope, config)?
        .iter()
        .map(|g| compile_glob(g, scope))
        .collect::<Result<_, _>>()
        .map_err(|e| e.to_string())?;
    Ok(paths.into_iter().filter(|p| matchers.iter().any(|m| m.is_match(p))).map(str::to_string).collect())
}
