use std::collections::BTreeMap;
use std::io::{Read, Write};
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::Arc;

use sha1::{Digest, Sha1};

use crate::{File, Result, Snapshot, SnapshotError};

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
    from_objects(root, entries)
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
    let mut snap = from_objects(root, entries)?;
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
        let blob = blob_id(&bytes);
        let text: Arc<str> = String::from_utf8_lossy(&bytes).into();
        files.insert(path, File { blob, text });
    }
    Ok(Snapshot { label: "worktree".into(), files })
}

/// Reads blob contents in one `git cat-file --batch` process.
fn from_objects(root: &Path, entries: Vec<(String, String)>) -> Result<Snapshot> {
    let mut child = Command::new("git")
        .arg("-C")
        .arg(root)
        .args(["cat-file", "--batch"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()?;
    let input: String = entries.iter().map(|(_, oid)| format!("{oid}\n")).collect();
    let mut stdin = child.stdin.take().expect("piped stdin");
    let writer = std::thread::spawn(move || stdin.write_all(input.as_bytes()));
    let mut buf = Vec::new();
    child.stdout.take().expect("piped stdout").read_to_end(&mut buf)?;
    writer.join().expect("writer thread")?;
    child.wait()?;

    let mut files = BTreeMap::new();
    let mut pos = 0;
    for (path, oid) in entries {
        let header_end = buf[pos..].iter().position(|b| *b == b'\n').map(|i| pos + i);
        let Some(header_end) = header_end else { break };
        let header = String::from_utf8_lossy(&buf[pos..header_end]).to_string();
        let size: usize = header.rsplit(' ').next().and_then(|s| s.parse().ok()).unwrap_or(0);
        let start = header_end + 1;
        if header.ends_with("missing") {
            pos = start;
            continue;
        }
        let text: Arc<str> = String::from_utf8_lossy(&buf[start..start + size]).into();
        files.insert(path, File { blob: oid, text });
        pos = start + size + 1;
    }
    Ok(Snapshot { label: String::new(), files })
}

#[cfg(test)]
mod tests {
    #[test]
    fn blob_id_matches_git() {
        assert_eq!(super::blob_id(b"hello\n"), "ce013625030ba8dba906f756967f9e9ca394464a");
    }
}
