//! Claim scopes (ADR 7): `layer:<name>`, `context:<name>` or a path glob, resolved to the files they cover.

use std::collections::BTreeSet;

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
    let contexts = Contexts::new(paths.iter().copied(), &config.contexts).map_err(|e| e.to_string())?;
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
    if scope.trim().is_empty() {
        return Err("a claim needs a scope".into());
    }
    matching(&[scope.to_string()], scope, &paths)
}
