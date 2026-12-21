use std::sync::Arc;

use archagent_core::dialect::Site;
use archagent_core::facts::FileFacts;
use archagent_core::{Config, Policy};
use proptest::prelude::*;

use super::*;

fn analysis(path: &str, text: &str, github: bool) -> Analysis {
    let facts = FileFacts { doc: Some(Box::new(archagent_lang_md::analyze(text))), ..FileFacts::default() };
    let docs = [(path.to_string(), Arc::new(facts))].into();
    Analysis { docs, site: Site { github, ..Site::default() }, ..Analysis::default() }
}

fn keys(path: &str, text: &str, github: bool) -> Vec<String> {
    let policy = Policy::new(Config::default()).unwrap();
    check(&analysis(path, text, github), &policy).into_iter().map(|f| f.key).collect()
}

const TABLE: &str = "| a |\n| - |\n| 1 |\n";

#[test]
fn a_table_is_a_finding_in_an_agent_file_only() {
    assert_eq!(keys("CLAUDE.md", TABLE, true), ["markdown:dialect:CLAUDE.md:gfm.table#1"]);
    assert_eq!(keys("docs/a.md", TABLE, true), Vec::<String>::new());
}

#[test]
fn a_wikilink_is_a_finding_outside_a_vault() {
    let found = keys("a.md", "[[b]] and [[c]]\n", false);
    assert_eq!(found, ["markdown:dialect:a.md:obsidian.wikilink#1", "markdown:dialect:a.md:obsidian.wikilink#2"]);
}

#[test]
fn mdx_and_quarto_files_are_judged_by_their_own_dialect() {
    assert_eq!(keys("a.mdx", "<!-- x -->\n", true), ["markdown:dialect:a.mdx:html.comment#1"]);
    assert_eq!(keys("a.qmd", "[[b]]\n", true), ["markdown:dialect:a.qmd:obsidian.wikilink#1"]);
    assert!(keys("a.qmd", "::: {.callout-note}\nx\n:::\n", true).is_empty());
}

proptest! {
    #[test]
    fn plain_prose_never_is_a_finding(text in "[a-zA-Z0-9 .,\n]{0,200}", github in any::<bool>()) {
        prop_assert!(keys("CLAUDE.md", &text, github).is_empty());
    }
}
