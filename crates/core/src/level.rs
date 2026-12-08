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
