//! A snapshot of the repository as a file system layer over the disk, and what it takes to type it.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde::Serialize;
use serde_json::Value;

/// What differs from the disk. The server ignores a path through a link, so every path is canonical.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Layer {
    pub files: BTreeMap<PathBuf, String>,
    #[serde(rename = "removedPaths")]
    pub removed: Vec<PathBuf>,
}

impl Layer {
    pub fn is_empty(&self) -> bool {
        self.files.is_empty() && self.removed.is_empty()
    }
}

/// Files that can change a type: sources, declarations and JSON.
pub fn is_type_input(path: &str) -> bool {
    let extension = Path::new(path).extension().and_then(|e| e.to_str()).unwrap_or("");
    extension == "json" || crate::EXTENSIONS.contains(&extension)
}

/// The files a config file at the repository path `path` extends by a relative path, from the same repository.
pub fn extended(path: &str, text: &str) -> Vec<String> {
    let extends = crate::tsconfig::analyze(text).tsconfig.map(|c| c.extends).unwrap_or_default();
    extends.iter().filter(|e| e.starts_with('.')).filter_map(|e| join(path, e)).collect()
}

/// `to` as written in the file `from`; none when it leaves the repository.
fn join(from: &str, to: &str) -> Option<String> {
    let mut parts: Vec<&str> = from.split('/').collect();
    parts.pop();
    for part in to.split('/') {
        match part {
            "." | "" => {}
            ".." => {
                parts.pop()?;
            }
            _ => parts.push(part),
        }
    }
    let joined = parts.join("/");
    Some(if joined.ends_with(".json") { joined } else { format!("{joined}.json") })
}

/// The packages a `package.json` in `folder` declares that no `node_modules` up to `root` holds. TypeScript
/// would type their imports as `any`. Optional and peer packages may be absent.
pub fn missing_packages(root: &Path, folder: &Path, manifest: &str) -> Vec<String> {
    let Ok(manifest) = serde_json::from_str::<Value>(manifest) else { return vec![] };
    let names = |key| manifest.get(key).and_then(Value::as_object).into_iter().flat_map(|m| m.keys());
    let optional: Vec<&String> = names("optionalDependencies").collect();
    let installed = |name: &str| {
        folder.ancestors().take_while(|a| a.starts_with(root)).any(|a| a.join("node_modules").join(name).exists())
    };
    let declared = names("dependencies").chain(names("devDependencies"));
    declared.filter(|n| !optional.contains(n) && !installed(n)).cloned().collect()
}
