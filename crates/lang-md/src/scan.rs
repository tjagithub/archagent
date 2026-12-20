//! Syntax that comrak does not know, found in the text outside code and links.

use std::sync::LazyLock;

use archagent_core::doc::Syntax;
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

static CALLOUT: LazyLock<Option<Regex>> =
    LazyLock::new(|| Regex::new(r"(?m)^ {0,3}(?:> ?)+\[!([A-Za-z-]+)\]([+-]?)[ \t]*(.*)$").ok());

/// The alert types github.com renders.
const ALERTS: [&str; 5] = ["note", "tip", "important", "warning", "caution"];

pub(crate) fn scan(prose: &Masked, out: &mut Vec<Syntax>) {
    let mut add = |feature, range| out.push(Syntax { feature, span: prose.span(range) });
    for (feature, pattern) in FEATURES.iter() {
        for found in pattern.find_iter(&prose.text) {
            add(feature, found.range());
        }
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
