//! The [`Port`] through which an answer reaches the daemon's state, or the process.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use archagent_core::Compared;
use archagent_core::claims::{Holder, Joined};
use archagent_core::clash::Clash;
use archagent_engine::{CheckOutput, Engine, Hidden};

/// What an answer needs from the daemon, or from the process when no daemon runs.
pub trait Port {
    fn engine(&mut self, root: &Path) -> anyhow::Result<Arc<Engine>>;
    /// The session works in `root` from here on. Returns how many findings that must pass were open there before.
    fn enter(&mut self, root: &Path) -> anyhow::Result<usize>;
    /// What `text` at `path`, relative to `root`, would break. Nothing is written.
    fn check_edit(&mut self, root: &Path, path: &str, text: &str) -> anyhow::Result<Vec<Compared>>;
    /// The other worktrees the session works in.
    fn worktrees(&mut self, root: &Path) -> anyhow::Result<Vec<PathBuf>>;
    /// The check at the end of a turn, without what the session was sent before. None when that cannot be known
    /// and the turn goes on `again` only because a check blocked its end.
    fn next(&mut self, root: &Path, again: bool) -> anyhow::Result<Option<CheckOutput>>;
    /// What a changed `archagent.toml` hides and the session was not sent; as `next` for `again`.
    fn hidden(&mut self, root: &Path, again: bool) -> anyhow::Result<Option<Hidden>>;
    /// Other sessions' claims that cover `path`, which would get `text`. With none, the session claims its context.
    fn claim_edit(&mut self, _root: &Path, _path: &str, _text: &str) -> anyhow::Result<Vec<Holder>> {
        Ok(vec![])
    }
    /// Where `text` at `path` would not merge with what another session made of the file in its worktree.
    fn trial_edit(&mut self, _root: &Path, _path: &str, _text: &str) -> anyhow::Result<Vec<Clash>> {
        Ok(vec![])
    }
    /// The same for every file the session changed in `root`, without what it was sent before.
    fn trial_turn(&mut self, _root: &Path) -> anyhow::Result<Vec<Clash>> {
        Ok(vec![])
    }
    /// Sessions the user let into this session's claims since it was last told.
    fn joined(&mut self) -> anyhow::Result<Vec<Joined>> {
        Ok(vec![])
    }
    /// Keeps the state of the other worktrees as the session starts, so `elsewhere` can tell what changed since.
    fn mark_elsewhere(&mut self, _root: &Path) -> anyhow::Result<()> {
        Ok(())
    }
    /// Worktrees that changed since the last look though the session edits nothing there and no other one works there.
    fn elsewhere(&mut self, _root: &Path) -> anyhow::Result<Vec<PathBuf>> {
        Ok(vec![])
    }
    /// Whether `next` leaves out what it returned before.
    fn remembers(&self) -> bool {
        true
    }
    /// The conversation `id` was left while its process goes on, so its session and claims end.
    fn leave(&mut self, _id: &str) -> anyhow::Result<()> {
        Ok(())
    }
    /// Keeps the title the user gave the session.
    fn titled(&mut self, _title: &str) -> anyhow::Result<()> {
        Ok(())
    }
}
