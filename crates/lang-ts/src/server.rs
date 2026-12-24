//! TypeScript's own API server (`tsc --api`) as a child process: types for rules that ask for them (ADR 20).

mod binary;
mod error;
mod frame;
mod layer;
mod memory;
mod query;
mod rpc;
#[cfg(test)]
mod tests;

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use serde::Deserialize;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};

pub use binary::locate;
pub use error::{Limits, Refusal, ServerError};
pub use layer::{Layer, extended, is_type_input, missing_packages};
pub use query::Looseness;
use rpc::Rpc;

/// A running server; dropping it stops the child.
pub struct Server(Rpc);

/// The server's view of the files at one time, with the projects opened in it.
#[derive(Debug)]
pub struct Snapshot {
    id: u64,
    pub projects: Vec<Project>,
}

#[derive(Debug, Clone)]
pub struct Project {
    pub handle: u64,
    pub config: Option<PathBuf>,
    references: Vec<PathBuf>,
}

/// A type; `id` means something only in the project that gave it.
#[derive(Debug, Clone, Copy, Deserialize)]
pub struct Type {
    pub id: u64,
    pub flags: u64,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ProjectAnswer {
    handle: u64,
    config_file_name: Option<PathBuf>,
    #[serde(default)]
    parsed_command_line: CommandLine,
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
struct CommandLine {
    project_references: Option<Vec<Reference>>,
}

#[derive(Deserialize)]
struct Reference {
    path: PathBuf,
}

#[derive(Deserialize)]
struct SnapshotAnswer {
    snapshot: u64,
    projects: Vec<ProjectAnswer>,
}

impl From<ProjectAnswer> for Project {
    fn from(p: ProjectAnswer) -> Self {
        let references = p.parsed_command_line.project_references.unwrap_or_default();
        Self {
            handle: p.handle,
            config: p.config_file_name,
            references: references.into_iter().map(|r| r.path).collect(),
        }
    }
}

fn decode<T: DeserializeOwned>(method: &'static str, value: Value) -> Result<T, ServerError> {
    serde_json::from_value(value).map_err(|e| ServerError::Answer { method, cause: e.to_string() })
}

/// The server ignores a path through a link, such as `/var` on macOS.
fn canonical(path: &Path) -> PathBuf {
    path.canonicalize().unwrap_or_else(|_| path.into())
}

/// The config file a reference names: the file itself, or `tsconfig.json` in the folder it names.
fn referenced(path: &Path) -> PathBuf {
    canonical(&if path.is_dir() { path.join("tsconfig.json") } else { path.into() })
}

impl Server {
    /// Starts a binary that [`locate`] allowed. It never gets `--runExternalCode`.
    pub fn start(binary: &Path, root: &Path, limits: Limits) -> Result<Self, ServerError> {
        let mut rpc = Rpc::spawn(binary, &["--api", "--async"], &canonical(root), limits)?;
        rpc.call("initialize", Value::Null)?;
        Ok(Self(rpc))
    }

    /// A new snapshot of the disk under `layer`, with these config files and every project they reference.
    pub fn open(&mut self, configs: &[PathBuf], layer: &Layer) -> Result<Snapshot, ServerError> {
        let mut open: BTreeSet<PathBuf> = configs.iter().map(|c| canonical(c)).collect();
        loop {
            let mut params = json!({ "openProjects": open });
            if !layer.is_empty() {
                params["fileSystem"] = json!(layer);
                params["fileSystem"]["kind"] = "layer".into();
            }
            let answer = self.0.call("createSnapshot", params)?;
            let answer: SnapshotAnswer = decode("createSnapshot", answer)?;
            let snapshot =
                Snapshot { id: answer.snapshot, projects: answer.projects.into_iter().map(Project::from).collect() };
            let known = open.len();
            open.extend(snapshot.projects.iter().flat_map(|p| &p.references).map(|r| referenced(r)));
            if open.len() == known {
                return Ok(snapshot);
            }
            self.release(snapshot)?;
        }
    }

    /// The handle of the project that holds the file.
    pub fn project_of(&mut self, snapshot: &Snapshot, file: &Path) -> Result<Option<u64>, ServerError> {
        const METHOD: &str = "getDefaultProjectForFile";
        let answer = self.0.call(METHOD, json!({ "snapshot": snapshot.id, "file": canonical(file) }))?;
        let project: Option<ProjectAnswer> = decode(METHOD, answer)?;
        Ok(project.map(|p| p.handle))
    }

    pub fn type_at(
        &mut self,
        snapshot: &Snapshot,
        project: u64,
        file: &Path,
        position: u32,
    ) -> Result<Option<Type>, ServerError> {
        const METHOD: &str = "getTypeAtPosition";
        let params =
            json!({ "snapshot": snapshot.id, "project": project, "file": canonical(file), "position": position });
        decode(METHOD, self.0.call(METHOD, params)?)
    }

    /// The type as TypeScript prints it. A new version may word it differently: never put it in a key.
    pub fn type_string(&mut self, snapshot: &Snapshot, project: u64, of: Type) -> Result<String, ServerError> {
        const METHOD: &str = "typeToString";
        let params = json!({ "snapshot": snapshot.id, "project": project, "type": of.id });
        decode(METHOD, self.0.call(METHOD, params)?)
    }

    pub fn release(&mut self, snapshot: Snapshot) -> Result<(), ServerError> {
        self.0.call("release", json!({ "snapshot": snapshot.id }))?;
        Ok(())
    }
}
