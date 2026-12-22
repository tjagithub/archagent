//! Which bounded context a file belongs to. A name should have one meaning inside a context.

use std::collections::{BTreeMap, BTreeSet};

use globset::GlobMatcher;

use crate::config::{ConfigError, ContextConfig};
use crate::scope;
use crate::view::{compile_glob, specificity};

/// File → context: a `[[context]]` name, else the directory of the nearest package or crate, with a final `/`.
#[derive(Debug, Default)]
pub struct Contexts(BTreeMap<String, String>);

type Globs<'c> = (&'c ContextConfig, Vec<(GlobMatcher, usize)>);

fn compile(config: &ContextConfig) -> Result<Globs<'_>, ConfigError> {
    let owner = format!("context {}", config.name);
    let globs = config.paths.iter().map(|p| Ok((compile_glob(p, &owner)?, specificity(p))));
    Ok((config, globs.collect::<Result<_, ConfigError>>()?))
}

/// The context of the path's rule file whose matching glob has the longest literal prefix.
fn configured<'c>(contexts: &[Globs<'c>], owner: &str, path: &str) -> Option<&'c str> {
    contexts
        .iter()
        .filter(|(config, _)| config.scope == owner)
        .filter_map(|(config, globs)| {
            let best = globs.iter().filter(|(m, _)| m.is_match(path)).map(|(_, s)| *s).max();
            best.map(|s| (s, config.name.as_str()))
        })
        .max_by_key(|(s, _)| *s)
        .map(|(_, name)| name)
}

fn parent(path: &str) -> &str {
    path.rsplit_once('/').map_or("", |(dir, _)| dir)
}

fn package<'p>(packages: &BTreeSet<&str>, path: &'p str) -> &'p str {
    let mut dir = parent(path);
    while !dir.is_empty() && !packages.contains(dir) {
        dir = parent(dir);
    }
    dir
}

fn is_manifest(path: &str) -> bool {
    matches!(path.rsplit('/').next(), Some("package.json" | "Cargo.toml"))
}

impl Contexts {
    pub fn new<'a>(
        paths: impl IntoIterator<Item = &'a str, IntoIter: Clone>,
        config: &[ContextConfig],
        folders: &[String],
    ) -> Result<Self, ConfigError> {
        let paths = paths.into_iter();
        let contexts = config.iter().map(compile).collect::<Result<Vec<_>, _>>()?;
        let packages = paths.clone().filter(|p| is_manifest(p)).map(parent).collect();
        let context = |path: &str| match configured(&contexts, scope::owner(folders, path), path) {
            Some(name) => name.to_string(),
            None => format!("{}/", package(&packages, path)),
        };
        Ok(Self(paths.map(|p| (p.to_string(), context(p))).collect()))
    }

    pub fn of(&self, path: &str) -> Option<&str> {
        self.0.get(path).map(String::as_str)
    }

    /// The files of one context.
    pub fn files<'s>(&'s self, context: &str) -> impl Iterator<Item = &'s str> {
        self.0.iter().filter(move |(_, c)| *c == context).map(|(path, _)| path.as_str())
    }
}

#[cfg(test)]
mod tests;
