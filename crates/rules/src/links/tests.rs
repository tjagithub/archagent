use std::sync::Arc;

use archagent_core::dialect::Site;
use archagent_core::facts::FileFacts;
use archagent_core::{Config, Policy};

use super::*;

/// Findings as `(path, key part, line)`; `others` are files that hold no facts.
fn found(docs: &[(&str, &str)], others: &[&str], vault: bool) -> Vec<(String, String, u32)> {
    let docs = docs.iter().map(|(path, text)| {
        let doc = Some(Box::new(archagent_lang_md::analyze(text)));
        (path.to_string(), Arc::new(FileFacts { doc, ..FileFacts::default() }))
    });
    let others = Arc::new(others.iter().map(ToString::to_string).collect());
    let site = Site { github: !vault, vaults: if vault { vec![String::new()] } else { vec![] }, ..Site::default() };
    let analysis = Analysis { docs: docs.collect(), others, site, ..Analysis::default() };
    let policy = Policy::new(Config::default()).unwrap();
    let key = |f: &Finding| f.key.replacen(&format!("{MODULE}:{}", f.path), "", 1);
    check(&analysis, &policy).iter().map(|f| (f.path.clone(), key(f), f.line)).collect()
}

fn keys(from: &str, text: &str, others: &[&str]) -> Vec<String> {
    let docs = [(from, text), ("docs/b.md", "# A `b`\n## Über uns\n<a name=\"x\"></a>\n")];
    found(&docs, others, false).into_iter().map(|(_, k, _)| k).collect()
}

#[test]
fn links_that_lead_somewhere_are_no_finding() {
    let text = "# T\n## S\n[a](b.md) [b](/docs/b.md#a-b) [c](#s) [d](b.md#%C3%BCber-uns) [e](b.md#x) [f](../src)\n\
        [g](../img.png?raw=true) [h](<my file.txt>) [i](my%20file.txt) [j](https://a.b/c) [k](../../issues) [l]({{url}})\n\
        [m](../src/main.rs#L10) [n](../vendor/lib/x.md) [o](#top) [[nowhere]] @nowhere.md\n";
    let others = ["img.png", "src/main.rs", "docs/my file.txt", "vendor/lib"];
    assert_eq!(keys("docs/a.md", text, &others), Vec::<String>::new());
}

#[test]
fn a_site_may_serve_rooted_paths_from_a_folder_above() {
    let docs = [
        ("site/docs/a/b.md", "[r](/faq/) [s](/c.md) [t](/api/d.md#none) [u](/gone.md)\n"),
        ("site/docs/c.md", "# C\n"),
        ("site/docs/api/d.md", "# D\n"),
    ];
    let found: Vec<_> = found(&docs, &[], false).into_iter().map(|f| f.1).collect();
    assert_eq!(found, ["#:site/docs/api/d.md#none", ":gone.md"]);
}

#[test]
fn a_docusaurus_page_may_link_to_routes_but_not_to_missing_files() {
    let text = "# T {#t-id}\n[a](./page) [b](../x/page?y#z) [c](#t-id) [d](gone.md) [e](#none)\n";
    let doc = Some(Box::new(archagent_lang_md::analyze(text)));
    let docs = [("www/docs/a.md".to_string(), Arc::new(FileFacts { doc, ..FileFacts::default() }))].into();
    let site = Site::new(true, ["www/docusaurus.config.js"].into_iter());
    let analysis = Analysis { docs, site, ..Analysis::default() };
    let found = check(&analysis, &Policy::new(Config::default()).unwrap());
    let keys: Vec<_> = found.iter().map(|f| f.key.as_str()).collect();
    assert_eq!(
        keys,
        ["markdown:links:www/docs/a.md:www/docs/gone.md", "markdown:links:www/docs/a.md#:www/docs/a.md#none"]
    );
}

#[test]
fn each_broken_link_is_named_once() {
    let text = "[a](gone.md)\n![b](i.png) [a](gone.md)\n[c](b.md#none)\n[d](#none)\n";
    let docs = [("docs/a.md", text), ("docs/b.md", "# B\n")];
    let found: Vec<_> = found(&docs, &[], false).into_iter().map(|(_, k, l)| (k, l)).collect();
    assert_eq!(
        found,
        [
            (":docs/gone.md".into(), 1),
            (":docs/i.png".into(), 2),
            ("#:docs/b.md#none".into(), 3),
            ("#:docs/a.md#none".into(), 4),
        ]
    );
}

#[test]
fn imports_of_a_claude_md_are_followed_outside_code() {
    let text = "See @docs/b.md, @./docs and @my\\ file.md.\n`@a.md` @~/c.md @/etc/d.md a@e.com @types/node @name\n\
        - @gone.md\n";
    assert_eq!(keys("CLAUDE.md", text, &["my file.md"]), [":gone.md"]);
    assert_eq!(keys("README.md", text, &[]), Vec::<String>::new());
}

#[test]
fn a_vault_resolves_notes_by_name_and_headings_by_text() {
    let a = "[[b]] [[dir/B#über UNS]] ![[pic.png]] [[#T]] [[b#^k]] [x](dir/b.md#%C3%9Cber%20uns)\n# T\n\
        [[c]] [[b#none]]\n";
    let docs = [("a.md", a), ("dir/b.md", "# Über uns\n\ntext ^k\n")];
    let found: Vec<_> = found(&docs, &["att/pic.png", ".obsidian/app.json"], true).into_iter().map(|f| f.1).collect();
    assert_eq!(found, [":c", "#:dir/b.md#none"]);
}

proptest::proptest! {
    /// Any text is judged without a panic, and no key repeats.
    #[test]
    fn keys_are_unique(text in "[\\[\\]()!#@%. /a-z0-9é\n-]{0,80}", vault: bool) {
        let found = found(&[("CLAUDE.md", &text)], &[], vault);
        let unique: BTreeSet<_> = found.iter().map(|f| &f.1).collect();
        proptest::prop_assert_eq!(unique.len(), found.len());
    }
}
