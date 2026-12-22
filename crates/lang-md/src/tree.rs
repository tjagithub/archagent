//! Facts from comrak's tree. Code and math are blanked in `prose`, so the scan does not read them.

mod html;
mod link;

use std::ops::Range;

use archagent_core::doc::{Doc, Fence, Heading, Item, Quote, Span, Syntax};
use comrak::nodes::{AstNode, NodeCodeBlock, NodeValue, Sourcepos};
use comrak::{Anchorizer, Arena, Options, parse_document};

use crate::position::Masked;

fn options() -> Options<'static> {
    let mut o = Options::default();
    let e = &mut o.extension;
    (e.table, e.tasklist, e.strikethrough, e.autolink, e.footnotes) = (true, true, true, true, true);
    (e.math_dollars, e.math_code, e.description_lists, e.wikilinks_title_after_pipe) = (true, true, true, true);
    o
}

fn span(p: Sourcepos) -> Span {
    let n = |v: usize| u32::try_from(v).unwrap_or(u32::MAX);
    Span { line: n(p.start.line), column: n(p.start.column), end_line: n(p.end.line), end_column: n(p.end.column) }
}

pub(crate) fn walk(body: &str, doc: &mut Doc, prose: &mut Masked) {
    let arena = Arena::new();
    let root = parse_document(&arena, body, &options());
    let mut anchors = Anchorizer::new();
    for node in root.descendants() {
        let data = node.data.borrow();
        let at = span(data.sourcepos);
        let feature = match &data.value {
            NodeValue::Heading(h) => {
                let text = text_of(node);
                let anchor = anchors.anchorize(&text);
                doc.headings.push(Heading { level: h.level, text, anchor, line: at.line });
                None
            }
            NodeValue::Item(_) | NodeValue::TaskItem(_) => {
                doc.items.push(item(node, at.line));
                matches!(data.value, NodeValue::TaskItem(_)).then_some("gfm.tasklist")
            }
            NodeValue::BlockQuote => {
                doc.quotes.push(Quote { line: at.line, text: text_of(node) });
                None
            }
            NodeValue::CodeBlock(block) => {
                prose.blank(prose.range(at));
                code_block(block, at, doc)
            }
            NodeValue::Code(_) => {
                prose.blank(prose.range(at));
                None
            }
            NodeValue::Math(math) if math.display_math || stands_alone(&prose.text, prose.range(at)) => {
                prose.blank(prose.range(at));
                Some(if math.display_math { "math.block" } else { "math.inline" })
            }
            NodeValue::HtmlBlock(h) => html::read(&h.literal, at.line, doc, &mut anchors),
            NodeValue::HtmlInline(h) => html::read(h, at.line, doc, &mut anchors),
            NodeValue::Table(_) => Some("gfm.table"),
            NodeValue::Strikethrough(_) => Some("gfm.strikethrough"),
            NodeValue::FootnoteReference(_) => Some("footnote"),
            NodeValue::DescriptionList => Some("definition-list"),
            NodeValue::Link(l) => link::read(&l.url, false, at, doc, prose),
            NodeValue::Image(l) => link::read(&l.url, true, at, doc, prose),
            NodeValue::WikiLink(l) => Some(link::wikilink(&l.url, at, doc, prose)),
            _ => None,
        };
        if let Some(feature) = feature {
            doc.syntax.push(Syntax { feature, span: at });
        }
    }
}

fn item<'a>(node: &'a AstNode<'a>, line: u32) -> Item {
    let first = node.first_child();
    let text = first.map(text_of).unwrap_or_default();
    let link_first =
        first.and_then(|p| p.first_child()).is_some_and(|c| matches!(c.data.borrow().value, NodeValue::Link(_)));
    Item { line, text, link_first }
}

/// Records the fence; the feature, when its language is one that only some renderers run.
fn code_block(block: &NodeCodeBlock, at: Span, doc: &mut Doc) -> Option<&'static str> {
    let language = block.info.split_whitespace().next().unwrap_or_default().to_string();
    let feature = match language.as_str() {
        "mermaid" => Some("mermaid"),
        l if l.starts_with('{') => Some("quarto.cell"),
        _ => None,
    };
    if block.fenced {
        doc.fences.push(Fence { language, span: at });
    }
    feature
}

/// Whether the dollars of inline math touch no word, as github.com asks: `no$psx` is a name.
fn stands_alone(text: &str, range: Range<usize>) -> bool {
    let before = text[..range.start].trim_end_matches('$').chars().next_back();
    let after = text[range.end..].trim_start_matches('$').chars().next();
    !before.into_iter().chain(after).any(char::is_alphanumeric)
}

fn text_of<'a>(node: &'a AstNode<'a>) -> String {
    let mut out = String::new();
    for part in node.descendants() {
        match &part.data.borrow().value {
            NodeValue::Text(t) => out.push_str(t),
            NodeValue::Code(c) => out.push_str(&c.literal),
            NodeValue::Math(m) => out.push_str(&m.literal),
            NodeValue::SoftBreak | NodeValue::LineBreak => out.push(' '),
            _ => {}
        }
    }
    out
}
