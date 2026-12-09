//! Git notes and trailers for recorded and accepted findings (ADR 16), after jdx's tak: notes under
//! `refs/notes/archagent` merge with `cat_sort_uniq`, fetch into a scratch ref and push without force.

use std::io::Write;
use std::process::{Command, Stdio};

use crate::{Repo, Result, SnapshotError, Spec, git};

pub const NOTES_REF: &str = "refs/notes/archagent";
/// Fetches land here, never on the local ref, so records not yet pushed survive.
const REMOTE_REF: &str = "refs/notes/archagent-remote";
const PUSH_ATTEMPTS: u32 = 5;

impl Repo {
    /// The note on commit `sha`, if it has one.
    pub fn note(&self, sha: &str) -> Option<String> {
        let out = git::run(&self.root, &["notes", "--ref", NOTES_REF, "show", sha]).ok()?;
        Some(String::from_utf8_lossy(&out).into_owned())
    }

    /// Replaces the note on commit `sha`.
    pub fn set_note(&self, sha: &str, text: &str) -> Result<()> {
        self.committing(&["notes", "--ref", NOTES_REF, "add", "-f", "-F", "-", sha], Some(text)).map(drop)
    }

    /// Fetches the remote's notes and merges them into the local ref. False when the remote has none.
    pub fn fetch_notes(&self, remote: &str) -> Result<bool> {
        let spec = format!("+{NOTES_REF}:{REMOTE_REF}");
        match git::run(&self.root, &["fetch", "--quiet", remote, &spec]) {
            Err(SnapshotError::Git { stderr, .. }) if stderr.contains("couldn't find remote ref") => return Ok(false),
            r => drop(r?),
        }
        if self.rev(NOTES_REF).is_some() {
            self.committing(&["notes", "--ref", NOTES_REF, "merge", "-q", "-s", "cat_sort_uniq", REMOTE_REF], None)?;
        } else {
            git::run(&self.root, &["update-ref", NOTES_REF, REMOTE_REF])?;
        }
        Ok(true)
    }

    /// Pushes the notes without force. A rejected push fetches, merges and tries again, so no writer's
    /// records are lost (tak saw a forced push wipe 60 records).
    pub fn push_notes(&self, remote: &str) -> Result<()> {
        if self.rev(NOTES_REF).is_none() {
            return Err(SnapshotError::Git { args: "push".into(), stderr: format!("nothing recorded in {NOTES_REF}") });
        }
        let spec = format!("{NOTES_REF}:{NOTES_REF}");
        let mut last = None;
        for _ in 0..PUSH_ATTEMPTS {
            match git::run(&self.root, &["push", "--quiet", remote, &spec]) {
                Ok(_) => return Ok(()),
                Err(e) => last = Some(e),
            }
            self.fetch_notes(remote)?;
        }
        Err(last.unwrap_or_else(|| SnapshotError::Git { args: "push".into(), stderr: "no attempt".into() }))
    }

    /// The commit a spec stands on: HEAD for the worktree and the index.
    pub fn commit_of(&self, spec: &Spec) -> Result<Option<String>> {
        match spec {
            Spec::Worktree | Spec::Staged => Ok(self.rev("HEAD")),
            _ => Ok(self.resolve(spec)?.map(|(sha, _)| sha)),
        }
    }

    /// Values of trailer `key` on the commits in `from..to`, each with its commit.
    pub fn trailers(&self, from: &str, to: &str, key: &str) -> Result<Vec<(String, String)>> {
        let format = format!("--format=%H%x00%(trailers:key={key},valueonly,separator=%x00,unfold)%x01");
        let range = format!("{from}..{to}");
        let out = git::run(&self.root, &["log", "--no-show-signature", &format, "--end-of-options", &range, "--"])?;
        let text = String::from_utf8_lossy(&out);
        let mut found = Vec::new();
        for commit in text.split('\u{1}') {
            let mut fields = commit.trim_start_matches('\n').split('\0');
            let Some(sha) = fields.next().filter(|s| !s.is_empty()) else { continue };
            for value in fields.map(str::trim).filter(|v| !v.is_empty()) {
                found.push((sha.to_string(), value.to_string()));
            }
        }
        Ok(found)
    }

    /// The text of `path` in commit `sha`, or `None` when the commit has no such file.
    pub fn file_at(&self, sha: &str, path: &str) -> Result<Option<String>> {
        let listed = git::run(&self.root, &["ls-tree", "--full-tree", sha, "--", path])?;
        if listed.is_empty() {
            return Ok(None);
        }
        let out = git::run(&self.root, &["cat-file", "blob", &format!("{sha}:{path}")])?;
        Ok(Some(String::from_utf8_lossy(&out).into_owned()))
    }

    /// Runs a git command that writes a commit, with a fallback identity when none is configured.
    fn committing(&self, args: &[&str], input: Option<&str>) -> Result<Vec<u8>> {
        let mut cmd = Command::new("git");
        cmd.arg("-C").arg(&self.root);
        if git::run(&self.root, &["config", "user.email"]).is_err() {
            cmd.args(["-c", "user.name=archagent", "-c", "user.email=archagent@localhost"]);
        }
        cmd.args(args).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped());
        let mut child = cmd.spawn()?;
        if let (Some(text), Some(mut stdin)) = (input, child.stdin.take()) {
            stdin.write_all(text.as_bytes())?;
        }
        let out = child.wait_with_output()?;
        if !out.status.success() {
            let stderr = String::from_utf8_lossy(&out.stderr).trim().to_string();
            return Err(SnapshotError::Git { args: args.join(" "), stderr });
        }
        Ok(out.stdout)
    }
}
