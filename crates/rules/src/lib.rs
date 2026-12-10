//! Rules over the facts of one snapshot: layers, import cycles, complexity and overlap signatures.

mod aliases;
pub mod axes;
mod complexity;
mod cycles;
mod graph;
mod layers;
mod packages;
mod rust_paths;
mod signatures;
mod specifier;

use std::collections::BTreeMap;
use std::sync::Arc;

use archagent_core::config::ConfigError;
use archagent_core::contexts::Contexts;
use archagent_core::facts::FileFacts;
use archagent_core::{Finding, Level, Policy};
use serde::{Deserialize, Serialize};

pub use graph::{Graph, resolve};

/// Where an import leads.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Target {
    File(String),
    Package(String),
    Unresolved,
}

/// Facts per path for one snapshot.
#[derive(Debug, Clone, Default)]
pub struct Analysis {
    pub files: BTreeMap<String, Arc<FileFacts>>,
}

/// Something the user should know about the configuration, sent once.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Notice {
    pub module: String,
    pub message: String,
}

#[derive(Debug, Clone, Default)]
pub struct Evaluation {
    pub findings: Vec<Finding>,
    pub notices: Vec<Notice>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ModuleInfo {
    pub name: String,
    /// Level at the repository root, before views.
    pub level: Level,
    pub requires: Vec<String>,
    /// Why the module produces nothing, when it does not run.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub inactive: Option<String>,
}

#[hotpath::measure]
pub fn evaluate(analysis: &Analysis, policy: &Policy) -> Result<Evaluation, ConfigError> {
    let mut graph = Graph::build(analysis);
    graph.contexts = Contexts::new(analysis.files.keys().map(String::as_str), &policy.config.contexts)?;
    let mut eval = Evaluation::default();
    eval.findings.extend(complexity::check(analysis, policy));
    eval.findings.extend(layers::check(&graph, policy)?);
    eval.findings.extend(cycles::check(&graph, policy));
    let (findings, notices) = signatures::check(analysis, &graph, policy);
    eval.findings.extend(findings);
    eval.notices.extend(notices);
    eval.findings.sort_by(|a, b| a.key.cmp(&b.key));
    Ok(eval)
}

pub fn modules(policy: &Policy) -> Vec<ModuleInfo> {
    let root = |name: &str| policy.effective(name, "", Level::Warn).level;
    let mut out = vec![
        ModuleInfo { name: "complexity".into(), level: root("complexity"), requires: vec![], inactive: None },
        ModuleInfo { name: "cycles".into(), level: root("cycles"), requires: vec![], inactive: None },
        ModuleInfo {
            name: "layers".into(),
            level: root("layers"),
            requires: vec![],
            inactive: policy.config.layers.is_empty().then(|| "no [[layer]] blocks in archagent.toml".into()),
        },
    ];
    for sig in signatures::effective_signatures(policy) {
        let name = format!("signature:{}", sig.name);
        let mut requires: Vec<String> = sig.same.iter().chain(&sig.differ).map(|a| format!("axis:{a}")).collect();
        requires.dedup();
        let missing = signatures::missing_axes(&sig);
        let inactive = (!missing.is_empty()).then(|| format!("needs unavailable axes: {}", missing.join(", ")));
        out.push(ModuleInfo { level: root(&name), name, requires, inactive });
    }
    out
}

#[cfg(test)]
mod homonyms {
    mod tests;
}
#[cfg(test)]
mod tests;
