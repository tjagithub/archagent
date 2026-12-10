//! Changes to `archagent.toml` itself. Git holds the agreed copy at the base commit, so there is no lock file.

use archagent_core::config::FILE_NAME;
use archagent_snapshot::{Spec, blob_id};

use crate::{Engine, Result};

/// The first 8 digits of the file's git blob ID, as `git hash-object archagent.toml` prints it.
pub fn policy_sha(text: &str) -> String {
    blob_id(text.as_bytes())[..8].into()
}

impl Engine {
    /// The short hashes of the rules at the base commit and here, when they differ. The second is none when
    /// the file is gone. A base without the file agreed to no rules, so it gives none.
    pub fn policy_change(&self) -> Result<Option<(String, Option<String>)>> {
        let Some((base, _)) = self.repo.resolve(&Spec::Base)? else { return Ok(None) };
        let Some(agreed) = self.repo.file_at(&base, FILE_NAME)?.map(|t| policy_sha(&t)) else { return Ok(None) };
        let now = std::fs::read_to_string(self.repo.root.join(FILE_NAME)).ok().map(|t| policy_sha(&t));
        Ok((now.as_ref() != Some(&agreed)).then_some((agreed, now)))
    }
}
