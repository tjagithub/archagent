//! What the Markdown adapter reports about one document (ADR 17).

use serde::Serialize;

/// Lines and byte columns from 1; the end is inclusive.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
pub struct Span {
    pub line: u32,
    pub column: u32,
    pub end_line: u32,
    pub end_column: u32,
}

#[derive(Debug, Clone, Serialize)]
pub struct Frontmatter {
    /// `yaml` or `toml`.
    pub format: &'static str,
    pub end_line: u32,
    /// The mapping, or why it does not parse.
    pub values: Result<serde_json::Map<String, serde_json::Value>, String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Heading {
    pub level: u8,
    pub text: String,
    /// The slug as GitHub builds it.
    pub anchor: String,
    pub line: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum LinkKind {
    /// A path, relative to the document or to the site root.
    File,
    /// A heading in the same document.
    Anchor,
    Url,
    Wikilink,
    /// `@path`, which Claude Code loads from a `CLAUDE.md`.
    Import,
}

#[derive(Debug, Clone, Serialize)]
pub struct Link {
    pub kind: LinkKind,
    /// Without the fragment.
    pub target: String,
    /// After `#`: a heading, or `^id` for a block.
    pub fragment: Option<String>,
    /// An image, or a `![[…]]` embed.
    pub embed: bool,
    pub span: Span,
}

#[derive(Debug, Clone, Serialize)]
pub struct Fence {
    /// The first word of the info string.
    pub language: String,
    pub span: Span,
}

/// One use of syntax that not every renderer shows.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Syntax {
    pub feature: &'static str,
    pub span: Span,
}

/// A list item, with the text of its first paragraph.
#[derive(Debug, Clone, Serialize)]
pub struct Item {
    pub line: u32,
    pub text: String,
    /// The first thing in the item is a link.
    pub link_first: bool,
}

/// A block quote, with its text.
#[derive(Debug, Clone, Serialize)]
pub struct Quote {
    pub line: u32,
    pub text: String,
}

/// Text that a template leaves to fill in, such as `[INSERT CONTACT METHOD]` or `[yyyy]`.
#[derive(Debug, Clone, Serialize)]
pub struct Placeholder {
    pub line: u32,
    pub text: String,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct Doc {
    /// Lines of the text, frontmatter included.
    pub lines: u32,
    pub items: Vec<Item>,
    pub quotes: Vec<Quote>,
    pub placeholders: Vec<Placeholder>,
    pub frontmatter: Option<Frontmatter>,
    pub headings: Vec<Heading>,
    pub links: Vec<Link>,
    pub fences: Vec<Fence>,
    pub syntax: Vec<Syntax>,
    /// Targets a fragment can name besides headings: HTML ids, explicit heading IDs, and block IDs as `^id`.
    pub ids: Vec<String>,
}
