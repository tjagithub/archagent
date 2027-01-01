//! Rules over the facts of one snapshot: layers, import cycles, complexity and overlap signatures.

mod aliases;
pub mod axes;
mod complexity;
mod coupling;
mod crossing;
mod cycles;
mod dialect;
mod graph;
mod kinds;
mod layers;
mod links;
mod package_paths;
mod packages;
mod rust_paths;
mod signatures;
mod specifier;
mod structure;
mod unresolved;

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use archagent_core::config::ConfigError;
use archagent_core::contexts::Contexts;
use archagent_core::dialect::Site;
use archagent_core::facts::FileFacts;
use archagent_core::moves::Groups;
use archagent_core::{Finding, Level, Policy};
use serde::{Deserialize, Serialize};

pub use crossing::{ANY_CROSSING, Boundary, Loose, covered, findings, unavailable, unchecked};
pub use graph::{Graph, resolve};
pub use links::missing_link;
pub use unresolved::missing_target;

/// Modules that judge an edit before it is written; see `gate`.
pub const GATED: [&str; 3] = ["layers", "markdown:dialect", "package-paths"];

/// The modules that are not signatures, and what each reports.
const BUILT_IN: [(&str, &str); 18] = [
    ("markdown:adr", "a decision record without context, decision, consequences or status, or with a number twice"),
    ("markdown:agent-file", "a CLAUDE.md or AGENTS.md with frontmatter, which is read as text, or too long"),
    ("markdown:llms", "an llms.txt that does not start with an H1 or whose list items are not links"),
    ("complexity", "a function that is too complex to read easily"),
    ("coupling", "an import between files that different rule files judge"),
    ("cycles", "files that import each other in a loop"),
    ("layers", "an import that the layer list does not allow"),
    ("markdown:changelog", "a CHANGELOG.md heading that Keep a Changelog does not allow"),
    ("markdown:dialect", "Markdown syntax that the file's renderer does not show"),
    ("markdown:links", "a link, anchor or `@path` import that leads nowhere"),
    ("markdown:site", "a Jekyll post that is not built, or a date that is not one"),
    ("markdown:template", "a CODE_OF_CONDUCT.md or LICENSE that still holds a template blank"),
    ("markdown:skill", "a SKILL.md whose frontmatter lacks a sound name or description"),
    ("markdown:structure", "frontmatter that does not parse, not one H1, or a skipped heading level"),
    ("package-paths", "a relative import into another workspace package"),
    ("type-cycles", "files that import each other in a loop, but only through types"),
    (ANY_CROSSING, "an `any` that enters a path from another layer, a package, a global or a caller"),
    ("unresolved", "an import of a file that does not exist"),
];

/// Where an import leads.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Target {
    File(String),
    Package(String),
    /// A path in the repository where no source file is.
    Missing(String),
    Unresolved,
}

/// Facts per path for one snapshot.
#[derive(Debug, Clone, Default)]
pub struct Analysis {
    pub files: BTreeMap<String, Arc<FileFacts>>,
    pub docs: BTreeMap<String, Arc<FileFacts>>,
    /// Every path that no code adapter reads, documents included.
    pub others: Arc<BTreeSet<String>>,
    /// Who renders the documents.
    pub site: Site,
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
    /// The files of each import cycle, by finding key.
    pub groups: Groups,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ModuleInfo {
    pub name: String,
    /// Level at the repository root, before views.
    pub level: Level,
    /// What the module reports.
    pub about: String,
    pub requires: Vec<String>,
    /// Why the module produces nothing, when it does not run.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub inactive: Option<String>,
}

#[hotpath::measure]
pub fn evaluate(analysis: &Analysis, policy: &Policy) -> Result<Evaluation, ConfigError> {
    let mut graph = Graph::build(analysis);
    graph.contexts =
        Contexts::new(analysis.files.keys().map(String::as_str), &policy.config.contexts, &policy.config.folders)?;
    let mut eval = Evaluation::default();
    eval.findings.extend(complexity::check(analysis, policy));
    eval.findings.extend(layers::check(&graph, policy)?);
    eval.findings.extend(coupling::check(&graph, policy));
    let (cycles, groups) = cycles::check(&graph, policy);
    eval.findings.extend(cycles);
    eval.groups = groups;
    eval.findings.extend(unresolved::check(&graph, analysis, policy));
    eval.findings.extend(package_paths::check(analysis, policy));
    eval.findings.extend(dialect::check(analysis, policy));
    eval.findings.extend(links::check(analysis, policy));
    eval.findings.extend(structure::check(analysis, policy));
    eval.findings.extend(kinds::check_skill(analysis, policy));
    eval.findings.extend(kinds::check_changelog(analysis, policy));
    eval.findings.extend(kinds::check_adr(analysis, policy));
    eval.findings.extend(kinds::check_agent_file(analysis, policy));
    eval.findings.extend(kinds::check_llms(analysis, policy));
    eval.findings.extend(kinds::check_site(analysis, policy));
    eval.findings.extend(kinds::check_template(analysis, policy));
    let (findings, notices) = signatures::check(analysis, &graph, policy);
    eval.findings.extend(findings);
    eval.notices.extend(notices);
    eval.findings.sort_by(|a, b| a.key.cmp(&b.key));
    Ok(eval)
}

/// The rules of `GATED` only: what one edit can settle. A missing file or a cycle may be a step of a larger change.
#[hotpath::measure]
pub fn gate(analysis: &Analysis, policy: &Policy) -> Result<Vec<Finding>, ConfigError> {
    let mut findings = layers::check(&Graph::build(analysis), policy)?;
    findings.extend(package_paths::check(analysis, policy));
    findings.extend(dialect::check(analysis, policy));
    // Broken frontmatter is settled by the written text too; the other structure rules may not be yet.
    findings.extend(structure::check(analysis, policy).into_iter().filter(|f| f.key.ends_with(":frontmatter#1")));
    Ok(findings)
}

pub fn modules(policy: &Policy) -> Vec<ModuleInfo> {
    let root = |name: &str| policy.effective(name, "").level;
    let mut out: Vec<ModuleInfo> = BUILT_IN
        .iter()
        .map(|(name, about)| ModuleInfo {
            name: (*name).into(),
            level: root(name),
            about: (*about).into(),
            requires: vec![],
            inactive: match *name {
                "layers" if policy.config.layers.is_empty() => Some("no [[layer]] blocks in archagent.toml".into()),
                ANY_CROSSING if policy.config.types.typescript.is_none() => {
                    Some("no [types] typescript version in archagent.toml".into())
                }
                "coupling" if policy.config.folders.is_empty() => Some("no folder has its own archagent.toml".into()),
                _ => None,
            },
        })
        .collect();
    for sig in signatures::effective_signatures(policy) {
        let name = format!("signature:{}", sig.name);
        let mut requires: Vec<String> = sig.same.iter().chain(&sig.differ).map(|a| format!("axis:{a}")).collect();
        requires.dedup();
        let missing = signatures::missing_axes(&sig);
        let inactive = (!missing.is_empty()).then(|| format!("needs unavailable axes: {}", missing.join(", ")));
        out.push(ModuleInfo { level: root(&name), name, about: signatures::about(&sig), requires, inactive });
    }
    out
}

#[cfg(test)]
mod homonyms {
    mod tests;
}
#[cfg(test)]
mod tests;
