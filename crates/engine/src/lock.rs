//! Changes to `archagent.toml` itself. Git holds the agreed copy at the base commit, so there is no lock file.

use std::collections::BTreeSet;
use std::path::Path;

use archagent_core::config::FILE_NAME;
use archagent_core::{Config, Policy};
use archagent_snapshot::{Repo, blob_id};

use serde::{Deserialize, Serialize};

use crate::{Cache, CheckOutput, Engine, Prepared, Request, Result, baseline};

/// The first 8 digits of the file's git blob ID, as `git hash-object archagent.toml` prints it.
pub fn policy_sha(text: &str) -> String {
    blob_id(text.as_bytes())[..8].into()
}

/// The rules at the base commit, when the worktree has others.
pub struct Agreed {
    /// Short hash of the agreed file.
    pub old: String,
    /// Short hash of the worktree's file; none when it is gone.
    pub new: Option<String>,
    base: String,
    engine: Engine,
}

/// What `findings.hidden` returns: both hashes, and the findings that only the agreed rules report.
#[derive(Debug, Serialize, Deserialize)]
pub struct Hidden {
    pub old: String,
    pub new: Option<String>,
    pub out: CheckOutput,
}

/// The default branch of a repository that has no `main`.
const MASTER: &str = "master";

struct AtBase {
    base: String,
    text: String,
    config: Config,
}

/// The agreed file, its config and its commit. Leaves `repo` at the target branch that this file names.
fn at_base(repo: &mut Repo, now: Option<&str>, start: Option<&str>) -> Result<Option<AtBase>> {
    let named = now.and_then(|t| Config::parse(t, FILE_NAME).ok()).map(|c| c.repo.target);
    let main = Config::default().repo.target;
    let master = (!repo.has_branch(&main) && repo.has_branch(MASTER)).then(|| MASTER.to_string());
    // The default branch goes first: a changed `target` could name a branch that already holds the new rules.
    for target in master.into_iter().chain([main]).chain(named) {
        repo.target = target;
        for _ in 0..3 {
            let Some(base) = repo.base_since(start)? else { break };
            let Some(text) = repo.file_at(&base, FILE_NAME)? else { break };
            let Ok(config) = Config::parse(&text, FILE_NAME) else { break };
            if config.repo.target == repo.target {
                return Ok(Some(AtBase { base, text, config }));
            }
            repo.target = config.repo.target;
        }
    }
    Ok(None)
}

impl Agreed {
    /// None when the rules are the same, or when the base has none to agree to. `start`: the session's first commit.
    pub fn open(dir: &Path, cache: Cache, start: Option<&str>) -> Result<Option<Self>> {
        let mut repo = Repo::discover(dir, "main")?;
        let now = std::fs::read_to_string(repo.root.join(FILE_NAME)).ok();
        let Some(AtBase { base, text, config }) = at_base(&mut repo, now.as_deref(), start)? else { return Ok(None) };
        if now.as_ref() == Some(&text) {
            return Ok(None);
        }
        let policy_id = baseline::policy_id(text.as_bytes());
        let engine = Engine { repo, policy: Policy::new(config)?, policy_id, cache };
        Ok(Some(Self { old: policy_sha(&text), new: now.as_deref().map(policy_sha), base, engine }))
    }

    /// Base → worktree under the agreed rules: the findings that fail there and that the worktree's rules let pass.
    #[hotpath::measure]
    pub fn hidden(&self) -> Result<Prepared> {
        let req = Request { range: vec![self.base.clone()], page: 1, ..Request::default() };
        let mut found = self.engine.prepare(&req, None)?;
        let mut reported = BTreeSet::new();
        // Rules that are gone or do not load report nothing.
        if self.new.is_some()
            && let Ok(now) = Engine::open_with(&self.engine.repo.root, self.engine.cache.clone())
            && let Ok(p) = now.prepare(&req, None)
        {
            reported.extend(p.report.compared.into_iter().filter(|c| c.fails()).map(|c| c.finding.key));
        }
        found.report.compared.retain(|c| c.fails() && !reported.contains(&c.finding.key));
        Ok(found)
    }
}
