//! Behaviour settings, which come in layers: the default, the user file, the repository, the environment (ADR 19).

use std::path::PathBuf;

use serde::Deserialize;

/// `[claims]`: what happens when an edit falls in another session's claim (ADR 18).
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ClaimsConfig {
    pub on_conflict: Option<OnConflict>,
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
    pub accept_trailers: Option<bool>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DeliveryConfig {
    pub budget: Option<usize>,
}

/// `[types]` in `archagent.toml`: the repository asks for types (ADR 20).
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TypesConfig {
    /// The exact TypeScript version the rules are written against.
    pub typescript: Option<String>,
}

/// `[types]` in the user file: the native TypeScript binaries of this machine, one per version.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TypesMachine {
    #[serde(default)]
    pub tsc: Vec<PathBuf>,
}

/// The binaries to choose from. A set `ARCHAGENT_TSC` stands alone.
pub fn compilers(user: &TypesMachine, env: Option<PathBuf>) -> Setting<Vec<PathBuf>> {
    match env.filter(|p| !p.as_os_str().is_empty()) {
        Some(path) => Setting { value: vec![path], origin: Origin::Environment },
        None if user.tsc.is_empty() => Setting { value: vec![], origin: Origin::Default },
        None => Setting { value: user.tsc.clone(), origin: Origin::User },
    }
}

/// `[update]`: which binary runs on the machine. Only the user file and the environment may say.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UpdateConfig {
    /// A path or git URL to build from, instead of the releases.
    pub source: Option<String>,
    pub branch: Option<String>,
    pub repo: Option<String>,
}

/// The settings that the user file and a repository both may hold.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Behaviour {
    pub claims: ClaimsConfig,
    pub delivery: DeliveryConfig,
    pub check: CheckConfig,
}

/// `[setup]`: what archagent suggests where a repository has no rules. The user file alone says.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SetupConfig {
    /// Say `archagent: no rules here` at session start. Default: true.
    pub suggest_init: Option<bool>,
}

/// `config.toml` in the user's config directory: behaviour and machine settings, no rules.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct UserFile {
    #[serde(flatten)]
    pub behaviour: Behaviour,
    pub update: UpdateConfig,
    pub setup: SetupConfig,
    pub types: TypesMachine,
}

/// Where a value came from, later layers over earlier ones.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Origin {
    Default,
    User,
    Repository,
    Environment,
}

impl Origin {
    pub fn label(&self) -> &'static str {
        match self {
            Origin::Default => "default",
            Origin::User => "user file",
            Origin::Repository => "archagent.toml",
            Origin::Environment => "environment",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Setting<T> {
    pub value: T,
    pub origin: Origin,
}

/// The nearest layer that sets the value.
pub fn pick<T: Clone>(default: T, layers: [(Origin, Option<T>); 3]) -> Setting<T> {
    let found = layers.into_iter().rev().find_map(|(origin, value)| value.map(|value| Setting { value, origin }));
    found.unwrap_or(Setting { value: default, origin: Origin::Default })
}

/// `$XDG_CONFIG_HOME/archagent/config.toml`, else `~/.config/archagent/config.toml`.
pub fn user_file_path() -> Option<PathBuf> {
    let var = |k| std::env::var_os(k).filter(|v| !v.is_empty()).map(PathBuf::from);
    let base = var("XDG_CONFIG_HOME").or_else(|| var("HOME").map(|h| h.join(".config")))?;
    Some(base.join("archagent").join("config.toml"))
}

/// The folder of the user's rule templates: `rules` beside the user file.
pub fn templates_dir() -> Option<PathBuf> {
    Some(user_file_path()?.parent()?.join("rules"))
}

/// The settings from `ARCHAGENT_*` variables; `get` reads one. A value that does not parse is an error.
pub fn from_env(get: impl Fn(&str) -> Option<String>) -> Result<Behaviour, String> {
    let mut out = Behaviour::default();
    if let Some(v) = get("ARCHAGENT_ON_CONFLICT") {
        let quoted = format!("{v:?}");
        let parsed = toml::Value::String(v)
            .try_into()
            .map_err(|_| format!("ARCHAGENT_ON_CONFLICT={quoted}: use ask or deny"))?;
        out.claims.on_conflict = Some(parsed);
    }
    if let Some(v) = get("ARCHAGENT_BUDGET") {
        out.delivery.budget = Some(v.parse().map_err(|_| format!("ARCHAGENT_BUDGET={v:?}: use a number"))?);
    }
    if let Some(v) = get("ARCHAGENT_ACCEPT_TRAILERS") {
        out.check.accept_trailers =
            Some(v.parse().map_err(|_| format!("ARCHAGENT_ACCEPT_TRAILERS={v:?}: use true or false"))?);
    }
    Ok(out)
}

#[cfg(test)]
mod tests;
