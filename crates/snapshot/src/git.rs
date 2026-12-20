//! Reads through gix (ADR 6): revisions, trees, the index, untracked files and blobs.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::sync::atomic::AtomicBool;

use gix::ObjectId;
use gix::bstr::ByteSlice;
use gix::dir::walk::EmissionMode;
use sha1::{Digest, Sha1};

use crate::{File, Result, Snapshot, SnapshotError, Source};

pub fn err(e: impl std::fmt::Display) -> SnapshotError {
    SnapshotError::Gix(e.to_string())
}

#[hotpath::measure]
pub fn open(root: &Path) -> Result<gix::Repository> {
    gix::open(root).map_err(err)
}

fn oid(hex: &str) -> Result<ObjectId> {
    ObjectId::from_hex(hex.as_bytes()).map_err(err)
}

/// Hex blob ID of `content`, as `git hash-object` computes it.
pub fn blob_id(content: &[u8]) -> String {
    let mut h = Sha1::new();
    h.update(format!("blob {}\0", content.len()).as_bytes());
    h.update(content);
    hex::encode(h.finalize())
}

/// The commit `rev` names, as a hex SHA.
pub fn rev(repo: &gix::Repository, rev: &str) -> Option<String> {
    repo.rev_parse_single(format!("{rev}^{{commit}}").as_str()).ok().map(|id| id.to_string())
}

pub fn default_branch(repo: &gix::Repository) -> Option<String> {
    let head = repo.find_reference("refs/remotes/origin/HEAD").ok()?;
    let name = head.target().try_name()?.as_bstr().to_string();
    name.strip_prefix("refs/remotes/origin/").map(str::to_string)
}

pub fn merge_base(repo: &gix::Repository, a: &str, b: &str) -> Option<String> {
    repo.merge_base(oid(a).ok()?, oid(b).ok()?).ok().flatten().map(|id| id.to_string())
}

pub fn on_github(repo: &gix::Repository) -> bool {
    let Ok(remote) = repo.find_remote("origin") else { return false };
    remote.url(gix::remote::Direction::Fetch).is_some_and(|url| url.host() == Some("github.com"))
}

/// The text of the blob at `path` in the tree of `rev`; `None` when there is no such blob.
pub fn text_at(repo: &gix::Repository, rev: &str, path: &str) -> Result<Option<String>> {
    Ok(blob_at(repo, rev, path)?.map(|data| String::from_utf8_lossy(&data).into_owned()))
}

pub fn blob_at(repo: &gix::Repository, rev: &str, path: &str) -> Result<Option<Vec<u8>>> {
    let tree = repo.rev_parse_single(rev).map_err(err)?.object().map_err(err)?.peel_to_tree().map_err(err)?;
    let Some(entry) = tree.lookup_entry_by_path(path).map_err(err)? else { return Ok(None) };
    if !entry.mode().is_blob_or_symlink() {
        return Ok(None);
    }
    Ok(Some(entry.object().map_err(err)?.data.clone()))
}

#[hotpath::measure]
pub fn tree(repo: &gix::Repository, sha: &str, keep: &dyn Fn(&str) -> bool) -> Result<Snapshot> {
    let tree = repo.find_commit(oid(sha)?).map_err(err)?.tree().map_err(err)?;
    let mut rec = gix::traverse::tree::Recorder::default();
    tree.traverse().breadthfirst(&mut rec).map_err(err)?;
    let mut files = BTreeMap::new();
    let mut others = BTreeSet::new();
    for e in rec.records.into_iter().filter(|e| !e.mode.is_tree()) {
        let path = e.filepath.to_str_lossy().into_owned();
        if e.mode.is_blob() && keep(&path) {
            files.insert(path, File { blob: e.oid.to_string() });
        } else {
            others.insert(path);
        }
    }
    Ok(Snapshot { label: String::new(), files, others: others.into(), source: Source::Objects })
}

pub fn staged(repo: &gix::Repository, keep: &dyn Fn(&str) -> bool) -> Result<Snapshot> {
    let index = repo.index_or_empty().map_err(err)?;
    let mut files = BTreeMap::new();
    let mut others = BTreeSet::new();
    for e in index.entries().iter().filter(|e| e.stage_raw() == 0) {
        let path = e.path(&index).to_str_lossy().into_owned();
        if !e.mode.is_submodule() && e.mode != gix::index::entry::Mode::SYMLINK && keep(&path) {
            files.insert(path, File { blob: e.id.to_string() });
        } else {
            others.insert(path);
        }
    }
    Ok(Snapshot { label: "staged".into(), files, others: others.into(), source: Source::Objects })
}

/// Tracked and untracked, not ignored, files, as `git ls-files --cached --others --exclude-standard`.
#[hotpath::measure]
pub fn worktree(repo: &gix::Repository, root: &Path, keep: &dyn Fn(&str) -> bool) -> Result<Snapshot> {
    let index = repo.index_or_empty().map_err(err)?;
    let mut paths: BTreeSet<String> =
        index.entries().iter().map(|e| e.path(&index).to_str_lossy().into_owned()).collect();
    let options = repo
        .dirwalk_options()
        .map_err(err)?
        .emit_untracked(EmissionMode::Matching)
        .emit_tracked(false)
        .emit_ignored(None);
    let mut found = gix::dir::walk::delegate::Collect::default();
    let none: [&gix::bstr::BStr; 0] = [];
    repo.dirwalk(&index, none, &AtomicBool::new(false), options, &mut found).map_err(err)?;
    let untracked = found.unorded_entries.into_iter().map(|(e, _)| e).filter(|e| {
        e.status == gix::dir::entry::Status::Untracked
            && matches!(e.disk_kind, Some(gix::dir::entry::Kind::File | gix::dir::entry::Kind::Symlink))
    });
    paths.extend(untracked.map(|e| e.rela_path.to_str_lossy().into_owned()));
    let mut files = BTreeMap::new();
    let link = |p: &str| root.join(p).symlink_metadata().is_ok_and(|m| m.is_symlink());
    let (kept, mut others): (BTreeSet<String>, BTreeSet<String>) = paths.into_iter().partition(|p| keep(p) && !link(p));
    others.retain(|p| root.join(p).symlink_metadata().is_ok());
    for path in kept {
        let Ok(bytes) = std::fs::read(root.join(&path)) else { continue };
        files.insert(path, File { blob: blob_id(&bytes) });
    }
    Ok(Snapshot { label: "worktree".into(), files, others: others.into(), source: Source::Worktree })
}

pub fn ignored(repo: &gix::Repository, paths: &BTreeSet<&str>) -> Result<BTreeSet<String>> {
    use gix::index::entry::Mode;
    let index = repo.index_or_empty().map_err(err)?;
    let source = gix::worktree::stack::state::ignore::Source::WorktreeThenIdMappingIfNotSkipped;
    let mut stack = repo.excludes(&index, None, source).map_err(err)?;
    let mut out = BTreeSet::new();
    for path in paths {
        let mut excluded = |p: String, mode| -> Result<bool> {
            Ok(stack.at_entry(p.as_str(), Some(mode)).map_err(err)?.is_excluded())
        };
        let mut hit = excluded(path.to_string(), Mode::DIR)?;
        // `./x.js` may name the TypeScript source `x.ts`.
        let stem = path.strip_suffix(".js").unwrap_or(path);
        for name in [
            path.to_string(),
            format!("{stem}.ts"),
            format!("{stem}.tsx"),
            format!("{stem}.d.ts"),
            format!("{stem}.js"),
        ] {
            hit = hit || excluded(name, Mode::FILE)?;
        }
        if hit {
            out.insert(path.to_string());
        }
    }
    Ok(out)
}

#[hotpath::measure]
pub fn read_files(root: &Path, paths: &[&str], each: &mut dyn FnMut(&str, &str, &str)) -> Result<()> {
    for path in paths {
        let Ok(bytes) = std::fs::read(root.join(path)) else { continue };
        each(path, &blob_id(&bytes), &String::from_utf8_lossy(&bytes));
    }
    Ok(())
}

/// Reads blobs from the object database one at a time; missing blobs are skipped.
#[hotpath::measure]
pub fn cat_blobs(root: &Path, blobs: Vec<(&str, &str)>, each: &mut dyn FnMut(&str, &str, &str)) -> Result<()> {
    if blobs.is_empty() {
        return Ok(());
    }
    let repo = open(root)?;
    for (path, hex) in blobs {
        let Ok(blob) = oid(hex).and_then(|id| repo.find_blob(id).map_err(err)) else { continue };
        each(path, hex, &String::from_utf8_lossy(&blob.data));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    #[test]
    fn blob_id_matches_git() {
        assert_eq!(super::blob_id(b"hello\n"), "ce013625030ba8dba906f756967f9e9ca394464a");
    }
}
