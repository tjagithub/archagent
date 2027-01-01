use std::sync::Arc;

use archagent_core::dialect::{Dialect, Site};
use archagent_core::facts::FileFacts;
use archagent_core::{Config, Policy};
use proptest::prelude::*;

use super::*;

fn keys(check: fn(&Analysis, &Policy) -> Vec<Finding>, path: &str, text: &str) -> Vec<String> {
    let doc = Some(Box::new(archagent_lang_md::analyze(text)));
    let docs = [(path.to_string(), Arc::new(FileFacts { doc, ..FileFacts::default() }))].into();
    let policy = Policy::new(Config::default()).unwrap();
    let prefix = format!("{path}:");
    check(&Analysis { docs, ..Analysis::default() }, &policy)
        .into_iter()
        .map(|f| f.key.split_once(&prefix).unwrap().1.into())
        .collect()
}

fn skill(path: &str, text: &str) -> Vec<String> {
    keys(check_skill, path, text)
}

fn changelog(text: &str) -> Vec<String> {
    keys(check_changelog, "CHANGELOG.md", text)
}

#[test]
fn a_sound_skill_has_no_finding() {
    assert!(
        skill("skills/pdf/SKILL.md", "---\nname: pdf\ndescription: Reads PDFs. Use for forms.\n---\n# Pdf\n")
            .is_empty()
    );
    assert!(skill("SKILL.md", "---\nname: any-name\ndescription: d\n---\n").is_empty());
}

#[test]
fn a_skill_names_what_it_lacks() {
    assert_eq!(skill("a/SKILL.md", "# A\n"), ["frontmatter#1"]);
    assert_eq!(skill("a/SKILL.md", "---\nx: 1\n---\n"), ["name#1", "description#1"]);
    assert_eq!(skill("a/SKILL.md", "---\nname: A_b\ndescription: d\n---\n"), ["name#1", "name-dir#1"]);
    assert_eq!(skill("a/SKILL.md", "---\nname: a--b\ndescription: d\n---\n"), ["name#1", "name-dir#1"]);
    let long = format!("---\nname: a\ndescription: {}\n---\n", "x".repeat(1025));
    assert_eq!(skill("a/SKILL.md", &long), ["description-long#1"]);
    assert!(skill("a/SKILL.md", "---\na: b: c\n---\n").is_empty(), "a broken frontmatter is structure's");
}

#[test]
fn a_finding_that_is_off_leaves_the_keys_of_the_others() {
    let text = "---\nname: A_b\n---\n";
    let doc = Some(Box::new(archagent_lang_md::analyze(text)));
    let docs = [("a/SKILL.md".to_string(), Arc::new(FileFacts { doc, ..FileFacts::default() }))].into();
    let config = Config::parse("[modules]\nmismatched-skill-names = \"off\"\n", "t").unwrap();
    let found = check_skill(&Analysis { docs, ..Analysis::default() }, &Policy::new(config).unwrap());
    let found: Vec<(&str, &str)> = found.iter().map(|f| (f.name.as_str(), f.key.as_str())).collect();
    assert_eq!(
        found,
        [
            ("invalid-skill-names", "markdown:skill:a/SKILL.md:name#1"),
            ("missing-skill-descriptions", "markdown:skill:a/SKILL.md:description#1")
        ]
    );
}

#[test]
fn only_skill_md_is_a_skill() {
    assert!(skill("a/README.md", "# A\n").is_empty());
}

fn adr(path: &str, text: &str) -> Vec<String> {
    keys(check_adr, path, text)
}

const RECORD: &str = "# 3. Title\n- Status: accepted\n## Context\n## Decision\n## Consequences\n";

#[test]
fn a_sound_decision_record_has_no_finding() {
    assert!(adr("docs/adr/0003-title.md", RECORD).is_empty());
    assert!(
        adr("adr/0003-t.md", "---\nstatus: accepted\n---\n# Use X\n## Context and Problem Statement\n## Decision Outcome\n### Consequences\n")
            .is_empty()
    );
}

#[test]
fn a_decision_record_names_what_it_lacks() {
    assert_eq!(
        adr("docs/adr/0003-t.md", "# 3. T\n- Status: ok\n## Context\n"),
        ["section:decision#1", "section:consequences#1"]
    );
    assert_eq!(adr("docs/adr/0003-t.md", "# 3. T\n## Context\n## Decision\n## Consequences\n"), ["status#1"]);
    assert_eq!(adr("docs/adr/0004-t.md", RECORD), ["number#1"]);
}

#[test]
fn only_numbered_files_in_an_adr_directory_are_records() {
    for path in ["docs/adr/README.md", "docs/adr/template.md", "docs/0003-t.md", "docs/adr/003-t.md"] {
        assert!(adr(path, "# T\n").is_empty(), "{path}");
    }
}

#[test]
fn two_records_of_one_number_are_named() {
    let docs = ["docs/adr/0003-a.md", "docs/adr/0003-b.md", "other/adr/0003-c.md"].map(|p| {
        (
            p.to_string(),
            Arc::new(FileFacts { doc: Some(Box::new(archagent_lang_md::analyze(RECORD))), ..FileFacts::default() }),
        )
    });
    let policy = Policy::new(Config::default()).unwrap();
    let found = check_adr(&Analysis { docs: docs.into(), ..Analysis::default() }, &policy);
    let twice: Vec<_> = found.iter().filter(|f| f.key.contains("number-twice")).map(|f| f.path.as_str()).collect();
    assert_eq!(twice, ["docs/adr/0003-b.md"]);
}

#[test]
fn llms_txt_starts_with_an_h1_and_lists_links() {
    let good = "# Site\n> About.\n## Docs\n- [Guide](g.md): how\n";
    assert!(keys(check_llms, "llms.txt", good).is_empty());
    assert_eq!(keys(check_llms, "llms.txt", "## Docs\n"), ["h1#1"]);
    assert_eq!(keys(check_llms, "llms.txt", "plain\n"), ["h1#1"]);
    assert_eq!(keys(check_llms, "llms.txt", "# S\n## Docs\n- no link\n"), ["item:3#1"]);
    assert!(keys(check_llms, "docs/readme.txt", "x").is_empty());
}

#[test]
fn an_agent_file_with_frontmatter_or_too_long_is_named() {
    assert!(keys(check_agent_file, "CLAUDE.md", "# Rules\n- a\n").is_empty());
    assert_eq!(keys(check_agent_file, "AGENTS.md", "---\na: 1\n---\n# R\n"), ["frontmatter#1"]);
    assert_eq!(keys(check_agent_file, "sub/CLAUDE.md", &"line\n".repeat(201)), ["long#1"]);
    assert!(keys(check_agent_file, "README.md", &"line\n".repeat(201)).is_empty());
}

#[test]
fn a_template_blank_is_named() {
    let text = "Copyright [yyyy] [name of copyright owner]\n\nContact: [INSERT CONTACT METHOD].\n";
    assert_eq!(
        keys(check_template, "LICENSE.md", text),
        ["blank:[yyyy]#1", "blank:[name of copyright owner]#1", "blank:[insert contact method]#1"]
    );
    assert!(keys(check_template, "LICENSE.md", "Copyright 2026 Ada\n").is_empty());
}

fn site_keys(path: &str, text: &str) -> Vec<String> {
    let site = Site { generators: vec![(String::new(), Dialect::Jekyll)], ..Site::default() };
    let doc = Some(Box::new(archagent_lang_md::analyze(text)));
    let docs = [(path.to_string(), Arc::new(FileFacts { doc, ..FileFacts::default() }))].into();
    let policy = Policy::new(Config::default()).unwrap();
    let prefix = format!("{path}:");
    check_site(&Analysis { docs, site, ..Analysis::default() }, &policy)
        .into_iter()
        .map(|f| f.key.split_once(&prefix).unwrap().1.into())
        .collect()
}

#[test]
fn a_jekyll_post_needs_a_dated_name_and_frontmatter() {
    assert!(site_keys("_posts/2026-01-02-hi.md", "---\ntitle: Hi\ndate: 2026-01-02\n---\n").is_empty());
    assert_eq!(site_keys("_posts/hi.md", "---\na: 1\n---\n"), ["post-name#1"]);
    assert_eq!(site_keys("_posts/2026-01-02-hi.md", "# Hi\n"), ["post-frontmatter#1"]);
    assert_eq!(site_keys("about.md", "---\ndate: soon\n---\n"), ["date#1"]);
}

#[test]
fn a_sound_changelog_has_no_finding() {
    let text = "# Changelog\n## [Unreleased]\n### Added\n- x\n## [1.1.0] - 2026-02-01\n### Fixed\n## [1.0.0] - 2026-01-01 [YANKED]\n";
    assert!(changelog(text).is_empty());
}

#[test]
fn a_changelog_names_its_odd_headings() {
    assert_eq!(changelog("# C\n## 1.0\n"), ["release:10#1"]);
    assert_eq!(changelog("# C\n## [1.0.0]\n"), ["release:100#1"]);
    assert_eq!(changelog("# C\n## [1.0.0] - 2026-01-01\n### Misc\n"), ["type:misc#1"]);
    assert_eq!(changelog("# C\n## [1.0.0] - 2026-01-01\n## [1.1.0] - 2026-02-01\n"), ["order:110---2026-02-01#1"]);
}

proptest! {
    #[test]
    fn plain_prose_is_no_finding_in_either(text in "[a-zA-Z0-9 .,\n]{0,200}") {
        prop_assert!(changelog(&text).is_empty());
    }
}
