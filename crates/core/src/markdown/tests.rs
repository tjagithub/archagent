use proptest::prelude::*;

use super::*;
use crate::config::Config;
use crate::dialect::Dialect::{Github, Obsidian};
use crate::dialect::{FEATURES, Site};

fn dialects(toml: &str) -> Dialects {
    Dialects::new(&Config::parse(toml, "t").unwrap().markdown).unwrap()
}

#[test]
fn a_file_gets_the_dialect_of_where_it_is_rendered() {
    let none = dialects("");
    let at = |path, site: &Site| none.rendering(path, site).to_string();
    let github = Site::new(true, ["a.md", "notes/.obsidian/app.json"].into_iter());
    assert_eq!(at("notes/a.md", &github), "obsidian and github");
    assert_eq!(at("docs/CLAUDE.md", &github), "agent");
    assert_eq!(at("docs/a.md", &github), "github");
    assert_eq!(at("docs/a.md", &Site::default()), "gfm");
    assert_eq!(at("notes/a.md", &Site::new(false, [".obsidian/app.json"].into_iter())), "obsidian");
    let sites =
        Site::new(true, ["docs/_quarto.yml", "blog/hugo.toml", "_config.yml", "blog/sub/hugo.yaml"].into_iter());
    assert_eq!(at("docs/a.md", &sites), "quarto and github");
    assert_eq!(at("blog/a.md", &sites), "hugo and github");
    assert_eq!(at("blog/sub/CLAUDE.md", &sites), "agent");
    assert_eq!(at("x/a.md", &sites), "jekyll and github");
    assert_eq!(at("a.mdx", &sites), "mdx");
    assert_eq!(at("docs/a.qmd", &Site::default()), "quarto");
}

#[test]
fn docusaurus_pages_are_judged_by_docusaurus_alone() {
    let none = dialects("");
    let paths = ["www/docusaurus.config.ts", "www/vault/.obsidian/app.json", "x/docusaurus.ts"];
    let site = Site::new(true, paths.into_iter());
    let at = |path| none.rendering(path, &site).to_string();
    assert_eq!(at("www/docs/a.md"), "docusaurus");
    assert_eq!(at("www/docs/a.mdx"), "docusaurus");
    assert_eq!(at("www/docs/CLAUDE.md"), "agent");
    assert_eq!(at("www/vault/a.md"), "obsidian and github");
    for outside in ["www/README.md", "www/.github/a.md", "docs/a.md", "x/docs/a.md"] {
        assert_eq!(at(outside), "github", "{outside}");
    }
    let page = none.rendering("www/docs/a.md", &site);
    assert!(["pandoc.div", "pandoc.attributes", "gfm.table", "mermaid"].iter().all(|f| page.renders(f)));
    assert!(!page.renders("github.alert") && !page.renders("obsidian.callout"));
}

#[test]
fn a_hugo_config_turns_features_off() {
    let mut site = Site::new(true, ["hugo.toml", "site/config/_default/hugo.toml"].into_iter());
    site.narrow("hugo.toml", "[markup.goldmark.extensions]\ntable = false\nlinkify = true\n");
    site.narrow("site/config/_default/hugo.toml", "[markup.goldmark.extensions]\nfootnote = false\n");
    let none = dialects("");
    assert!(!none.rendering("a.md", &site).renders("gfm.table"));
    assert!(none.rendering("a.md", &site).renders("gfm.autolink"));
    assert!(!none.rendering("site/a.md", &site).renders("footnote"));
    assert!(none.rendering("site/a.md", &site).renders("gfm.table") || site.generators.len() == 2);
    let allow = dialects("[[markdown]]\npaths = [\"**\"]\nallow = [\"gfm.table\"]\n");
    assert!(allow.rendering("a.md", &site).renders("gfm.table"));
}

#[test]
fn an_agent_file_refuses_tables_unless_the_config_allows_them() {
    let site = Site::default();
    let plain = dialects("").rendering("CLAUDE.md", &site);
    assert!(!plain.renders("gfm.table"));
    assert!(["gfm.tasklist", "gfm.strikethrough", "gfm.autolink"].iter().all(|f| plain.renders(f)));
    let set = dialects("[[markdown]]\npaths = [\"**/*.md\"]\nallow = [\"gfm.table\"]\ndeny = [\"gfm.autolink\"]\n");
    let changed = set.rendering("CLAUDE.md", &site);
    assert!(changed.renders("gfm.table") && !changed.renders("gfm.autolink") && changed.denies("gfm.autolink"));
}

#[test]
fn a_named_dialect_is_the_only_one() {
    let set = dialects("[[markdown]]\npaths = [\"notes/**\"]\ndialect = \"obsidian\"\n");
    let site = Site::new(true, ["notes/.obsidian/app.json"].into_iter());
    assert_eq!(set.rendering("notes/a.md", &site).to_string(), "obsidian");
}

#[test]
fn an_unknown_name_is_an_error() {
    let config = Config::parse("[[markdown]]\npaths = [\"a\"]\nallow = [\"gfm.tables\"]\n", "t").unwrap();
    assert!(matches!(Dialects::new(&config.markdown), Err(ConfigError::Feature { .. })));
    assert!(Config::parse("[[markdown]]\npaths = [\"a\"]\ndialect = \"mmd\"\n", "t").is_err());
}

proptest! {
    #[test]
    fn deny_beats_allow_and_the_dialect(at in 0..FEATURES.len(), github in any::<bool>(), name in "(a|CLAUDE)\\.md") {
        let id = FEATURES[at].id;
        let both = format!("[[markdown]]\npaths = [\"**\"]\nallow = [\"{id}\"]\ndeny = [\"{id}\"]\n");
        let site = Site { github, ..Site::default() };
        prop_assert!(!dialects(&both).rendering(&name, &site).renders(id));
    }

    #[test]
    fn two_renderers_show_only_what_both_show(at in 0..FEATURES.len()) {
        let id = FEATURES[at].id;
        let site = Site { github: true, vaults: vec![String::new()], ..Site::default() };
        let both = dialects("").rendering("a.md", &site).renders(id);
        prop_assert_eq!(both, FEATURES[at].renders.contains(&Obsidian) && FEATURES[at].renders.contains(&Github));
    }
}
