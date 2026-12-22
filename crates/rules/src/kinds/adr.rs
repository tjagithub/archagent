//! An architecture decision record: `NNNN-title.md` in an `adr` directory, with context, decision and consequences.

use archagent_core::doc::Doc;

use super::problem::Problem;

pub(super) const MODULE: &str = "markdown:adr";

/// The number that starts the file name, when the name is `NNNN-title.md` (four digits or more).
pub(super) fn number(path: &str) -> Option<u64> {
    let (_, name) = path.rsplit_once('/').unwrap_or(("", path));
    let digits: String = name.chars().take_while(char::is_ascii_digit).collect();
    (digits.len() >= 4 && name[digits.len()..].starts_with('-') && name.ends_with(".md"))
        .then(|| digits.parse().ok())?
}

pub(super) fn is_kind(path: &str) -> bool {
    let dir = path.rsplit('/').nth(1);
    matches!(dir, Some("adr" | "adrs" | "decisions")) && number(path).is_some()
}

fn has(doc: &Doc, word: &str) -> bool {
    let word = word.to_ascii_lowercase();
    doc.headings.iter().filter(|h| (2..=3).contains(&h.level)).any(|h| h.text.to_ascii_lowercase().starts_with(&word))
}

pub(super) fn problems(path: &str, doc: &Doc) -> Vec<Problem> {
    let mut out = Vec::new();
    for (word, fix) in [
        ("Context", "Add `## Context`: the forces that led to the decision."),
        ("Decision", "Add `## Decision`: what was decided."),
        ("Consequences", "Add `## Consequences`: what follows, good and bad."),
    ] {
        if !has(doc, word) {
            let message = format!("the decision record has no `{word}` section");
            out.push((format!("section:{}", word.to_ascii_lowercase()), 1, None, message, fix));
        }
    }
    let front = doc.frontmatter.as_ref().and_then(|f| f.values.as_ref().ok()).is_some_and(|v| v.contains_key("status"));
    let listed = doc.items.iter().any(|i| i.text.trim_start().to_ascii_lowercase().starts_with("status:"));
    if !(front || listed || has(doc, "Status")) {
        let message = "the decision record states no status".to_string();
        out.push((
            "status".into(),
            1,
            None,
            message,
            "Add `- Status: accepted`, or `proposed`, `rejected`, `deprecated`.",
        ));
    }
    // adr-tools writes `# 3. Title`; the number is that of the file name.
    let title = doc.headings.iter().find(|h| h.level == 1);
    let written = title.and_then(|h| h.text.split_once(". ")).and_then(|(n, _)| n.parse::<u64>().ok());
    if let (Some(h), Some(written), Some(file)) = (title, written, number(path))
        && written != file
    {
        let message = format!("the title numbers the record {written}, its file name {file}");
        out.push((
            "number".into(),
            h.line,
            Some(h.text.clone()),
            message,
            "Make the number of the title and the file name the same.",
        ));
    }
    out
}
