//! `llms.txt` as llmstxt.org writes it: an H1 first, then sections of links.

use archagent_core::doc::Doc;

use super::problem::{Problem, at};

pub(super) const MODULE: &str = "markdown:llms";

pub(super) fn is_kind(path: &str) -> bool {
    path.rsplit('/').next() == Some("llms.txt")
}

pub(super) fn problems(_path: &str, doc: &Doc) -> Vec<Problem> {
    let mut out = Vec::new();
    match doc.headings.first() {
        Some(h) if h.level == 1 => {}
        Some(h) => out.push(at(
            "untitled-llms-files",
            "h1",
            h.line,
            "the file does not start with an H1 naming the site".into(),
            "Start it with `# Name`.",
        )),
        None => out.push(at(
            "untitled-llms-files",
            "h1",
            1,
            "the file has no H1 naming the site".into(),
            "Start it with `# Name`.",
        )),
    }
    // Under an H2, each list item is a link, with notes after it.
    let sections: Vec<(u32, u32)> = doc
        .headings
        .iter()
        .enumerate()
        .filter(|(_, h)| h.level == 2)
        .map(|(i, h)| (h.line, doc.headings.get(i + 1).map_or(u32::MAX, |next| next.line)))
        .collect();
    for item in
        doc.items.iter().filter(|i| !i.link_first && sections.iter().any(|(from, to)| (*from..*to).contains(&i.line)))
    {
        let message =
            format!("the item `{}` does not start with a link", item.text.chars().take(40).collect::<String>());
        let part = format!("item:{}", item.line);
        out.push(at("unlinked-llms-items", &part, item.line, message, "Write `- [Name](url): notes`."));
    }
    out
}
