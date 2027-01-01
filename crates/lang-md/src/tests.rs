use archagent_core::doc::{Doc, LinkKind};
use proptest::prelude::*;

use super::*;

fn features(doc: &Doc) -> Vec<&'static str> {
    doc.syntax.iter().map(|s| s.feature).collect()
}

/// A name that only looks like a citation or math.
#[test]
fn link_text_and_dollars_inside_words_are_no_feature() {
    for text in [
        "see [@babel/core](https://babeljs.io) now\n",
        "by [@ann]\n\n[@ann]: https://github.com/ann\n",
        "no$psx and no$gba\n",
    ] {
        assert_eq!(features(&analyze(text)), Vec::<&str>::new(), "{text:?}");
    }
}

/// One fixture per feature: the text, and exactly the features it uses.
#[test]
fn each_feature_is_found() {
    let cases: &[(&str, &[&str])] = &[
        ("| a |\n|---|\n| 1 |\n", &["gfm.table"]),
        ("- [x] done\n", &["gfm.tasklist"]),
        ("~~gone~~\n", &["gfm.strikethrough"]),
        ("see https://example.com now\n", &["gfm.autolink"]),
        ("a[^1]\n\n[^1]: note\n", &["footnote"]),
        ("term\n: meaning\n", &["definition-list"]),
        ("$x + 1$\n", &["math.inline"]),
        ("$$x$$\n", &["math.block"]),
        ("<!-- hidden -->\n", &["html.comment"]),
        ("```mermaid\ngraph TD\n```\n", &["mermaid"]),
        ("```{python}\n1\n```\n", &["quarto.cell"]),
        ("[[Note]]\n", &["obsidian.wikilink"]),
        ("![[img.png]]\n", &["obsidian.embed"]),
        ("==mark==\n", &["obsidian.highlight"]),
        ("%%a\n\nb%%\n", &["obsidian.comment"]),
        ("a line ^block-1\n", &["obsidian.block-id"]),
        ("> [!NOTE]\n> text\n", &["github.alert"]),
        ("> [!tip]- Title\n> text\n", &["obsidian.callout", "obsidian.callout.fold"]),
        ("> [!abstract]\n", &["obsidian.callout"]),
        ("as said [@key, p. 2]\n", &["pandoc.citation"]),
        ("::: {.callout-note}\ntext\n:::\n", &["pandoc.div", "pandoc.div"]),
        ("# Title {#id .cls}\n", &["pandoc.attributes"]),
        ("{{< ref \"a.md\" >}}\n", &["shortcode"]),
        ("{{ page.title }}\n", &["liquid.output"]),
        ("{% if a %}\n", &["liquid.tag"]),
    ];
    for (text, expected) in cases {
        assert_eq!(features(&analyze(text)), *expected, "{text:?}");
    }
    // The matrix and the adapter name the same features, each with a fixture here.
    let mut fixtures: Vec<&str> = cases.iter().flat_map(|(_, f)| f.iter().copied()).collect();
    fixtures.sort_unstable();
    fixtures.dedup();
    let mut matrix: Vec<&str> = archagent_core::dialect::FEATURES.iter().map(|f| f.id).collect();
    matrix.sort_unstable();
    assert_eq!(fixtures, matrix);
}

#[test]
fn code_and_link_destinations_are_not_prose() {
    let text = "`[[a]] ==b== {{ c }}`\n\n    %% d %%\n\n```\n> [!NOTE]\n::: x\n```\n\n[e](f%%20g%%.md) <https://x.org/==y==>\n";
    assert_eq!(features(&analyze(text)), Vec::<&str>::new());
}

#[test]
fn headings_links_and_fences() {
    let doc = analyze(
        "---\ntitle: T\n---\n# A `b`\n## A b\n[c](d.md#e) [f](#g) ![h](https://i.j/k.png) [[l#^m|n]]\n```rs\n```\n",
    );
    let headings: Vec<_> = doc.headings.iter().map(|h| (h.level, h.text.as_str(), h.anchor.as_str(), h.line)).collect();
    assert_eq!(headings, [(1, "A b", "a-b", 4), (2, "A b", "a-b-1", 5)]);
    let links: Vec<_> = doc.links.iter().map(|l| (l.kind, l.target.as_str(), l.fragment.as_deref(), l.embed)).collect();
    assert_eq!(
        links,
        [
            (LinkKind::File, "d.md", Some("e"), false),
            (LinkKind::Anchor, "", Some("g"), false),
            (LinkKind::Url, "https://i.j/k.png", None, true),
            (LinkKind::Wikilink, "l", Some("^m"), false),
        ]
    );
    assert_eq!((doc.fences[0].language.as_str(), doc.fences[0].span.line), ("rs", 7));
}

#[test]
fn explicit_heading_ids_are_targets() {
    let doc = analyze(
        "# A {#one}\n## B {/* #two */}\n## C <!-- #three -->\n## D {#four .cls}\ntext {#five}\n```\n# E {#six}\n```\n",
    );
    assert_eq!(doc.ids, ["one", "two", "three", "four"]);
}

#[test]
fn html_headings_are_headings_and_commented_ones_are_not() {
    let doc = analyze(
        "<div align=center>\n<h1>\n  <img src=x> My <b>tool</b>\n</h1>\n</div>\n\n<!--\n<h1>old</h1>\n-->\n\n## B\n",
    );
    let headings: Vec<_> = doc.headings.iter().map(|h| (h.level, h.text.as_str(), h.line)).collect();
    assert_eq!(headings, [(1, "My tool", 2), (2, "B", 11)]);
}

#[test]
fn frontmatter() {
    let values = |text: &str| analyze(text).frontmatter.map(|f| (f.format, f.values));
    let (format, yaml) = values("---\nname: a\n---\n").unwrap();
    assert_eq!((format, yaml.unwrap()["name"].as_str()), ("yaml", Some("a")));
    let (format, toml) = values("+++\nname = \"b\"\n+++\n").unwrap();
    assert_eq!((format, toml.unwrap()["name"].as_str()), ("toml", Some("b")));
    for bad in ["---\ndescription: a: b\n---\n", "---\n- a\n---\n", "+++\nname =\n+++\n"] {
        assert!(values(bad).unwrap().1.is_err(), "{bad:?}");
    }
    assert!(values("---\n\n# a\n---\n").unwrap().1.unwrap().is_empty());
    assert!(values("---\n\ntext\n").is_none(), "an unclosed marker is a thematic break");
    assert_eq!(analyze("---\nk: '[[x]]'\n---\n").syntax, []);
}

#[test]
fn markdown_files_by_name() {
    assert!(["a.md", "d/b.mdx", "c.qmd", "e.markdown", "llms.txt", "d/llms-full.txt"].into_iter().all(is_markdown));
    assert!(!["a.ts", "notes.txt", "md", "Cargo.toml"].into_iter().any(is_markdown));
}

/// Pieces that open and close the constructs the adapter reads.
fn text() -> impl Strategy<Value = String> {
    let piece = prop::sample::select(vec![
        "[", "]", "(", ")", "!", "`", "```", "$", "%%", "==", "{{", "}}", "{%", "%}", "<", ">", "> [!", "#", "|", "-",
        "^", "@", ":::", "---", " ", "\n", "é", "\r\n", "a", "http://x", "~~", "\\", "\t", "+",
    ]);
    prop::collection::vec(piece, 0..40).prop_map(|p| p.concat())
}

proptest! {
    #[test]
    fn any_text_is_read_and_spans_lie_in_it(src in text()) {
        let lines = u32::try_from(src.split('\n').count()).unwrap();
        for s in analyze(&src).syntax {
            prop_assert!(s.span.line >= 1 && s.span.line <= s.span.end_line && s.span.end_line <= lines, "{s:?}");
        }
    }

    #[test]
    fn nothing_inside_a_fence_is_a_use(src in text()) {
        let doc = analyze(&format!("~~~~~~\n{src}\n~~~~~~\n"));
        prop_assert_eq!(features(&doc), Vec::<&str>::new());
        prop_assert!(doc.links.is_empty() && doc.headings.is_empty());
    }
}
