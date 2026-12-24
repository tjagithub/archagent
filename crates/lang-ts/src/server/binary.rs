//! Which binary may run: an absolute path outside every worktree, of the repository's version.

use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::mpsc;
use std::time::Duration;

use super::error::Refusal;

/// The canonical path of the first candidate with `version`. A path that may not run refuses them all.
pub fn locate(
    candidates: &[PathBuf],
    version: &str,
    worktrees: &[PathBuf],
    time: Duration,
) -> Result<PathBuf, Refusal> {
    let (mut others, mut unusable) = (Vec::new(), None);
    for path in candidates {
        let binary = match allowed(path, worktrees) {
            Ok(binary) => binary,
            Err(e @ Refusal::Unusable { .. }) => {
                unusable.get_or_insert(e);
                continue;
            }
            Err(e) => return Err(e),
        };
        match version_of(&binary, time) {
            Ok(found) if found == version => return Ok(binary),
            Ok(found) => others.push(format!("{found} ({})", path.display())),
            Err(cause) => {
                unusable.get_or_insert(Refusal::Unusable { path: path.clone(), cause });
            }
        }
    }
    Err(match unusable {
        Some(e) => e,
        None if others.is_empty() => Refusal::NotSet,
        None => Refusal::Version { wanted: version.into(), found: others.join(", ") },
    })
}

/// Both the path as written and where it leads must be outside: a link in a worktree can change.
fn allowed(path: &Path, worktrees: &[PathBuf]) -> Result<PathBuf, Refusal> {
    if !path.is_absolute() {
        return Err(Refusal::Relative(path.into()));
    }
    let unusable = |e: std::io::Error| Refusal::Unusable { path: path.into(), cause: e.to_string() };
    let real = path.canonicalize().map_err(unusable)?;
    let parent = path.parent().and_then(|p| p.canonicalize().ok());
    let written = parent.zip(path.file_name()).map(|(dir, name)| dir.join(name));
    for root in worktrees {
        let root = root.canonicalize().unwrap_or_else(|_| root.clone());
        if real.starts_with(&root) || written.as_ref().is_some_and(|w| w.starts_with(&root)) {
            return Err(Refusal::InWorktree { path: path.into(), root });
        }
    }
    Ok(real)
}

/// What `--version` prints after `Version `.
fn version_of(binary: &Path, time: Duration) -> Result<String, String> {
    let mut command = Command::new(binary);
    command.arg("--version").stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null());
    let mut child = command.spawn().map_err(|e| e.to_string())?;
    let out = child.stdout.take().ok_or("no output")?;
    let (send, receive) = mpsc::channel();
    std::thread::spawn(move || {
        let mut text = String::new();
        let _ = out.take(4096).read_to_string(&mut text);
        let _ = send.send(text);
    });
    let text = receive.recv_timeout(time);
    let _ = child.kill();
    let _ = child.wait();
    let text = text.map_err(|_| "it did not say its version in time")?;
    text.trim().strip_prefix("Version ").map(str::to_string).ok_or_else(|| "it is not a TypeScript binary".into())
}
