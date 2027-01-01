//! `CLAUDE.md` and `AGENTS.md`: plain text that an agent loads whole.

use archagent_core::doc::Doc;

use super::problem::{Problem, at};

pub(super) const MODULE: &str = "markdown:agent-file";

/// Claude Code's memory docs ask for fewer lines than this.
const LONG: u32 = 200;

pub(super) fn is_kind(path: &str) -> bool {
    matches!(path.rsplit('/').next(), Some("CLAUDE.md" | "CLAUDE.local.md" | "AGENTS.md"))
}

pub(super) fn problems(_path: &str, doc: &Doc) -> Vec<Problem> {
    let mut out = Vec::new();
    if doc.frontmatter.is_some() {
        let message = "the frontmatter is not read: the harness loads the file as text, block and all".to_string();
        out.push(at(
            "unread-frontmatter",
            "frontmatter",
            1,
            message,
            "Delete the block, or move its keys into the text.",
        ));
    }
    if doc.lines > LONG {
        let message = format!(
            "the file is {} lines; long instructions are followed less well, and over {LONG} lines is long",
            doc.lines
        );
        let fix = "Move detail to files that it imports with `@path`, or to docs it names.";
        out.push(at("long-agent-files", "long", 1, message, fix));
    }
    out
}
