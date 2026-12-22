//! The rule files of a repository: the root `archagent.toml` and those of folders (ADR 19).

use std::collections::BTreeMap;
use std::path::Path;

use archagent_core::Config;
use archagent_core::config::{ConfigError, FILE_NAME};
use archagent_core::folder;
use archagent_snapshot::{Repo, Spec, blob_id};

use crate::{Result, baseline};

/// Text of each rule file by its folder, the root's under the empty name.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Rules {
    files: BTreeMap<String, String>,
}

fn is_rule_file(path: &str) -> bool {
    path.rsplit('/').next() == Some(FILE_NAME)
}

fn dir_of(path: &str) -> String {
    path.rsplit_once('/').map_or("", |(d, _)| d).to_string()
}

impl Rules {
    /// The files of the worktree, as they are now.
    pub fn worktree(repo: &Repo) -> Result<Self> {
        let snap = repo.snapshot(&Spec::Worktree, &is_rule_file)?;
        let paths = snap.files.keys().map(String::as_str);
        Ok(Self::read(paths.chain([FILE_NAME]), |p| std::fs::read_to_string(repo.root.join(p)).ok()))
    }

    /// The files of one commit.
    pub fn at(repo: &Repo, rev: &str) -> Result<Self> {
        let snap = repo.snapshot(&Spec::Rev(rev.into()), &is_rule_file)?;
        let paths: Vec<&str> = snap.files.keys().map(String::as_str).chain([FILE_NAME]).collect();
        let mut files = BTreeMap::new();
        for p in paths {
            if let Some(text) = repo.file_at(rev, p)? {
                files.insert(dir_of(p), text);
            }
        }
        Ok(Self { files })
    }

    /// The same files read again from the worktree, and the root one, which may have been written since.
    pub fn reread(&self, root: &Path) -> Self {
        let path = |dir: &str| if dir.is_empty() { FILE_NAME.to_string() } else { format!("{dir}/{FILE_NAME}") };
        let root_file = std::iter::once(FILE_NAME.to_string());
        let paths: Vec<String> = self.files.keys().map(|d| path(d)).chain(root_file).collect();
        Self::read(paths.iter().map(String::as_str), |p| std::fs::read_to_string(root.join(p)).ok())
    }

    fn read<'a>(paths: impl Iterator<Item = &'a str>, text: impl Fn(&str) -> Option<String>) -> Self {
        Self { files: paths.filter_map(|p| text(p).map(|t| (dir_of(p), t))).collect() }
    }

    pub fn is_empty(&self) -> bool {
        self.files.is_empty()
    }

    pub fn root_text(&self) -> Option<&str> {
        self.files.get("").map(String::as_str)
    }

    /// What `policy_id` and `sha` hash: the root text alone, as it was before folders, else every file by its folder.
    fn bytes(&self) -> Vec<u8> {
        match self.files.len() {
            0 => Vec::new(),
            1 if self.files.contains_key("") => self.files[""].clone().into_bytes(),
            _ => self.files.iter().flat_map(|(d, t)| format!("\0{d}\0{t}").into_bytes()).collect(),
        }
    }

    pub fn id(&self) -> String {
        baseline::policy_id(&self.bytes())
    }

    /// The first 8 digits of the git blob ID of the root file; with folder files, of all of them together.
    pub fn sha(&self) -> String {
        blob_id(&self.bytes())[..8].into()
    }

    /// The rules of all files. A missing root file gives the default config; the layers of the user and environment
    /// are not added here.
    pub fn config(&self) -> std::result::Result<Config, ConfigError> {
        let root = match self.root_text() {
            Some(text) => Config::parse(text, FILE_NAME)?,
            None => Config::default(),
        };
        let folders: Vec<(String, String)> =
            self.files.iter().filter(|(d, _)| !d.is_empty()).map(|(d, t)| (d.clone(), t.clone())).collect();
        folder::merge(root, &folders)
    }
}

#[cfg(test)]
mod tests;
