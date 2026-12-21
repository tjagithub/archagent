//! `@path` imports, as Claude Code reads them outside code.

use std::sync::LazyLock;

use archagent_core::doc::{Link, LinkKind};
use regex::Regex;

use crate::position::Masked;

/// A space in the path is written `\ `.
static IMPORT: LazyLock<Option<Regex>> = LazyLock::new(|| Regex::new(r"(?m)(?:^|[\s(])@((?:\\ |[^\s`\\])+)").ok());

/// Only what reads as a file: a mention such as `@name` or `@scope/package` is left alone.
fn names_a_file(path: &str) -> bool {
    let name = path.rsplit('/').next().unwrap_or_default();
    let extension = name.rsplit_once('.').is_some_and(|(stem, e)| {
        !stem.is_empty() && (1..=5).contains(&e.len()) && e.chars().all(|c| c.is_ascii_alphabetic())
    });
    path.starts_with("./") || path.starts_with("../") || extension
}

pub(crate) fn read(prose: &Masked, out: &mut Vec<Link>) {
    for found in IMPORT.iter().flat_map(|r| r.captures_iter(&prose.text)) {
        let Some(path) = found.get(1) else { continue };
        let trimmed = path.as_str().trim_end_matches(['.', ',', ';', ':', '!', '?', ')', '"', '\'', '*', '_']);
        let target = trimmed.replace("\\ ", " ");
        if names_a_file(&target) {
            let span = prose.span(path.start() - 1..path.start() + trimmed.len());
            out.push(Link { kind: LinkKind::Import, target, fragment: None, embed: false, span });
        }
    }
}
