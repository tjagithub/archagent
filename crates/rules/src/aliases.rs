//! Import aliases: tsconfig `paths` and `baseUrl`, and `package.json` `imports` (`#x`).
//! A file uses the nearest `tsconfig.json` or `jsconfig.json` above it, as editors do.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use archagent_core::facts::FileFacts;

use crate::specifier::{capture, data_file, join, normalize, parent, probe};

type Subpaths = [(String, Vec<String>)];
/// Extends chains longer than this are cut, which also stops a loop.
const MAX_EXTENDS: usize = 8;

#[cfg(test)]
mod tests;

pub struct Aliases<'a> {
    files: &'a BTreeMap<String, Arc<FileFacts>>,
}

/// One tsconfig with its extends chain applied.
#[derive(Default)]
struct Effective<'a> {
    base_url: Option<String>,
    /// The mapping, and the directory of the config that sets it.
    paths: Option<(&'a Subpaths, String)>,
}

/// The pattern that matches `spec`: an exact key first, else the longest prefix before `*`, as TypeScript picks.
fn best<'p, 's>(patterns: &'p Subpaths, spec: &'s str) -> Option<(&'s str, &'p [String])> {
    let matched = patterns.iter().filter_map(|(key, targets)| Some((capture(key, spec)?, key, targets)));
    let (star, _, targets) = matched.max_by_key(|(_, key, _)| (!key.contains('*'), key.find('*')))?;
    Some((star, targets))
}

impl<'a> Aliases<'a> {
    pub fn new(files: &'a BTreeMap<String, Arc<FileFacts>>) -> Self {
        Self { files }
    }

    /// The file a bare specifier names through the importer's tsconfig or its package's `imports`.
    pub fn resolve(&self, importer: &str, spec: &str, files: &BTreeSet<&str>) -> Option<String> {
        if spec.starts_with('#') {
            self.subpath_import(importer, spec, files)
        } else {
            self.ts_paths(importer, spec, files)
        }
    }

    /// The closest of `names` in the importer's directory or above it.
    fn nearest(&self, importer: &str, names: &[&str]) -> Option<&'a str> {
        let mut dir = parent(importer);
        loop {
            if let Some((path, _)) = names.iter().find_map(|n| self.files.get_key_value(&join(dir, n))) {
                return Some(path);
            }
            if dir.is_empty() {
                return None;
            }
            dir = parent(dir);
        }
    }

    fn effective(&self, config: &str) -> Effective<'a> {
        let mut eff = Effective::default();
        let mut stack = vec![config.to_string()];
        for _ in 0..MAX_EXTENDS {
            let Some(path) = stack.pop() else { break };
            let Some(cfg) = self.files.get(&path).and_then(|f| f.tsconfig.as_ref()) else { continue };
            let dir = parent(&path);
            if eff.base_url.is_none() {
                eff.base_url = cfg.base_url.as_ref().and_then(|b| normalize(&join(dir, b)));
            }
            if eff.paths.is_none() {
                eff.paths = cfg.paths.as_deref().map(|p| (p, dir.to_string()));
            }
            // Later entries of an `extends` list win, so they are popped first. Package configs are not read.
            stack.extend(cfg.extends.iter().filter(|e| e.starts_with('.')).filter_map(|e| self.config_at(dir, e)));
        }
        eff
    }

    fn config_at(&self, dir: &str, extends: &str) -> Option<String> {
        let path = normalize(&join(dir, extends))?;
        if self.files.contains_key(&path) { Some(path) } else { Some(format!("{path}.json")) }
    }

    fn ts_paths(&self, importer: &str, spec: &str, files: &BTreeSet<&str>) -> Option<String> {
        let config = self.nearest(importer, &["tsconfig.json", "jsconfig.json"])?;
        let eff = self.effective(config);
        if let Some((paths, dir)) = &eff.paths
            && let Some((star, targets)) = best(paths, spec)
        {
            let base = eff.base_url.as_deref().unwrap_or(dir);
            let bases: Vec<String> = targets.iter().map(|t| join(base, &t.replace('*', star))).collect();
            let found = bases.iter().find_map(|b| probe(b, files));
            if let Some(found) = found.or_else(|| data_file(bases.first()?)) {
                return Some(found);
            }
        }
        probe(&join(eff.base_url.as_deref()?, spec), files)
    }

    /// Where an alias leads when no file is there. Only an alias that cannot name an npm package (`@/x`, `~/x`, `#x`)
    /// and has one target must lead to a file.
    pub fn missing(&self, importer: &str, spec: &str) -> Option<String> {
        if spec.strip_prefix('@').unwrap_or(spec).starts_with(|c: char| c.is_ascii_alphanumeric()) {
            return None;
        }
        let eff;
        let (patterns, base) = if spec.starts_with('#') {
            let manifest = self.nearest(importer, &["package.json"])?;
            (self.files.get(manifest)?.subpath_imports.as_slice(), parent(manifest))
        } else {
            eff = self.effective(self.nearest(importer, &["tsconfig.json", "jsconfig.json"])?);
            let (paths, dir) = eff.paths.as_ref()?;
            (*paths, eff.base_url.as_deref().unwrap_or(dir))
        };
        let (star, targets) = best(patterns, spec)?;
        let [target] = targets else { return None };
        if spec.starts_with('#') && !target.starts_with("./") {
            return None;
        }
        normalize(&join(base, &target.replace('*', star)))
    }

    /// Node reads `imports` from the nearest `package.json` only; targets that name packages are skipped.
    fn subpath_import(&self, importer: &str, spec: &str, files: &BTreeSet<&str>) -> Option<String> {
        let manifest = self.nearest(importer, &["package.json"])?;
        let (star, targets) = best(&self.files.get(manifest)?.subpath_imports, spec)?;
        let local = targets.iter().filter(|t| t.starts_with("./"));
        local.into_iter().find_map(|t| probe(&join(parent(manifest), &t.replace('*', star)), files))
    }
}
