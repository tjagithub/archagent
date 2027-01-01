//! Syntax that comrak does not know, found in the text outside code and links.

use std::ops::Range;
use std::sync::LazyLock;

use archagent_core::doc::{Doc, Link, Placeholder};
use regex::Regex;

use crate::position::Masked;

static FEATURES: LazyLock<Vec<(&str, Regex)>> = LazyLock::new(|| {
    [
        ("obsidian.highlight", r"==[^=\s](?:[^=\n]*[^=\s])?=="),
        ("obsidian.comment", r"%%(?s:.*?)%%"),
        ("obsidian.block-id", r"(?m)(?:^|[ \t])\^[A-Za-z0-9-]+[ \t]*$"),
        ("pandoc.citation", r"\[-?@[A-Za-z0-9_][^\]\n]*\]"),
        ("pandoc.div", r"(?m)^ {0,3}:::.*$"),
        ("pandoc.attributes", r"(?m)(?:^#{1,6} .*|\)|\])[ \t]*\{[#.][^{}\n]*\}"),
        ("shortcode", r"\{\{(?:<.*?>|%.*?%)\}\}"),
        ("liquid.output", r"\{\{[^<%{}\n][^{}\n]*\}\}"),
        ("liquid.tag", r"\{%-?[ \t]*[a-z]+[^\n]*?%\}"),
    ]
    .into_iter()
    .filter_map(|(feature, pattern)| Some((feature, Regex::new(pattern).ok()?)))
    .collect()
});

static PLACEHOLDER: LazyLock<Option<Regex>> = LazyLock::new(|| {
    let pattern = r"(?i)\[INSERT [^\]\n]*\]|\[(?:yyyy|year|fullname|full name|name of copyright owner|name of author)\]|<(?:year|copyright holders?|name of author)>";
    Regex::new(pattern).ok()
});

static CALLOUT: LazyLock<Option<Regex>> =
    LazyLock::new(|| Regex::new(r"(?m)^ {0,3}(?:> ?)+\[!([A-Za-z-]+)\]([+-]?)[ \t]*(.*)$").ok());

/// An explicit heading ID: `{#id}`, or Docusaurus's `{/* #id */}` and `<!-- #id -->`.
static HEADING_ID: LazyLock<Option<Regex>> = LazyLock::new(|| {
    let pattern = r"(?m)^ {0,3}#{1,6}[ \t].*(?:\{|\{/\*[ \t]*|<!--[ \t]*)#([^\s{}*>]+)[^{}\n]*(?:\}|-->)[ \t\r]*$";
    Regex::new(pattern).ok()
});

/// The alert types github.com renders.
const ALERTS: [&str; 5] = ["note", "tip", "important", "warning", "caution"];

/// `[@name]` that is the text or the reference of a link, or the label of its definition, cites nothing.
fn links_somewhere(prose: &Masked, range: &Range<usize>, links: &[Link]) -> bool {
    let to = range.end;
    let defines = prose.text[to..].starts_with(':') && {
        let line = prose.text[..range.start].rsplit('\n').next().unwrap_or_default();
        line.trim().is_empty()
    };
    let inside = |l: &Link| {
        let link = prose.range(l.span);
        link.start <= range.start && to <= link.end
    };
    defines || links.iter().any(inside)
}

pub(crate) fn scan(prose: &Masked, doc: &mut Doc) {
    let Doc { links, syntax: out, ids, placeholders, .. } = doc;
    let links: &[Link] = links;
    let mut add = |feature, range| out.push(archagent_core::doc::Syntax { feature, span: prose.span(range) });
    for (feature, pattern) in FEATURES.iter() {
        for found in pattern.find_iter(&prose.text) {
            if *feature == "pandoc.citation" && links_somewhere(prose, &found.range(), links) {
                continue;
            }
            add(feature, found.range());
        }
    }
    let block_ids = FEATURES.iter().filter(|(feature, _)| *feature == "obsidian.block-id");
    ids.extend(block_ids.flat_map(|(_, p)| p.find_iter(&prose.text)).map(|m| m.as_str().trim().to_string()));
    let heading_ids = HEADING_ID.iter().flat_map(|p| p.captures_iter(&prose.text));
    ids.extend(heading_ids.filter_map(|c| Some(c.get(1)?.as_str().to_string())));
    for found in PLACEHOLDER.iter().flat_map(|p| p.find_iter(&prose.text)) {
        let line = prose.span(found.range()).line;
        placeholders.push(Placeholder { line, text: found.as_str().into() });
    }
    for found in CALLOUT.iter().flat_map(|c| c.captures_iter(&prose.text)) {
        let (Some(all), Some(kind), Some(fold), Some(title)) = (found.get(0), found.get(1), found.get(2), found.get(3))
        else {
            continue;
        };
        let shared = ALERTS.contains(&kind.as_str().to_ascii_lowercase().as_str()) && title.as_str().trim().is_empty();
        add(if shared { "github.alert" } else { "obsidian.callout" }, all.range());
        if !fold.as_str().is_empty() {
            add("obsidian.callout.fold", all.range());
        }
    }
}
