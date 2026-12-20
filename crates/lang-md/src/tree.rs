//! Facts from comrak's tree. Code and math are blanked in `prose`, so the scan does not read them.

mod html;
mod link;

use archagent_core::doc::{Doc, Fence, Heading, Span, Syntax};
use comrak::nodes::{AstNode, NodeValue, Sourcepos};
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
            NodeValue::CodeBlock(block) => {
                let language = block.info.split_whitespace().next().unwrap_or_default().to_string();
                prose.blank(prose.range(at));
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
            NodeValue::Code(_) => {
                prose.blank(prose.range(at));
                None
            }
            NodeValue::Math(math) => {
                prose.blank(prose.range(at));
                Some(if math.display_math { "math.block" } else { "math.inline" })
            }
            NodeValue::HtmlBlock(h) => html::read(&h.literal, at.line, doc, &mut anchors),
            NodeValue::HtmlInline(h) => html::read(h, at.line, doc, &mut anchors),
            NodeValue::Table(_) => Some("gfm.table"),
            NodeValue::TaskItem(_) => Some("gfm.tasklist"),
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
