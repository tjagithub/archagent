//! `markdown:links`: files, anchors, wikilinks and `@path` imports lead somewhere (ADR 17).

mod resolve;

use std::collections::BTreeSet;

use archagent_core::dialect::Dialect;
use archagent_core::doc::{Link, LinkKind};
use archagent_core::{Finding, Policy};

use crate::Analysis;
use resolve::{Found, Paths};

const MODULE: &str = "markdown:links";

/// The missing path of a `markdown:links` finding.
pub fn missing_link(f: &Finding) -> Option<&str> {
    f.key.strip_prefix(MODULE)?.strip_prefix(':')?.strip_prefix(f.path.as_str())?.strip_prefix(':')
}

/// Claude Code loads `@path` imports from these only.
fn imports(path: &str) -> bool {
    matches!(path.rsplit('/').next(), Some("CLAUDE.md" | "CLAUDE.local.md"))
}

/// A path whose last part has no extension, which a site reads as the route of a page.
fn route(target: &str) -> bool {
    let path = target.split('?').next().unwrap_or_default();
    !path.rsplit('/').next().is_some_and(|name| name.contains('.'))
}

#[hotpath::measure]
pub fn check(analysis: &Analysis, policy: &Policy) -> Vec<Finding> {
    let mut out = Vec::new();
    let paths = Paths::new(analysis);
    // MDX and Quarto sites link to routes, which have no dialect here yet.
    let judged = |p: &str| !(p.ends_with(".mdx") || p.ends_with(".qmd"));
    for (path, facts) in analysis.docs.iter().filter(|(p, _)| judged(p)) {
        let Some(doc) = &facts.doc else { continue };
        let Some(levels) = policy.levels(MODULE, path) else { continue };
        let dialects = policy.dialects.rendering(path, &analysis.site).dialects;
        let obsidian = dialects.contains(&Dialect::Obsidian);
        let docusaurus = dialects.contains(&Dialect::Docusaurus);
        let mut seen = BTreeSet::new();
        let used = |l: &&Link| match l.kind {
            LinkKind::Url => false,
            // Elsewhere a wikilink is text, which `markdown:dialect` reports.
            LinkKind::Wikilink => obsidian,
            LinkKind::Import => imports(path),
            LinkKind::File => !(docusaurus && route(&l.target)),
            LinkKind::Anchor => true,
        };
        for link in doc.links.iter().filter(used) {
            let (name, part, message, fix) = match paths.find(path, link, obsidian) {
                Found::Yes => continue,
                Found::NoFile(to) => {
                    let message = format!("`{}` leads to {to}, which does not exist", link.target);
                    ("missing-link-targets", format!(":{to}"), message, "Correct the path, or add the file.")
                }
                Found::NoAnchor(to, anchor) => {
                    let message = format!("`#{anchor}` names no heading or anchor of {to}");
                    (
                        "missing-anchors",
                        format!("#:{to}#{anchor}"),
                        message,
                        "Use the anchor of a heading that is there.",
                    )
                }
            };
            if !seen.insert(part.clone()) {
                continue;
            }
            let Some(eff) = levels.of(name) else { continue };
            out.push(Finding {
                module: MODULE.into(),
                name: name.into(),
                key: format!("{MODULE}:{path}{part}"),
                path: path.clone(),
                line: link.span.line,
                symbol: None,
                message,
                fix: Some(fix.into()),
                metric: None,
                related: vec![],
                level: eff.level,
                views: eff.views.clone(),
            });
        }
    }
    out
}

#[cfg(test)]
mod tests;
