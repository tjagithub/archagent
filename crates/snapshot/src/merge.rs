//! A trial merge (ADR 18): one file of two worktrees, merged in memory as a merge of their branches would.

use std::collections::BTreeSet;
use std::path::PathBuf;

use archagent_core::clash::Hunk;
use gix::bstr::ByteSlice;
use gix::merge::blob::builtin_driver::text::{Conflict, ConflictStyle, Labels};
use gix::merge::blob::{Resolution, ResourceKind};
use gix::status::UntrackedFiles;

use crate::git::{self, err};
use crate::{Repo, Result};

const OURS: &str = "archagent-ours";
const THEIRS: &str = "archagent-theirs";
/// Longer than any line of `=` that a text is likely to have.
const MARKER: u8 = 120;

/// This worktree against another one of the repository, at the commit their branches share.
pub struct Trial {
    repo: gix::Repository,
    base: String,
    root: PathBuf,
}

impl Trial {
    /// How `ours`, a text for `path` in this worktree, clashes with that file in the other one. None when the two
    /// merge, when only one side changed it, or when the other does not have it: it can be moved there, which merges.
    #[hotpath::measure]
    pub fn clash(&self, path: &str, ours: &[u8]) -> Result<Option<Vec<Hunk>>> {
        let file = self.root.join(path);
        if !file.symlink_metadata().is_ok_and(|m| m.is_file()) {
            return Ok(None);
        }
        let theirs = std::fs::read(file)?;
        if theirs == ours {
            return Ok(None);
        }
        let base = git::blob_at(&self.repo, &self.base, path)?;
        if base.as_ref().is_some_and(|b| *b == theirs || b == ours) {
            return Ok(None);
        }
        if base.is_none() && !git::ignored(&self.repo, &[path].into())?.is_empty() {
            return Ok(None);
        }
        merge(&self.repo, path, base.as_deref(), ours, &theirs)
    }
}

impl Repo {
    /// None when the two share no commit.
    pub fn trial(&self, other: &Repo) -> Result<Option<Trial>> {
        let heads = self.rev("HEAD").zip(other.rev("HEAD"));
        let Some(base) = heads.and_then(|(a, b)| self.merge_base(&a, &b)) else { return Ok(None) };
        Ok(Some(Trial { repo: git::open(&self.root)?, base, root: other.root.clone() }))
    }

    /// Whether `path` differs in this worktree from where the work that began at commit `start` came from.
    pub fn differs(&self, start: Option<&str>, path: &str) -> Result<bool> {
        let Some(base) = self.base_since(start)? else { return Ok(true) };
        Ok(git::blob_at(&git::open(&self.root)?, &base, path)? != std::fs::read(self.root.join(path)).ok())
    }

    /// A hash of HEAD and of the files that differ from it, so that any change of the work shows.
    pub fn state(&self) -> Result<String> {
        let head = self.rev("HEAD").unwrap_or_default();
        let line = |p: &String| {
            let blob = std::fs::read(self.root.join(p)).map_or_else(|_| "-".into(), |b| git::blob_id(&b));
            format!("{p} {blob}")
        };
        let files: Vec<String> = self.changed(&head)?.iter().map(line).collect();
        Ok(git::blob_id(format!("{head}\n{}", files.join("\n")).as_bytes()))
    }

    /// Every path that commits, the index or the worktree changed since commit `since`, with new files.
    #[hotpath::measure]
    pub fn changed(&self, since: &str) -> Result<BTreeSet<String>> {
        let repo = git::open(&self.root)?;
        let mut out = BTreeSet::new();
        if let Some(head) = self.rev("HEAD").filter(|h| h != since) {
            let before = git::tree(&repo, since, &|_| true)?;
            out.extend(before.changed_paths(&git::tree(&repo, &head, &|_| true)?));
        }
        let status = repo.status(gix::progress::Discard).map_err(err)?.untracked_files(UntrackedFiles::Files);
        for item in status.into_iter(None).map_err(err)? {
            out.insert(item.map_err(err)?.location().to_str_lossy().into_owned());
        }
        Ok(out)
    }
}

/// Line endings are not compared: a checkout can convert them.
fn unix(text: &[u8]) -> Vec<u8> {
    if text.contains(&0) { text.to_vec() } else { text.replace("\r\n", "\n") }
}

/// Follows the `merge` attribute of `path`. A driver that the user configured is a command; it is not run, and the
/// file counts as merged.
fn merge(
    repo: &gix::Repository,
    path: &str,
    base: Option<&[u8]>,
    ours: &[u8],
    theirs: &[u8],
) -> Result<Option<Vec<Hunk>>> {
    let repo = repo.clone().with_object_memory();
    let mut files = repo.merge_resource_cache(Default::default()).map_err(err)?;
    let sides = [
        (ResourceKind::CommonAncestorOrBase, base),
        (ResourceKind::CurrentOrOurs, Some(ours)),
        (ResourceKind::OtherOrTheirs, Some(theirs)),
    ];
    for (kind, text) in sides {
        let id = match text {
            Some(t) => Some(repo.write_blob(unix(t)).map_err(err)?.detach()),
            None => None,
        };
        let mode = gix::object::tree::EntryKind::Blob;
        files.set_resource(id, mode, path.into(), kind, &repo.objects).map_err(err)?;
    }
    let mut options = repo.blob_merge_options().map_err(err)?;
    options.text.diff_algorithm = gix::diff::blob::Algorithm::Histogram;
    options.text.conflict =
        Conflict::Keep { style: ConflictStyle::Merge, marker_size: MARKER.try_into().map_err(err)? };
    let prepared = files.prepare_merge(&repo.objects, options).map_err(err)?;
    if prepared.configured_driver().is_ok() {
        return Ok(None);
    }
    let labels = Labels { ancestor: None, current: Some(OURS.into()), other: Some(THEIRS.into()) };
    let mut out = Vec::new();
    let (_, resolution) = prepared.merge(&mut out, labels, &Default::default()).map_err(err)?;
    Ok((resolution == Resolution::Conflict).then(|| hunks(&out.to_str_lossy())))
}

/// The conflicts marked in a merged text. The `conflict-marker-size` attribute can set another size than [`MARKER`].
fn hunks(merged: &str) -> Vec<Hunk> {
    let mut out = Vec::new();
    let mut open: Option<(usize, bool, Hunk)> = None;
    for line in merged.split_inclusive('\n') {
        let bare = line.trim_end();
        let Some((size, second, hunk)) = &mut open else {
            if let Some(marks) = bare.strip_suffix(OURS).and_then(|b| b.strip_suffix(' '))
                && marks.bytes().all(|b| b == b'<')
            {
                open = Some((marks.len(), false, Hunk::default()));
            }
            continue;
        };
        if *second && bare == format!("{} {THEIRS}", ">".repeat(*size)) {
            out.push(std::mem::take(hunk));
            open = None;
        } else if !*second && bare == "=".repeat(*size) {
            *second = true;
        } else {
            (if *second { &mut hunk.theirs } else { &mut hunk.ours }).push_str(line);
        }
    }
    out
}

#[cfg(test)]
mod tests;
