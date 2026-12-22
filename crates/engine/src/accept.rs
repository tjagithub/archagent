//! Accepted findings, after jdx's tak: one finding key at a time, always shown with its source (ADR 16).

use std::collections::{BTreeMap, BTreeSet};

use archagent_core::Compared;
use archagent_core::config::{Config, FILE_NAME};
use archagent_snapshot::Spec;

use crate::{Engine, Notice, Result};

#[cfg(test)]
mod tests;

/// The commit trailer that accepts one finding: `Archagent-Accept: <finding key>`.
pub const TRAILER: &str = "Archagent-Accept";
const FLAG: &str = "--accept";

/// Finding keys, each with the sources that accepted it.
pub type Acceptances = BTreeMap<String, Vec<String>>;

impl Engine {
    /// `--accept` keys, plus trailers on the commits after `base` when the `archagent.toml` of `base`
    /// sets `[check] accept_trailers`. Read from the base, so a change cannot allow its own waivers.
    pub(crate) fn acceptances(&self, base: Option<&str>, changed: &Spec, keys: &[String]) -> Result<Acceptances> {
        let mut out = Acceptances::new();
        for k in keys {
            out.entry(k.clone()).or_default().push(FLAG.into());
        }
        let (Some(base), Some(head)) = (base, self.repo.commit_of(changed)?) else { return Ok(out) };
        if !self.trailers_allowed(base) {
            return Ok(out);
        }
        for (sha, key) in self.repo.trailers(base, &head, TRAILER)? {
            out.entry(key).or_default().push(format!("{TRAILER} in {}", &sha[..sha.len().min(10)]));
        }
        Ok(out)
    }

    fn trailers_allowed(&self, base: &str) -> bool {
        let text = self.repo.file_at(base, FILE_NAME).ok().flatten();
        text.and_then(|t| Config::parse(&t, FILE_NAME).ok()).is_some_and(|c| c.check.accept_trailers == Some(true))
    }
}

/// Marks accepted regressions. A `--accept` key that matches none gets a notice.
pub(crate) fn apply(compared: &mut [Compared], accepted: &Acceptances) -> Vec<Notice> {
    let mut used = BTreeSet::new();
    for c in compared.iter_mut().filter(|c| c.is_regression()) {
        if let Some(sources) = accepted.get(&c.finding.key) {
            c.accepted = sources.clone();
            used.insert(c.finding.key.clone());
        }
    }
    let unused = accepted.iter().filter(|(k, s)| !used.contains(*k) && s.iter().any(|s| s == FLAG));
    let notice =
        |k: &String| Notice { module: "accept".into(), message: format!("{k} matches no new or worse finding") };
    unused.map(|(k, _)| notice(k)).collect()
}
