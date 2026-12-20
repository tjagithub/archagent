//! Links, images and wikilinks.

use archagent_core::doc::{Doc, Link, LinkKind, Span};

use crate::position::Masked;

fn split(url: &str) -> (String, Option<String>) {
    match url.split_once('#') {
        Some((target, fragment)) => (target.into(), Some(fragment.into())),
        None => (url.into(), None),
    }
}

fn has_scheme(url: &str) -> bool {
    let scheme = |s: &str| s.len() > 1 && s.chars().all(|c| c.is_ascii_alphanumeric() || "+.-".contains(c));
    url.starts_with("//") || url.split_once(':').is_some_and(|(s, _)| scheme(s))
}

/// The feature when the link is one that only GFM makes from bare text.
pub(super) fn read(url: &str, embed: bool, span: Span, doc: &mut Doc, prose: &mut Masked) -> Option<&'static str> {
    let range = prose.range(span);
    let source = &prose.text[range.clone()];
    let bare = !embed && !source.starts_with(['[', '<']) && !source.is_empty();
    // A destination is not prose.
    let destination = if bare || source.starts_with('<') { Some(0) } else { source.rfind("](").map(|i| i + 1) };
    if let Some(i) = destination {
        prose.blank(range.start + i..range.end);
    }
    let (kind, target, fragment) = if has_scheme(url) {
        (LinkKind::Url, url.to_string(), None)
    } else {
        let (target, fragment) = split(url);
        (if target.is_empty() { LinkKind::Anchor } else { LinkKind::File }, target, fragment)
    };
    doc.links.push(Link { kind, target, fragment, embed, span });
    bare.then_some("gfm.autolink")
}

pub(super) fn wikilink(url: &str, span: Span, doc: &mut Doc, prose: &mut Masked) -> &'static str {
    let range = prose.range(span);
    // comrak's span of an embed takes in its `!`.
    let embed = prose.text[range.clone()].starts_with('!');
    prose.blank(range);
    let (target, fragment) = split(url);
    doc.links.push(Link { kind: LinkKind::Wikilink, target, fragment, embed, span });
    if embed { "obsidian.embed" } else { "obsidian.wikilink" }
}
