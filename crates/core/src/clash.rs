//! What a trial merge of two worktrees finds (ADR 18).

use std::path::PathBuf;

/// Lines that two changes of one file both replace, as each side has them. A side that removed them is empty.
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash)]
pub struct Hunk {
    pub ours: String,
    pub theirs: String,
}

/// A file that would not merge with the same file in another session's worktree.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Clash {
    pub path: String,
    pub session: String,
    pub title: Option<String>,
    pub worktree: PathBuf,
    /// Empty when git does not merge the file by lines, such as a binary one.
    pub hunks: Vec<Hunk>,
}
