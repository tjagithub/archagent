//! What TypeScript's server is told to see: a snapshot as a layer over the worktree on disk (ADR 20).

use std::collections::{BTreeMap, BTreeSet};

use archagent_lang_ts::is_tsconfig;
use archagent_lang_ts::server::{Layer, extended, is_type_input, missing_packages};
use archagent_snapshot::{File, Snapshot, Spec};

use crate::{Engine, Result};

#[cfg(test)]
mod tests;

/// The paths of `view` that the disk holds otherwise, and the paths of the disk that `view` lacks.
fn differences<'a>(view: &'a BTreeMap<String, File>, disk: &'a BTreeMap<String, File>) -> (Vec<&'a str>, Vec<&'a str>) {
    let changed = view.iter().filter(|(p, f)| disk.get(*p).is_none_or(|d| d.blob != f.blob));
    let removed = disk.keys().filter(|p| !view.contains_key(*p));
    (changed.map(|(p, _)| p.as_str()).collect(), removed.map(String::as_str).collect())
}

impl Engine {
    /// `target` as a layer over the disk. With `configs`, its config files give way to those of that snapshot.
    pub fn layer(&self, target: &Spec, configs: Option<&Spec>) -> Result<Layer> {
        let take = |spec: &Spec| self.repo.snapshot(spec, &is_type_input);
        let (disk, mut view) = (take(&Spec::Worktree)?, take(target)?);
        let mut other = Snapshot::default();
        if let Some(spec) = configs {
            other = take(spec)?;
            let names = self.config_files(&other)?;
            view.files.retain(|p, _| !is_tsconfig(p));
            view.files.extend(names.iter().filter_map(|p| Some((p.clone(), other.files.get(p)?.clone()))));
        }
        let (changed, removed) = differences(&view.files, &disk.files);
        let at = |path: &str| self.repo.root.join(path);
        let mut layer = Layer { removed: removed.iter().map(|p| at(p)).collect(), ..Layer::default() };
        let from_other = |p: &&str| other.files.get(*p).is_some_and(|f| view.files[*p].blob == f.blob);
        let (theirs, ours): (Vec<&str>, Vec<&str>) = changed.into_iter().partition(from_other);
        for (snapshot, paths) in [(&other, theirs), (&view, ours)] {
            self.repo.contents(snapshot, &paths, &mut |path, _, text| {
                layer.files.insert(at(path), text.to_string());
            })?;
        }
        Ok(layer)
    }

    /// The `tsconfig` files of `snapshot` and the files they extend.
    fn config_files(&self, snapshot: &Snapshot) -> Result<BTreeSet<String>> {
        let mut found = BTreeSet::new();
        let mut next: Vec<String> = snapshot.files.keys().filter(|p| is_tsconfig(p)).cloned().collect();
        while !next.is_empty() {
            next.retain(|p| snapshot.files.contains_key(p) && found.insert(p.clone()));
            let paths: Vec<&str> = next.iter().map(String::as_str).collect();
            let mut more = Vec::new();
            self.repo.contents(snapshot, &paths, &mut |path, _, text| more.extend(extended(path, text)))?;
            next = more;
        }
        Ok(found)
    }

    /// The declared packages that are not installed, each with the manifest that names it. Types are then
    /// unavailable. The worktree's manifests alone count: both sides are typed against what is installed.
    pub fn missing_packages(&self) -> Result<Vec<(String, String)>> {
        let manifest = |p: &str| p.rsplit('/').next() == Some("package.json");
        let snapshot = self.repo.snapshot(&Spec::Worktree, &manifest)?;
        let paths: Vec<&str> = snapshot.files.keys().map(String::as_str).collect();
        let mut missing = Vec::new();
        self.repo.contents(&snapshot, &paths, &mut |path, _, text| {
            let folder = self.repo.root.join(path);
            let folder = folder.parent().unwrap_or(&self.repo.root);
            let names = missing_packages(&self.repo.root, folder, text);
            missing.extend(names.into_iter().map(|name| (path.to_string(), name)));
        })?;
        Ok(missing)
    }
}
