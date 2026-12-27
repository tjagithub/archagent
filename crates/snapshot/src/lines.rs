//! The committed text a `lines:` claim counts in, and the line diff that places its lines elsewhere (ADR 18).

use archagent_core::lines::Move;
use archagent_core::symbols::Change;
use gix::bstr::ByteSlice;
use gix::diff::blob::{Algorithm, Diff, InternedInput};

use crate::git::{self, err};
use crate::{Repo, Result};

/// The lines that differ, in order, counting as `text.split('\n')` does. Line endings are not compared.
pub fn moves(old: &str, new: &str) -> Vec<Move> {
    let ended = |t: &str| format!("{}\n", t.replace("\r\n", "\n"));
    let (old, new) = (ended(old), ended(new));
    let input = InternedInput::new(old.as_str(), new.as_str());
    let mut diff = Diff::compute(Algorithm::Histogram, &input);
    // Text that fits in several places goes to the last one, so a method added after another is not inside it.
    diff.postprocess_no_heuristic(&input);
    let span = |r: std::ops::Range<u32>| Change { first: r.start + 1, last: r.end };
    diff.hunks().map(|h| Move { old: span(h.before), new: span(h.after) }).collect()
}

/// The lines of `old` that an edit to `new` replaces, each block apart.
pub fn changes(old: &str, new: &str) -> Vec<Change> {
    moves(old, new).into_iter().map(|m| m.old).collect()
}

impl Repo {
    /// The blob ID and text of `path` in HEAD. None when HEAD lacks it or it is binary.
    pub fn committed(&self, path: &str) -> Result<Option<(String, String)>> {
        if self.rev("HEAD").is_none() {
            return Ok(None);
        }
        let data = git::blob_at(&git::open(&self.root)?, "HEAD", path)?;
        let text = data.filter(|d| !d.contains(&0));
        Ok(text.map(|d| (git::blob_id(&d), d.to_str_lossy().into_owned())))
    }

    /// The text of the blob `id`.
    pub fn blob(&self, id: &str) -> Result<String> {
        let repo = git::open(&self.root)?;
        let id = gix::ObjectId::from_hex(id.as_bytes()).map_err(err)?;
        Ok(repo.find_blob(id).map_err(err)?.data.to_str_lossy().into_owned())
    }
}

#[cfg(test)]
mod tests;
