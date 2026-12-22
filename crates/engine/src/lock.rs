//! Changes to `archagent.toml` itself. Git holds the agreed copy at the base commit, so there is no lock file.

use std::collections::BTreeSet;
use std::path::Path;

use archagent_core::config::FILE_NAME;
use archagent_core::{Compared, Config, Policy};
use archagent_snapshot::{Repo, Spec, blob_id};

use serde::{Deserialize, Serialize};

use crate::{Cache, CheckOutput, Engine, Notice, Prepared, Report, Request, Result, Rules};

/// The commit trailer that accepts a rules change: `Archagent-Accept-Rules: <version of the new rules>`.
pub const RULES_TRAILER: &str = "Archagent-Accept-Rules";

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

impl Engine {
    /// Adds to a check of this worktree what only the base's rules refuse, so a change cannot loosen the rules it
    /// is checked under. A commit since the base with [`RULES_TRAILER`] accepts the new rules.
    pub fn hold_to_base(&self, accept: &[String], report: &mut Report) -> Result<()> {
        if !report.current {
            return Ok(());
        }
        let Some(agreed) = Agreed::open(&self.repo.root, self.cache.clone(), None)? else { return Ok(()) };
        let found = agreed.hidden_but(accept)?.report.compared;
        if !found.iter().any(Compared::fails) {
            return Ok(());
        }
        let new = agreed.new.as_deref().unwrap_or("deleted");
        let change = format!("{FILE_NAME} changed ({} → {new})", agreed.old);
        let message = if let Some(sha) = self.accepts_rules(&agreed.base, new)? {
            format!("{change}; {RULES_TRAILER} in {} accepts it", &sha[..sha.len().min(10)])
        } else {
            let keys: BTreeSet<&str> = found.iter().map(|c| c.finding.key.as_str()).collect();
            report.compared.retain(|c| !keys.contains(c.finding.key.as_str()));
            report.compared.extend(found);
            format!(
                "{change} and the findings it lets pass still fail. A deliberate change passes with the commit \
                 trailer `{RULES_TRAILER}: {new}`"
            )
        };
        report.notices.push(Notice { module: "rules".into(), message });
        Ok(())
    }

    fn accepts_rules(&self, base: &str, version: &str) -> Result<Option<String>> {
        let Some(head) = self.repo.commit_of(&Spec::Head)? else { return Ok(None) };
        let trailers = self.repo.trailers(base, &head, RULES_TRAILER)?;
        Ok(trailers.into_iter().find(|(_, v)| v == version).map(|(sha, _)| sha))
    }
}

/// What `findings.hidden` returns: both hashes, and the findings that only the agreed rules report.
#[derive(Debug, Serialize, Deserialize)]
pub struct Hidden {
    pub old: String,
    pub new: Option<String>,
    pub out: CheckOutput,
}

struct AtBase {
    base: String,
    rules: Rules,
    config: Config,
}

/// The agreed file, its config and its commit. Leaves `repo` at the target branch that this file names.
fn at_base(repo: &mut Repo, now: Option<&str>, start: Option<&str>) -> Result<Option<AtBase>> {
    let named = now.and_then(|t| Config::parse(t, FILE_NAME).ok()).map(|c| c.repo.target);
    let main = Config::default().repo.target;
    let default = repo.default_branch().filter(|b| *b != main);
    // The default branch goes first: a changed `target` could name a branch that already holds the new rules.
    for target in default.into_iter().chain([main]).chain(named) {
        repo.target = target;
        for _ in 0..3 {
            let Some(base) = repo.base_since(start)? else { break };
            let rules = Rules::at(repo, &base)?;
            if rules.root_text().is_none() {
                break;
            }
            let Ok(config) = rules.config() else { break };
            if config.repo.target == repo.target {
                return Ok(Some(AtBase { base, rules, config }));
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
        let now = Rules::worktree(&repo)?;
        let Some(AtBase { base, rules, config }) = at_base(&mut repo, now.root_text(), start)? else { return Ok(None) };
        if now == rules {
            return Ok(None);
        }
        let engine = Engine { repo, policy: Policy::new(config)?, policy_id: rules.id(), rules: rules.clone(), cache };
        let new = (!now.is_empty()).then(|| now.sha());
        Ok(Some(Self { old: rules.sha(), new, base, engine }))
    }

    /// Base → worktree under the agreed rules: the findings that fail there and that the worktree's rules let pass.
    #[hotpath::measure]
    pub fn hidden(&self) -> Result<Prepared> {
        self.hidden_but(&[])
    }

    /// `hidden` without the finding keys in `accept` and those the base lets a commit accept.
    fn hidden_but(&self, accept: &[String]) -> Result<Prepared> {
        let accept = accept.to_vec();
        let req = Request { range: vec![self.base.clone()], page: 1, accept, ..Request::default() };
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
