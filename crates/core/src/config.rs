use std::collections::BTreeMap;
use std::path::Path;

use serde::Deserialize;

use crate::dialect::Dialect;
use crate::level::Level;
use crate::settings::{self, pick};
pub use crate::settings::{
    Behaviour, CheckConfig, ClaimsConfig, DeliveryConfig, OnConflict, Origin, Setting, TypesConfig, UserFile,
};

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
    #[error("invalid environment: {0}")]
    Env(String),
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
    #[serde(default)]
    pub types: TypesConfig,
    #[serde(default, rename = "markdown")]
    pub markdown: Vec<MarkdownConfig>,
    /// The folders that have an `archagent.toml` of their own.
    #[serde(skip)]
    pub folders: Vec<String>,
    /// The user file and the environment, which the repository's own settings override or fill.
    #[serde(skip)]
    pub user: Behaviour,
    #[serde(skip)]
    pub env: Behaviour,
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
    /// The folder whose `archagent.toml` declares the block; empty for the root file.
    #[serde(skip)]
    pub scope: String,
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
    /// The folder whose `archagent.toml` declares the view; empty for the root file.
    #[serde(skip)]
    pub scope: String,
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
    /// The folder whose `archagent.toml` declares the layer; empty for the root file.
    #[serde(skip)]
    pub scope: String,
}

/// `[[context]]`: a bounded context, inside which a name has one meaning.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ContextConfig {
    pub name: String,
    pub paths: Vec<String>,
    /// The folder whose `archagent.toml` declares the context; empty for the root file.
    #[serde(skip)]
    pub scope: String,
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

impl Config {
    pub fn parse(text: &str, path: &str) -> Result<Self, ConfigError> {
        toml::from_str(text).map_err(|cause| ConfigError::Parse { path: path.into(), cause })
    }

    /// Reads `archagent.toml` from `root`, with the user file and the environment as layers around it.
    /// A missing file gives the default config.
    pub fn load(root: &Path) -> Result<Self, ConfigError> {
        let path = root.join(FILE_NAME);
        let config = match std::fs::read_to_string(&path) {
            Ok(text) => Self::parse(&text, &path.display().to_string())?,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Self::default(),
            Err(cause) => return Err(ConfigError::Read { path: path.display().to_string(), cause }),
        };
        config.with_layers()
    }

    /// Adds the user file and the environment as layers around the settings of the repository.
    pub fn with_layers(mut self) -> Result<Self, ConfigError> {
        self.user = user_file()?.behaviour;
        self.env = settings::from_env(|k| std::env::var(k).ok().filter(|v| !v.is_empty())).map_err(ConfigError::Env)?;
        Ok(self)
    }

    pub fn on_conflict(&self) -> Setting<OnConflict> {
        let at = |o, b: &Behaviour| (o, b.claims.on_conflict);
        pick(
            OnConflict::Ask,
            [at(Origin::User, &self.user), at(Origin::Repository, &self.own()), at(Origin::Environment, &self.env)],
        )
    }

    pub fn budget(&self) -> Setting<usize> {
        let at = |o, b: &Behaviour| (o, b.delivery.budget);
        pick(3, [at(Origin::User, &self.user), at(Origin::Repository, &self.own()), at(Origin::Environment, &self.env)])
    }

    pub fn accept_trailers(&self) -> Setting<bool> {
        let at = |o, b: &Behaviour| (o, b.check.accept_trailers);
        pick(
            false,
            [at(Origin::User, &self.user), at(Origin::Repository, &self.own()), at(Origin::Environment, &self.env)],
        )
    }

    /// What `archagent.toml` itself sets.
    fn own(&self) -> Behaviour {
        Behaviour { claims: self.claims.clone(), delivery: self.delivery.clone(), check: self.check.clone() }
    }
}

/// The user file; none, or a missing one, gives the defaults.
pub fn user_file() -> Result<UserFile, ConfigError> {
    let Some(path) = settings::user_file_path() else { return Ok(UserFile::default()) };
    match std::fs::read_to_string(&path) {
        Ok(text) => {
            toml::from_str(&text).map_err(|cause| ConfigError::Parse { path: path.display().to_string(), cause })
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(UserFile::default()),
        Err(cause) => Err(ConfigError::Read { path: path.display().to_string(), cause }),
    }
}

#[cfg(test)]
mod tests;
