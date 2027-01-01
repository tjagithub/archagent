//! The name of each finding: what `archagent.toml` can set to a level of its own, and `archagent explain` explains.
//! As in rustc's lints, a name is plural and reads after "allow" (`docs/arc42/08-concepts/diagnostics.md`).

mod code;
mod entry;
mod kinds;
mod markdown;

use serde::Serialize;

use crate::dialect::{FEATURES, Feature};
use crate::level::Level;

const DIALECT: &str = "markdown:dialect";

/// The rules that are not signatures, and what each reports.
pub const RULES: [(&str, &str); 18] = [
    ("markdown:adr", "a decision record without context, decision, consequences or status, or with a number twice"),
    ("markdown:agent-file", "a CLAUDE.md or AGENTS.md with frontmatter, which is read as text, or too long"),
    ("markdown:llms", "an llms.txt that does not start with an H1 or whose list items are not links"),
    ("complexity", "a function that is too complex to read easily"),
    ("coupling", "an import between files that different rule files judge"),
    ("cycles", "files that import each other in a loop"),
    ("layers", "an import that the layer list does not allow"),
    ("markdown:changelog", "a CHANGELOG.md heading that Keep a Changelog does not allow"),
    ("markdown:dialect", "Markdown syntax that the file's renderer does not show"),
    ("markdown:links", "a link, anchor or `@path` import that leads nowhere"),
    ("markdown:site", "a Jekyll post that is not built, or a date that is not one"),
    ("markdown:template", "a CODE_OF_CONDUCT.md or LICENSE that still holds a template blank"),
    ("markdown:skill", "a SKILL.md whose frontmatter lacks a sound name or description"),
    ("markdown:structure", "frontmatter that does not parse, not one H1, or a skipped heading level"),
    ("package-paths", "a relative import into another workspace package"),
    ("type-cycles", "files that import each other in a loop, but only through types"),
    ("types:any-crossing", "an `any` that enters a path from another layer, a package, a global or a caller"),
    ("unresolved", "an import of a file that does not exist"),
];

/// The built-in signatures. `[[signature]]` blocks add others.
pub const SIGNATURES: [(&str, &str); 4] = [
    ("signature:conflicting-truth", "one constant with two values"),
    ("signature:duplicate-definition", "the same definition written twice"),
    ("signature:shadowing", "a name that hides another with a different meaning"),
    ("signature:homonym", "one exported name for two different things in a context"),
];

/// One kind of finding, as `archagent explain` shows it.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Name {
    pub name: &'static str,
    pub rule: &'static str,
    /// The level when `archagent.toml` sets none.
    pub default: Level,
    pub what: String,
    pub why: String,
    #[serde(skip_serializing_if = "str::is_empty")]
    pub example: &'static str,
    #[serde(skip_serializing_if = "str::is_empty")]
    pub see: &'static str,
}

/// What a built-in rule reports.
pub fn about(rule: &str) -> Option<&'static str> {
    RULES.iter().chain(&SIGNATURES).find(|(name, _)| *name == rule).map(|(_, about)| *about)
}

fn written() -> impl Iterator<Item = &'static entry::Explained> {
    code::CODE.iter().chain(&markdown::DOCUMENTS).chain(&kinds::KINDS)
}

/// Each name and its rule, without the text.
pub fn ids() -> impl Iterator<Item = (&'static str, &'static str)> {
    written().map(|e| (e.id, e.rule)).chain(FEATURES.iter().map(|f| (f.id, DIALECT)))
}

fn of_feature(f: &Feature) -> Name {
    let shown: Vec<&str> = f.renders.iter().map(|d| d.as_str()).collect();
    Name {
        name: f.id,
        rule: DIALECT,
        default: Level::default_for(DIALECT),
        what: format!("{} where the file's renderer does not show it", f.what),
        why: format!(
            "A renderer without this syntax prints its characters, or drops it. These show it: {}. For the others: {} \
             `allow` in a [[markdown]] block permits it for some paths.",
            shown.join(", "),
            f.fix
        ),
        example: "",
        see: "",
    }
}

pub fn all() -> Vec<Name> {
    let entries = written().map(|e| Name {
        name: e.id,
        rule: e.rule,
        default: Level::default_for(e.rule),
        what: e.what.or_else(|| about(e.rule)).unwrap_or_default().into(),
        why: e.why.into(),
        example: e.example,
        see: e.see,
    });
    entries.chain(FEATURES.iter().map(of_feature)).collect()
}

#[cfg(test)]
mod tests;
