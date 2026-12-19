//! Where the lines of a `lines:` claim are in one worktree's text of the file (ADR 18).

use archagent_core::lines;
use archagent_core::symbols::Change;
use archagent_snapshot::{Repo, line_moves};
use archagent_store::Claim;

/// None for another scope, and when the claim's blob cannot be read.
pub(crate) fn span(repo: &Repo, claim: &Claim, text: &str) -> Option<Change> {
    let (_, held) = lines::scope(&claim.scope)?;
    let base = repo.blob(claim.blob.as_deref()?);
    let base = base.inspect_err(|e| eprintln!("archagent daemon: claim {}: {e}", claim.id)).ok()?;
    Some(lines::forward(held, &line_moves(&base, text)))
}
