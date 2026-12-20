//! Markdown dialects (ADR 17): which renderer reads a file, and which syntax it shows.

use std::fmt;

use serde::Deserialize;

/// A renderer profile. Each names the version and document its features come from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Dialect {
    /// CommonMark 0.31.2, <https://spec.commonmark.org/0.31.2/>.
    Commonmark,
    /// GFM 0.29-gfm (2019-04-06), <https://github.github.com/gfm/>.
    Gfm,
    /// github.com as docs.github.com "Writing on GitHub" describes it on 2026-12-20.
    Github,
    /// Obsidian Help "Obsidian Flavored Markdown" and "Advanced formatting syntax" on 2026-12-20.
    Obsidian,
    /// Read raw by a harness or a model: CommonMark, and the GFM syntax that reads well as text (ADR 17).
    Agent,
}

impl Dialect {
    pub fn as_str(self) -> &'static str {
        match self {
            Dialect::Commonmark => "commonmark",
            Dialect::Gfm => "gfm",
            Dialect::Github => "github",
            Dialect::Obsidian => "obsidian",
            Dialect::Agent => "agent",
        }
    }
}

use Dialect::{Agent, Commonmark, Gfm, Github, Obsidian};

pub struct Feature {
    pub id: &'static str,
    pub what: &'static str,
    /// What to write where the feature does not render.
    pub fix: &'static str,
    pub renders: &'static [Dialect],
}

const fn feature(id: &'static str, what: &'static str, renders: &'static [Dialect], fix: &'static str) -> Feature {
    Feature { id, what, fix, renders }
}

const EVERY: &[Dialect] = &[Commonmark, Gfm, Github, Obsidian, Agent];
const GFM_TEXT: &[Dialect] = &[Gfm, Github, Obsidian, Agent];
const GFM: &[Dialect] = &[Gfm, Github, Obsidian];
const SITES: &[Dialect] = &[Github, Obsidian];
const VAULT: &[Dialect] = &[Obsidian];
const NONE: &[Dialect] = &[];

/// The matrix. It changes in a reviewed commit, like a rule.
pub const FEATURES: [Feature; 25] = [
    feature("html.comment", "an HTML comment", EVERY, "Delete it."),
    feature("gfm.table", "a table", GFM, "Write it as a list."),
    feature("gfm.tasklist", "a task list", GFM_TEXT, "Write a plain list and say what is done in words."),
    feature("gfm.strikethrough", "strikethrough", GFM_TEXT, "Delete the struck text, or say that it no longer holds."),
    feature("gfm.autolink", "a bare URL", GFM_TEXT, "Write it as `<URL>` or `[text](URL)`."),
    feature("footnote", "a footnote", SITES, "Put the note in the text, or link to it."),
    feature("definition-list", "a definition list", NONE, "Write `- **term**: meaning`."),
    feature("math.inline", "inline math", SITES, "Put the expression in a code span."),
    feature("math.block", "a math block", SITES, "Put the expression in a fenced code block."),
    feature("mermaid", "a Mermaid diagram", SITES, "Describe it in a list, or link to a rendered image."),
    feature("quarto.cell", "a Quarto code cell", NONE, "Use a plain fence with the language alone."),
    feature("github.alert", "an alert", SITES, "Write a quote that starts with a bold label: `> **Note:** …`."),
    feature("obsidian.callout", "an Obsidian callout", VAULT, "Use `> [!NOTE]`, or a quote that starts in bold."),
    feature("obsidian.callout.fold", "a foldable callout", VAULT, "Drop the `+` or `-` after the callout type."),
    feature("obsidian.wikilink", "a wikilink", VAULT, "Write a relative link: `[text](path.md)`."),
    feature("obsidian.embed", "an embed", VAULT, "Link to the file: `[text](path.md)`, or `![alt](image.png)`."),
    feature("obsidian.highlight", "a highlight", VAULT, "Use bold."),
    feature("obsidian.comment", "a `%%` comment", VAULT, "Write `<!-- … -->`."),
    feature("obsidian.block-id", "a block ID", VAULT, "Link to a heading instead."),
    feature("pandoc.citation", "a citation", NONE, "Link to the source. Put a literal `[@name]` in a code span."),
    feature("pandoc.div", "a fenced div", NONE, "Write a quote, or plain paragraphs."),
    feature("pandoc.attributes", "an attribute block", NONE, "Delete it."),
    feature("shortcode", "a shortcode", NONE, "Write the Markdown it stands for, or put it in a code span."),
    feature("liquid.output", "a Liquid output tag", NONE, "Write the value, or put the braces in a code span."),
    feature("liquid.tag", "a Liquid tag", NONE, "Delete it, or put it in a code span."),
];

pub fn find(id: &str) -> Option<&'static Feature> {
    FEATURES.iter().find(|f| f.id == id)
}

/// What the repository says about who renders its documents.
#[derive(Debug, Clone, Default)]
pub struct Site {
    /// The `origin` remote is on github.com.
    pub github: bool,
    /// Directories that hold `.obsidian/`, as `""` or with a trailing `/`.
    pub vaults: Vec<String>,
}

impl Site {
    pub fn new<'a>(github: bool, paths: impl Iterator<Item = &'a str>) -> Self {
        let mut vaults: Vec<String> = paths.filter_map(vault).map(str::to_string).collect();
        vaults.sort();
        vaults.dedup();
        Self { github, vaults }
    }
}

fn vault(path: &str) -> Option<&str> {
    let at = if path.starts_with(".obsidian/") { 0 } else { path.find("/.obsidian/")? + 1 };
    Some(&path[..at])
}

/// Files a harness or a model reads by name.
const AGENT_FILES: [&str; 6] = ["CLAUDE.md", "CLAUDE.local.md", "AGENTS.md", "SKILL.md", "llms.txt", "llms-full.txt"];

/// Who renders one file, and what `archagent.toml` changes for it.
#[derive(Debug, Clone)]
pub struct Rendering {
    /// All of them render the file, so a feature must show in each.
    pub dialects: Vec<Dialect>,
    pub allow: Vec<String>,
    pub deny: Vec<String>,
}

impl Rendering {
    pub fn renders(&self, id: &str) -> bool {
        let listed = |list: &[String]| list.iter().any(|f| f == id);
        let shown = || find(id).is_some_and(|f| self.dialects.iter().all(|d| f.renders.contains(d)));
        !listed(&self.deny) && (listed(&self.allow) || shown())
    }

    /// Whether `archagent.toml` refuses the feature, whatever the dialect shows.
    pub fn denies(&self, id: &str) -> bool {
        self.deny.iter().any(|f| f == id)
    }
}

impl fmt::Display for Rendering {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let names: Vec<&str> = self.dialects.iter().map(|d| d.as_str()).collect();
        f.write_str(&names.join(" and "))
    }
}

/// The renderers of a file that no `[[markdown]]` block names a dialect for.
pub fn detect(path: &str, site: &Site) -> Vec<Dialect> {
    let name = path.rsplit('/').next().unwrap_or(path);
    if site.vaults.iter().any(|v| path.starts_with(v.as_str())) {
        // A vault on GitHub is read in both places: strict first.
        if site.github { vec![Obsidian, Github] } else { vec![Obsidian] }
    } else if AGENT_FILES.contains(&name) {
        vec![Agent]
    } else if site.github {
        vec![Github]
    } else {
        vec![Gfm]
    }
}
