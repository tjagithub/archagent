//! `CODE_OF_CONDUCT.md` and `LICENSE.md` that still hold a template's blank.

use archagent_core::doc::Doc;

use super::problem::{Problem, at};

pub(super) const MODULE: &str = "markdown:template";

pub(super) fn is_kind(path: &str) -> bool {
    matches!(path.rsplit('/').next(), Some("CODE_OF_CONDUCT.md" | "LICENSE.md" | "LICENSE.txt" | "LICENSE" | "COPYING"))
}

pub(super) fn problems(_path: &str, doc: &Doc) -> Vec<Problem> {
    doc.placeholders
        .iter()
        .map(|p| {
            let message = format!("the template's blank `{}` is not filled in", p.text);
            let part = format!("blank:{}", p.text.to_ascii_lowercase());
            at(MODULE, &part, p.line, message, "Write the real value in its place.")
        })
        .collect()
}
