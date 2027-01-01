//! Markdown dialects (ADR 17): which renderer reads a file, and which syntax it shows.

use std::fmt;

use serde::Deserialize;

/// A renderer profile. Each names the version and document its features come from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Deserialize)]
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
    /// MDX 3 with the remark-gfm defaults of Astro, which `.mdx` files use.
    Mdx,
    /// Docusaurus 3 (docusaurus.io, 2027-01-01): MDX, admonitions and heading IDs. What its config can turn on
    /// counts as shown, as the config is code and is not read.
    Docusaurus,
    /// Pandoc's Markdown (pandoc.org/MANUAL, 3.x defaults).
    Pandoc,
    /// Quarto 1.x: Pandoc's Markdown, executable cells, shortcodes and Mermaid.
    Quarto,
    /// Hugo's Goldmark with its default extensions (gohugo.io, "Configure markup").
    Hugo,
    /// Jekyll 4 with kramdown's GFM input, which is Jekyll's default, then Liquid.
    Jekyll,
}

impl Dialect {
    pub fn as_str(self) -> &'static str {
        match self {
            Dialect::Commonmark => "commonmark",
            Dialect::Gfm => "gfm",
            Dialect::Github => "github",
            Dialect::Obsidian => "obsidian",
            Dialect::Agent => "agent",
            Dialect::Mdx => "mdx",
            Dialect::Docusaurus => "docusaurus",
            Dialect::Pandoc => "pandoc",
            Dialect::Quarto => "quarto",
            Dialect::Hugo => "hugo",
            Dialect::Jekyll => "jekyll",
        }
    }
}

use Dialect::{Agent, Commonmark, Docusaurus, Gfm, Github, Hugo, Jekyll, Mdx, Obsidian, Pandoc, Quarto};

mod site;
pub use site::{Site, detect};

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

const EVERY: &[Dialect] = &[Commonmark, Gfm, Github, Obsidian, Agent, Docusaurus, Pandoc, Quarto, Hugo, Jekyll];
const TABLES: &[Dialect] = &[Gfm, Github, Obsidian, Mdx, Docusaurus, Pandoc, Quarto, Hugo, Jekyll];
const GFM_TEXT: &[Dialect] = &[Gfm, Github, Obsidian, Agent, Mdx, Docusaurus, Pandoc, Quarto, Hugo, Jekyll];
const AUTOLINK: &[Dialect] = &[Gfm, Github, Obsidian, Agent, Mdx, Docusaurus, Hugo];
const NOTES: &[Dialect] = &[Github, Obsidian, Mdx, Docusaurus, Pandoc, Quarto, Hugo, Jekyll];
const DEFINITIONS: &[Dialect] = &[Pandoc, Quarto, Hugo, Jekyll];
const MATH: &[Dialect] = &[Github, Obsidian, Docusaurus, Pandoc, Quarto, Jekyll];
const MERMAID: &[Dialect] = &[Github, Obsidian, Docusaurus, Quarto];
const SITES: &[Dialect] = &[Github, Obsidian];
const VAULT: &[Dialect] = &[Obsidian];
const PANDOC: &[Dialect] = &[Pandoc, Quarto];
const FENCED: &[Dialect] = &[Docusaurus, Pandoc, Quarto];
const SHORTCODE: &[Dialect] = &[Hugo, Quarto];
const QUARTO: &[Dialect] = &[Quarto];
const LIQUID: &[Dialect] = &[Jekyll];

/// The matrix. It changes in a reviewed commit, like a rule.
pub const FEATURES: [Feature; 25] = [
    feature("html.comment", "an HTML comment", EVERY, "Delete it, or in MDX write `{/* … */}`."),
    feature("gfm.table", "a table", TABLES, "Write it as a list."),
    feature("gfm.tasklist", "a task list", GFM_TEXT, "Write a plain list and say what is done in words."),
    feature("gfm.strikethrough", "strikethrough", GFM_TEXT, "Delete the struck text, or say that it no longer holds."),
    feature("gfm.autolink", "a bare URL", AUTOLINK, "Write it as `<URL>` or `[text](URL)`."),
    feature("footnote", "a footnote", NOTES, "Put the note in the text, or link to it."),
    feature("definition-list", "a definition list", DEFINITIONS, "Write `- **term**: meaning`."),
    feature("math.inline", "inline math", MATH, "Put the expression in a code span."),
    feature("math.block", "a math block", MATH, "Put the expression in a fenced code block."),
    feature("mermaid", "a Mermaid diagram", MERMAID, "Describe it in a list, or link to a rendered image."),
    feature("quarto.cell", "a Quarto code cell", QUARTO, "Use a plain fence with the language alone."),
    feature("github.alert", "an alert", SITES, "Write a quote that starts with a bold label: `> **Note:** …`."),
    feature("obsidian.callout", "an Obsidian callout", VAULT, "Use `> [!NOTE]`, or a quote that starts in bold."),
    feature("obsidian.callout.fold", "a foldable callout", VAULT, "Drop the `+` or `-` after the callout type."),
    feature("obsidian.wikilink", "a wikilink", VAULT, "Write a relative link: `[text](path.md)`."),
    feature("obsidian.embed", "an embed", VAULT, "Link to the file: `[text](path.md)`, or `![alt](image.png)`."),
    feature("obsidian.highlight", "a highlight", VAULT, "Use bold."),
    feature("obsidian.comment", "a `%%` comment", VAULT, "Write `<!-- … -->`."),
    feature("obsidian.block-id", "a block ID", VAULT, "Link to a heading instead."),
    feature("pandoc.citation", "a citation", PANDOC, "Link to the source. Put a literal `[@name]` in a code span."),
    feature("pandoc.div", "a fenced div", FENCED, "Write a quote, or plain paragraphs."),
    feature("pandoc.attributes", "an attribute block", FENCED, "Delete it."),
    feature("shortcode", "a shortcode", SHORTCODE, "Write the Markdown it stands for, or put it in a code span."),
    feature("liquid.output", "a Liquid output tag", LIQUID, "Write the value, or put the braces in a code span."),
    feature("liquid.tag", "a Liquid tag", LIQUID, "Delete it, or put it in a code span."),
];

pub fn find(id: &str) -> Option<&'static Feature> {
    FEATURES.iter().find(|f| f.id == id)
}

/// Who renders one file, and what `archagent.toml` changes for it.
#[derive(Debug, Clone)]
pub struct Rendering {
    /// All of them render the file, so a feature must show in each.
    pub dialects: Vec<Dialect>,
    pub allow: Vec<String>,
    pub deny: Vec<String>,
    /// Features that the renderer's own config turns off; `allow` overrides it.
    pub off: Vec<&'static str>,
}

impl Rendering {
    pub fn renders(&self, id: &str) -> bool {
        let listed = |list: &[String]| list.iter().any(|f| f == id);
        let shown = || find(id).is_some_and(|f| self.dialects.iter().all(|d| f.renders.contains(d)));
        !listed(&self.deny) && (listed(&self.allow) || (!self.off.contains(&id) && shown()))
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
