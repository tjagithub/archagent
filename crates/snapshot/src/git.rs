use std::collections::BTreeMap;
use std::io::{BufRead, BufReader, Write};
use std::path::Path;
use std::process::{Command, Stdio};

use sha1::{Digest, Sha1};

use crate::{File, Result, Snapshot, SnapshotError, Source};

pub fn run(dir: &Path, args: &[&str]) -> Result<Vec<u8>> {
    let out = Command::new("git").arg("-C").arg(dir).args(args).output()?;
    if !out.status.success() {
        return Err(SnapshotError::Git {
            args: args.join(" "),
            stderr: String::from_utf8_lossy(&out.stderr).trim().to_string(),
        });
    }
    Ok(out.stdout)
}

fn nul_records(bytes: &[u8]) -> impl Iterator<Item = String> + '_ {
    bytes.split(|b| *b == 0).filter(|r| !r.is_empty()).map(|r| String::from_utf8_lossy(r).into_owned())
}

/// Hex blob ID of `content`, as `git hash-object` computes it.
pub fn blob_id(content: &[u8]) -> String {
    let mut h = Sha1::new();
    h.update(format!("blob {}\0", content.len()).as_bytes());
    h.update(content);
    hex::encode(h.finalize())
}

pub fn tree(root: &Path, sha: &str, keep: &dyn Fn(&str) -> bool) -> Result<Snapshot> {
    let out = run(root, &["ls-tree", "-r", "-z", "--full-tree", sha])?;
    let mut entries = Vec::new();
    for rec in nul_records(&out) {
        let Some((meta, path)) = rec.split_once('\t') else { continue };
        let mut parts = meta.split(' ');
        if let (Some(_mode), Some("blob"), Some(oid)) = (parts.next(), parts.next(), parts.next())
            && keep(path)
        {
            entries.push((path.to_string(), oid.to_string()));
        }
    }
    from_objects(entries)
}

pub fn staged(root: &Path, keep: &dyn Fn(&str) -> bool) -> Result<Snapshot> {
    let out = run(root, &["ls-files", "-s", "-z"])?;
    let mut entries = Vec::new();
    for rec in nul_records(&out) {
        let Some((meta, path)) = rec.split_once('\t') else { continue };
        let parts: Vec<&str> = meta.split(' ').collect();
        if let [_mode, oid, "0"] = parts.as_slice()
            && keep(path)
        {
            entries.push((path.to_string(), oid.to_string()));
        }
    }
    let mut snap = from_objects(entries)?;
    snap.label = "staged".into();
    Ok(snap)
}

pub fn worktree(root: &Path, keep: &dyn Fn(&str) -> bool) -> Result<Snapshot> {
    let out = run(root, &["ls-files", "-z", "--cached", "--others", "--exclude-standard"])?;
    let mut files = BTreeMap::new();
    for path in nul_records(&out) {
        if !keep(&path) || files.contains_key(&path) {
            continue;
        }
        let Ok(bytes) = std::fs::read(root.join(&path)) else { continue };
        files.insert(path, File { blob: blob_id(&bytes) });
    }
    Ok(Snapshot { label: "worktree".into(), files, source: Source::Worktree })
}

pub fn read_files(root: &Path, paths: &[&str], each: &mut dyn FnMut(&str, &str, &str)) -> Result<()> {
    for path in paths {
        let Ok(bytes) = std::fs::read(root.join(path)) else { continue };
        each(path, &blob_id(&bytes), &String::from_utf8_lossy(&bytes));
    }
    Ok(())
}

fn from_objects(entries: Vec<(String, String)>) -> Result<Snapshot> {
    let files = entries.into_iter().map(|(path, blob)| (path, File { blob })).collect();
    Ok(Snapshot { label: String::new(), files, source: Source::Objects })
}

/// Streams blob contents through one `git cat-file --batch` process, reusing one buffer.
pub fn cat_blobs(root: &Path, blobs: Vec<(&str, &str)>, each: &mut dyn FnMut(&str, &str, &str)) -> Result<()> {
    if blobs.is_empty() {
        return Ok(());
    }
    let mut child = Command::new("git")
        .arg("-C")
        .arg(root)
        .args(["cat-file", "--batch"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()?;
    let input: String = blobs.iter().map(|(_, oid)| format!("{oid}\n")).collect();
    let mut stdin = child.stdin.take().expect("piped stdin");
    let writer = std::thread::spawn(move || stdin.write_all(input.as_bytes()));
    let mut out = BufReader::new(child.stdout.take().expect("piped stdout"));
    let read = read_batch(&mut out, &blobs, each);
    if read.is_err() {
        let _ = child.kill();
    }
    drop(out);
    let wrote = writer.join().expect("writer thread");
    child.wait()?;
    read?;
    Ok(wrote?)
}

fn read_batch(out: &mut impl BufRead, blobs: &[(&str, &str)], each: &mut dyn FnMut(&str, &str, &str)) -> Result<()> {
    let (mut header, mut buf) = (String::new(), Vec::new());
    for (path, oid) in blobs {
        header.clear();
        if out.read_line(&mut header)? == 0 {
            break;
        }
        let header = header.trim_end();
        if header.ends_with(" missing") {
            continue;
        }
        let size: usize = header.rsplit(' ').next().and_then(|s| s.parse().ok()).unwrap_or(0);
        buf.resize(size + 1, 0);
        out.read_exact(&mut buf)?;
        each(path, oid, &String::from_utf8_lossy(&buf[..size]));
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
