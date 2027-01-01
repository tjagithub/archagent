use serde::{Deserialize, Serialize};

/// How a module runs in a view. Ordered from quietest to strictest.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Level {
    Off,
    Observe,
    Warn,
    Enforce,
}

impl Level {
    /// The level of a module that `archagent.toml` does not name: import rules block, the others report.
    /// Markdown rules only warn until a repository opts in, and so do cycles that types alone close.
    pub fn default_for(module: &str) -> Self {
        match module {
            "layers" | "cycles" | "unresolved" | "package-paths" => Level::Enforce,
            "types:any-crossing" => Level::Off,
            _ => Level::Warn,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Level::Off => "off",
            Level::Observe => "observe",
            Level::Warn => "warn",
            Level::Enforce => "enforce",
        }
    }

    /// Whether findings at this level are sent to agents.
    pub fn delivers(self) -> bool {
        self >= Level::Warn
    }
}
