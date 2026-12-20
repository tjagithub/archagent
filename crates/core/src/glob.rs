//! Path globs as `archagent.toml` writes them.

use globset::{Glob, GlobMatcher};

use crate::config::ConfigError;

pub fn compile_glob(glob: &str, owner: &str) -> Result<GlobMatcher, ConfigError> {
    Glob::new(glob).map(|g| g.compile_matcher()).map_err(|cause| ConfigError::Glob {
        glob: glob.into(),
        owner: owner.into(),
        cause,
    })
}
