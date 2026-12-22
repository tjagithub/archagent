//! The `[[markdown]]` blocks of `archagent.toml`: what they change for one file.

use globset::GlobMatcher;

use crate::config::{ConfigError, MarkdownConfig};
use crate::dialect::{Rendering, Site, detect, find};
use crate::glob::compile_glob;
use crate::scope;

/// The blocks, with compiled globs.
pub struct Dialects {
    blocks: Vec<(Vec<GlobMatcher>, MarkdownConfig)>,
    folders: Vec<String>,
}

impl Dialects {
    pub fn new(blocks: &[MarkdownConfig]) -> Result<Self, ConfigError> {
        let compile = |block: &MarkdownConfig| {
            let owner = format!("[[markdown]] {}", block.paths.join(", "));
            if let Some(unknown) = block.allow.iter().chain(&block.deny).find(|id| find(id).is_none()) {
                return Err(ConfigError::Feature { feature: unknown.clone(), owner });
            }
            let globs = block.paths.iter().map(|p| compile_glob(p, &owner)).collect::<Result<_, _>>()?;
            Ok((globs, block.clone()))
        };
        Ok(Self { blocks: blocks.iter().map(compile).collect::<Result<_, _>>()?, folders: Vec::new() })
    }

    /// Keeps each block to the files that its own rule file judges.
    pub fn within(mut self, folders: &[String]) -> Self {
        self.folders = folders.to_vec();
        self
    }

    /// The first block that names a dialect settles it; `allow` and `deny` add up over every block that matches.
    pub fn rendering(&self, path: &str, site: &Site) -> Rendering {
        let owner = scope::owner(&self.folders, path);
        let applies = |(globs, b): &&(Vec<GlobMatcher>, MarkdownConfig)| {
            b.scope == owner && globs.iter().any(|g| g.is_match(path))
        };
        let blocks: Vec<&MarkdownConfig> = self.blocks.iter().filter(applies).map(|(_, b)| b).collect();
        let dialects = blocks.iter().find_map(|b| b.dialect).map_or_else(|| detect(path, site), |d| vec![d]);
        Rendering {
            dialects,
            allow: blocks.iter().flat_map(|b| b.allow.iter().cloned()).collect(),
            deny: blocks.iter().flat_map(|b| b.deny.iter().cloned()).collect(),
            off: site.off_for(path),
        }
    }
}

#[cfg(test)]
mod tests;
