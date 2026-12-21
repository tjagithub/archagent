//! Raw HTML: its comments, and the headings a renderer shows like Markdown ones.

use std::sync::LazyLock;

use archagent_core::doc::{Doc, Heading};
use comrak::Anchorizer;
use regex::Regex;

static HEADING: LazyLock<Option<Regex>> =
    LazyLock::new(|| Regex::new(r"(?is)<h([1-6])(?:\s[^>]*)?>(.*?)</h[1-6]\s*>").ok());
static COMMENT: LazyLock<Option<Regex>> = LazyLock::new(|| Regex::new(r"(?s)<!--.*?-->").ok());
static ID: LazyLock<Option<Regex>> =
    LazyLock::new(|| Regex::new(r#"(?is)<[a-z][^>]*?\s(?:id|name)\s*=\s*["']?([^"'\s>]+)"#).ok());
static TAG: LazyLock<Option<Regex>> = LazyLock::new(|| Regex::new(r"<[^>]*>").ok());

/// `line` is where the HTML starts. The feature when it opens with a comment.
pub(super) fn read(html: &str, line: u32, doc: &mut Doc, anchors: &mut Anchorizer) -> Option<&'static str> {
    // A commented heading is not shown; its line breaks stay, to count lines.
    let shown = COMMENT.as_ref().map_or_else(
        || html.into(),
        |c| c.replace_all(html, |found: &regex::Captures| found[0].chars().filter(|c| *c == '\n').collect::<String>()),
    );
    // One tag may carry both `id` and `name`.
    for tag in TAG.iter().flat_map(|t| t.find_iter(&shown)) {
        doc.ids.extend(
            ID.iter().flat_map(|i| i.captures_iter(tag.as_str())).filter_map(|c| Some(c.get(1)?.as_str().into())),
        );
    }
    for found in HEADING.iter().flat_map(|h| h.captures_iter(&shown)) {
        let (Some(all), Some(level), Some(inner)) = (found.get(0), found.get(1), found.get(2)) else { continue };
        let text = TAG.as_ref().map_or_else(|| inner.as_str().into(), |t| t.replace_all(inner.as_str(), ""));
        let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
        let above = u32::try_from(shown[..all.start()].matches('\n').count()).unwrap_or(u32::MAX);
        let anchor = anchors.anchorize(&text);
        let level = level.as_str().parse().unwrap_or(1);
        doc.headings.push(Heading { level, text, anchor, line: line.saturating_add(above) });
    }
    html.trim_start().starts_with("<!--").then_some("html.comment")
}
