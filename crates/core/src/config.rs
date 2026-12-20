use std::collections::BTreeMap;
use std::path::Path;

use serde::Deserialize;

use crate::dialect::Dialect;
use crate::level::Level;

pub const FILE_NAME: &str = "archagent.toml";

#[derive(Debug, thiserror::Error)]
pub enum ConfigError {
    // The message tells the cause, so it is not also the source: `{:#}` would print it twice.
    #[error("cannot read {path}: {cause}")]
    Read { path: String, cause: std::io::Error },
    #[error("invalid {path}: {cause}")]
    Parse { path: String, cause: toml::de::Error },
    #[error("invalid glob {glob:?} in {owner}: {cause}")]
    Glob { glob: String, owner: String, cause: globset::Error },
    #[error("unknown Markdown feature {feature:?} in {owner}")]
    Feature { feature: String, owner: String },
}

/// `archagent.toml`, as committed in the repository.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Config {
    #[serde(default)]
    pub repo: RepoConfig,
    #[serde(default)]
    pub modules: BTreeMap<String, ModuleSetting>,
    #[serde(default, rename = "view")]
    pub views: Vec<ViewConfig>,
    #[serde(default, rename = "layer")]
    pub layers: Vec<LayerConfig>,
    #[serde(default, rename = "context")]
    pub contexts: Vec<ContextConfig>,
    #[serde(default, rename = "signature")]
    pub signatures: Vec<SignatureConfig>,
    #[serde(default)]
    pub delivery: DeliveryConfig,
    #[serde(default)]
    pub check: CheckConfig,
    #[serde(default)]
    pub claims: ClaimsConfig,
    #[serde(default, rename = "markdown")]
    pub markdown: Vec<MarkdownConfig>,
}

/// `[[markdown]]`: how the documents under `paths` are rendered.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MarkdownConfig {
    pub paths: Vec<String>,
    #[serde(default)]
    pub dialect: Option<Dialect>,
    /// Feature IDs that may be used here, whatever the dialect shows.
    #[serde(default)]
    pub allow: Vec<String>,
    /// Feature IDs that may not; this beats `allow`.
    #[serde(default)]
    pub deny: Vec<String>,
}

/// `[claims]`: what happens when an edit falls in another session's claim (ADR 18).
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ClaimsConfig {
    #[serde(default)]
    pub on_conflict: OnConflict,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OnConflict {
    /// The user decides, in a permission prompt; once allowed, both sessions share the scope.
    #[default]
    Ask,
    /// The edit is refused; the agents agree between them first.
    Deny,
}

/// `[check]`: how checks gate.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CheckConfig {
    /// Honour `Archagent-Accept: <key>` commit trailers. Read from the original side of a check only.
    #[serde(default)]
    pub accept_trailers: bool,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RepoConfig {
    /// Branch that `base` is the merge-base with.
    #[serde(default = "default_target")]
    pub target: String,
}

impl Default for RepoConfig {
    fn default() -> Self {
        Self { target: default_target() }
    }
}

fn default_target() -> String {
    "main".into()
}

/// A module level, or a table with a level and module parameters.
#[derive(Debug, Clone, Deserialize)]
#[serde(untagged)]
pub enum ModuleSetting {
    Level(Level),
    Table {
        level: Option<Level>,
        #[serde(flatten)]
        params: toml::Table,
    },
}

impl ModuleSetting {
    pub fn level(&self) -> Option<Level> {
        match self {
            ModuleSetting::Level(level) => Some(*level),
            ModuleSetting::Table { level, .. } => *level,
        }
    }

    pub fn params(&self) -> Option<&toml::Table> {
        match self {
            ModuleSetting::Level(_) => None,
            ModuleSetting::Table { params, .. } => Some(params),
        }
    }
}

/// A static view: module settings for the paths it matches.
#[derive(Debug, Clone, Deserialize)]
pub struct ViewConfig {
    pub name: String,
    pub paths: Vec<String>,
    #[serde(flatten)]
    pub modules: BTreeMap<String, ModuleSetting>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LayerConfig {
    pub name: String,
    pub paths: Vec<String>,
    /// Layers this layer may import. Its own layer is always allowed.
    #[serde(default)]
    pub may_import: Vec<String>,
    /// Package globs this layer must not import, for example `express` or `@prisma/*`.
    #[serde(default)]
    pub deny_packages: Vec<String>,
}

/// `[[context]]`: a bounded context, inside which a name has one meaning.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ContextConfig {
    pub name: String,
    pub paths: Vec<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SignatureConfig {
    pub name: String,
    pub same: Vec<String>,
    #[serde(default)]
    pub differ: Vec<String>,
    #[serde(default)]
    pub fix: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DeliveryConfig {
    #[serde(default = "default_budget")]
    pub budget: usize,
}

impl Default for DeliveryConfig {
    fn default() -> Self {
        Self { budget: default_budget() }
    }
}

fn default_budget() -> usize {
    3
}

impl Config {
    pub fn parse(text: &str, path: &str) -> Result<Self, ConfigError> {
        toml::from_str(text).map_err(|cause| ConfigError::Parse { path: path.into(), cause })
    }

    /// Reads `archagent.toml` from `root`. A missing file gives the default config.
    pub fn load(root: &Path) -> Result<Self, ConfigError> {
        let path = root.join(FILE_NAME);
        match std::fs::read_to_string(&path) {
            Ok(text) => Self::parse(&text, &path.display().to_string()),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Self::default()),
            Err(cause) => Err(ConfigError::Read { path: path.display().to_string(), cause }),
        }
    }
}

#[cfg(test)]
mod tests;
