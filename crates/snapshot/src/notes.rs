//! Git notes and trailers for recorded and accepted findings (ADR 16), after jdx's tak: notes under
//! `refs/notes/archagent` merge with `cat_sort_uniq`, fetch into a scratch ref and push without force.

use gix::bstr::ByteSlice;

use crate::{Repo, Result, SnapshotError, Spec, cli, git};

pub const NOTES_REF: &str = "refs/notes/archagent";
/// Fetches land here, never on the local ref, so records not yet pushed survive.
const REMOTE_REF: &str = "refs/notes/archagent-remote";
const PUSH_ATTEMPTS: u32 = 5;

impl Repo {
    /// The note on commit `sha`, if it has one.
    pub fn note(&self, sha: &str) -> Option<String> {
        let repo = git::open(&self.root).ok()?;
        let tip = git::rev(&repo, NOTES_REF)?;
        // Notes trees fan out as `ab/cdef…` once they grow, so try each depth.
        (0..4.min(sha.len() / 2)).find_map(|depth| {
            let mut path: String = (0..depth).map(|i| format!("{}/", &sha[i * 2..i * 2 + 2])).collect();
            path.push_str(&sha[depth * 2..]);
            git::text_at(&repo, &tip, &path).ok().flatten()
        })
    }

    /// Replaces the note on commit `sha`.
    pub fn set_note(&self, sha: &str, text: &str) -> Result<()> {
        self.committing(&["notes", "--ref", NOTES_REF, "add", "-f", "-F", "-", sha], Some(text)).map(drop)
    }

    /// Fetches the remote's notes and merges them into the local ref. False when the remote has none.
    pub fn fetch_notes(&self, remote: &str) -> Result<bool> {
        let spec = format!("+{NOTES_REF}:{REMOTE_REF}");
        match cli::run(&self.root, &["fetch", "--quiet", remote, &spec]) {
            Err(SnapshotError::Git { stderr, .. }) if stderr.contains("couldn't find remote ref") => return Ok(false),
            r => drop(r?),
        }
        if self.rev(NOTES_REF).is_some() {
            self.committing(&["notes", "--ref", NOTES_REF, "merge", "-q", "-s", "cat_sort_uniq", REMOTE_REF], None)?;
        } else {
            cli::run(&self.root, &["update-ref", NOTES_REF, REMOTE_REF])?;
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
            match cli::run(&self.root, &["push", "--quiet", remote, &spec]) {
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
        let repo = git::open(&self.root)?;
        let id = |rev: &str| repo.rev_parse_single(rev).map(|id| id.detach()).map_err(git::err);
        let walk = repo.rev_walk([id(to)?]).with_hidden([id(from)?]).all().map_err(git::err)?;
        let mut found = Vec::new();
        for info in walk {
            let commit = info.map_err(git::err)?.object().map_err(git::err)?;
            let Some(body) = commit.message().map_err(git::err)?.body() else { continue };
            for t in body.trailers().filter(|t| t.token.eq_ignore_ascii_case(key.as_bytes())) {
                let value = t.value.to_str_lossy().trim().to_string();
                if !value.is_empty() {
                    found.push((commit.id.to_string(), value));
                }
            }
        }
        Ok(found)
    }

    /// The text of `path` in commit `sha`, or `None` when the commit has no such file.
    pub fn file_at(&self, sha: &str, path: &str) -> Result<Option<String>> {
        git::text_at(&git::open(&self.root)?, sha, path)
    }

    /// Runs a git command that writes a commit, with a fallback identity when none is configured.
    fn committing(&self, args: &[&str], input: Option<&str>) -> Result<Vec<u8>> {
        let has_identity = git::open(&self.root)?.config_snapshot().string("user.email").is_some();
        cli::committing(&self.root, args, input, has_identity)
    }
}
