//! The git commands gix cannot run yet: writing and merging notes, fetch and push.

use std::io::Write;
use std::path::Path;
use std::process::{Command, Stdio};

use crate::{Result, SnapshotError};

pub fn run(dir: &Path, args: &[&str]) -> Result<Vec<u8>> {
    committing(dir, args, None, true)
}

/// Runs git with `input` on stdin; without `has_identity` it writes as archagent.
pub fn committing(dir: &Path, args: &[&str], input: Option<&str>, has_identity: bool) -> Result<Vec<u8>> {
    let mut cmd = Command::new("git");
    // Callers match on git's messages, which it translates.
    cmd.arg("-C").arg(dir).env("LC_ALL", "C");
    if !has_identity {
        cmd.args(["-c", "user.name=archagent", "-c", "user.email=archagent@localhost"]);
    }
    cmd.args(args).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped());
    let mut child = cmd.spawn()?;
    if let Some(mut stdin) = child.stdin.take()
        && let Some(text) = input
    {
        stdin.write_all(text.as_bytes())?;
    }
    let out = child.wait_with_output()?;
    if !out.status.success() {
        let stderr = String::from_utf8_lossy(&out.stderr).trim().to_string();
        return Err(SnapshotError::Git { args: args.join(" "), stderr });
    }
    Ok(out.stdout)
}
