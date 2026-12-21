//! Markdown facts: frontmatter, headings, links, code fences and syntax uses (ADR 17).
//! comrak parses with its extensions on. Syntax it does not know is found by scanning the text outside code.

mod front;
mod imports;
mod position;
mod scan;
mod tree;

use archagent_core::doc::Doc;

/// Files read as Markdown.
pub fn is_markdown(path: &str) -> bool {
    let name = path.rsplit('/').next().unwrap_or(path);
    [".md", ".markdown", ".mdx", ".qmd"].iter().any(|e| name.ends_with(e))
        || matches!(name, "llms.txt" | "llms-full.txt")
}

pub fn analyze(src: &str) -> Doc {
    let mut doc = Doc { frontmatter: front::read(src), ..Doc::default() };
    // Blank lines in place of the frontmatter keep every position.
    let skip = doc.frontmatter.as_ref().map_or(0, |f| f.end_line as usize);
    let body: String = src.split_inclusive('\n').enumerate().map(|(i, l)| if i < skip { "\n" } else { l }).collect();
    let mut prose = position::Masked::new(&body);
    tree::walk(&body, &mut doc, &mut prose);
    scan::scan(&prose, &doc.links, &mut doc.syntax, &mut doc.ids);
    imports::read(&prose, &mut doc.links);
    doc.syntax.sort_by_key(|s| (s.span.line, s.span.column, s.feature));
    doc
}

#[cfg(test)]
mod tests;
