//! `check_edit`: an edit judged against the worktree before it is written.

mod support;

use archagent_core::Compared;
use archagent_engine::{Engine, GATED};
use archagent_snapshot::Spec;
use proptest::prelude::*;
use support::{CONFIG, ORDER, git, put, repo};

fn keys(c: &[Compared]) -> Vec<&str> {
    c.iter().map(|c| c.finding.key.as_str()).collect()
}

const BREAK: &str = "layers:src/domain/order.ts:src/infra/db.ts";

#[test]
fn a_layer_break_is_found_and_nothing_is_written() {
    let tmp = repo(CONFIG);
    let d = tmp.path();
    let engine = Engine::open(d).unwrap();
    assert_eq!(keys(&engine.check_edit("src/domain/order.ts", ORDER).unwrap()), [BREAK]);
    assert!(!d.join("src/domain/order.ts").exists(), "check_edit wrote the file");
    assert!(engine.check_edit("src/domain/order.ts", "export const o = 1;\n").unwrap().is_empty());
}

#[test]
fn a_file_that_no_adapter_reads_is_never_judged() {
    let tmp = repo(CONFIG);
    let engine = Engine::open(tmp.path()).unwrap();
    assert!(engine.check_edit("src/domain/notes.txt", ORDER).unwrap().is_empty());
}

#[test]
fn a_document_edit_is_judged_by_its_dialect_and_frontmatter() {
    let structure = "[modules]\n\"markdown:structure\" = \"enforce\"\n\"markdown:dialect\" = \"enforce\"\n";
    let tmp = repo(&CONFIG.replace("[modules]\n", structure));
    let engine = Engine::open(tmp.path()).unwrap();
    let found =
        |path, text| engine.check_edit(path, text).unwrap().into_iter().map(|c| c.finding.key).collect::<Vec<_>>();
    assert_eq!(found("CLAUDE.md", "# t\n\n| a |\n| - |\n| 1 |\n"), ["markdown:dialect:CLAUDE.md:gfm.table#1"]);
    assert_eq!(found("a.md", "---\na: b: c\n---\n# t\n"), ["markdown:structure:a.md:frontmatter#1"]);
    assert!(found("a.md", "# t\n\n# u\n").is_empty(), "other structure rules wait for the end of the work");
}

#[test]
fn a_site_config_that_is_code_names_the_dialect() {
    let tmp = repo(&CONFIG.replace("[modules]\n", "[modules]\n\"markdown:dialect\" = \"enforce\"\n"));
    let admonition = ":::note\n\ntext\n\n:::\n";
    put(tmp.path(), "www/docs/a.md", "# a\n");
    let found = || Engine::open(tmp.path()).unwrap().check_edit("www/docs/b.md", admonition).unwrap().len();
    assert_eq!(found(), 2);
    put(tmp.path(), "www/docusaurus.config.ts", "export default {};\n");
    assert_eq!(found(), 0);
}

#[test]
fn a_link_to_a_generated_file_is_no_finding_and_links_wait_for_the_end() {
    let tmp = repo(CONFIG);
    let d = tmp.path();
    put(d, ".gitignore", "gen/\n");
    put(d, "a.md", "# a\n\n[b](gen/b.md) [c](c.md)\n");
    let engine = Engine::open(d).unwrap();
    assert!(engine.check_edit("d.md", "# d\n\n[e](e.md)\n").unwrap().is_empty());
    let report = engine.check(&Spec::Base, &Spec::Worktree, &[]).unwrap();
    let links: Vec<_> = report.compared.iter().filter(|c| c.finding.module == "markdown:links").collect();
    assert_eq!(links.iter().map(|c| c.finding.key.as_str()).collect::<Vec<_>>(), ["markdown:links:a.md:c.md"]);
}

#[test]
fn a_break_already_in_the_worktree_does_not_count_again() {
    let tmp = repo(CONFIG);
    let d = tmp.path();
    put(d, "src/infra/cache.ts", "export const cache = 1;\n");
    put(d, "src/domain/order.ts", ORDER);
    let engine = Engine::open(d).unwrap();
    let more = format!("{ORDER}export const more = 2;\n");
    assert!(engine.check_edit("src/domain/order.ts", &more).unwrap().is_empty(), "fixed in steps");
    let second = format!("{ORDER}import {{ cache }} from '../infra/cache';\n");
    assert_eq!(
        keys(&engine.check_edit("src/domain/order.ts", &second).unwrap()),
        ["layers:src/domain/order.ts:src/infra/cache.ts"]
    );
}

#[test]
fn a_new_file_that_git_ignores_is_not_judged() {
    let tmp = repo(CONFIG);
    let d = tmp.path();
    put(d, ".gitignore", "src/domain/gen/\n");
    let engine = Engine::open(d).unwrap();
    assert!(engine.check_edit("src/domain/gen/order.ts", ORDER).unwrap().is_empty());
}

const TARGETS: [&str; 4] = ["../domain/file1", "../infra/db", "../infra/cache", "../domain/gone"];

fn edit() -> impl Strategy<Value = (String, String)> {
    let path =
        prop::sample::select(vec!["src/domain/n.ts", "src/infra/n.ts", "src/domain/file1.ts", "src/infra/db.ts"]);
    let imports = proptest::sample::subsequence(TARGETS.to_vec(), 0..=TARGETS.len());
    let text =
        imports.prop_map(|t| t.iter().enumerate().map(|(i, t)| format!("import {{ x{i} }} from '{t}';\n")).collect());
    (path.prop_map(String::from), text)
}

#[test]
fn check_edit_agrees_with_a_check_after_writing() {
    let tmp = repo(CONFIG);
    let d = tmp.path();
    put(d, "src/infra/cache.ts", "export const cache = 1;\n");
    git(d, &["add", "."]);
    git(d, &["commit", "-q", "-m", "cache"]);
    let engine = Engine::open(d).unwrap();
    proptest!(ProptestConfig::with_cases(16), |((path, text) in edit())| {
        let file = d.join(&path);
        let old = std::fs::read_to_string(&file).ok();
        let mut judged: Vec<String> =
            engine.check_edit(&path, &text).unwrap().into_iter().map(|c| c.finding.key).collect();
        prop_assert_eq!(std::fs::read_to_string(&file).ok(), old.clone(), "check_edit wrote {}", path);
        std::fs::write(&file, &text).unwrap();
        let report = engine.check(&Spec::Head, &Spec::Worktree, &[]).unwrap();
        match &old {
            Some(o) => std::fs::write(&file, o).unwrap(),
            None => std::fs::remove_file(&file).unwrap(),
        }
        let gated = |c: &&Compared| GATED.contains(&c.finding.module.as_str()) && c.fails();
        let mut found: Vec<String> = report.compared.iter().filter(gated).map(|c| c.finding.key.clone()).collect();
        judged.sort();
        found.sort();
        prop_assert_eq!(judged, found, "{} = {:?}", path, text);
    });
}
