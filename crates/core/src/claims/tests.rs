use std::collections::BTreeSet;

use proptest::prelude::*;

use super::{file, files};
use crate::config::Config;

const PATHS: [&str; 9] = [
    "Cargo.toml",
    "src/a.rs",
    "src/b/c.rs",
    "crates/x/Cargo.toml",
    "crates/x/src/lib.rs",
    "pkg/package.json",
    "pkg/i.ts",
    "docs/r.md",
    "docs/sub/s.md",
];
const GLOBS: [&str; 7] = ["**", "src/**", "*.toml", "**/*.rs", "crates/*/src/**", "{src,pkg}/**", "docs/*"];

fn config(text: &str) -> Config {
    Config::parse(text, "t").unwrap()
}

fn set(items: &[&str]) -> BTreeSet<String> {
    items.iter().map(|s| s.to_string()).collect()
}

/// A TOML array of the globs.
fn array(globs: &[&str]) -> String {
    format!("[{}]", globs.iter().map(|g| format!("{g:?}")).collect::<Vec<_>>().join(", "))
}

#[test]
fn a_symbol_scope_covers_its_file_if_the_file_exists() {
    let c = Config::default();
    assert_eq!(files("symbol:src/a.rs#f", &c, PATHS), Ok(set(&["src/a.rs"])));
    assert_eq!(files("symbol:gone.rs#f", &c, PATHS), Err("no file gone.rs for symbol:gone.rs#f".into()));
}

#[test]
fn a_scope_needs_text_and_valid_globs() {
    for blank in ["", " ", "\t\n"] {
        assert_eq!(files(blank, &Config::default(), PATHS), Err("a claim needs a scope".into()));
    }
    assert!(files("src/[a", &Config::default(), PATHS).unwrap_err().contains("src/[a"));
    let bad = config("[[layer]]\nname = \"l\"\npaths = [\"a/{b\"]\n");
    assert!(files("layer:l", &bad, PATHS).unwrap_err().contains("a/{b"));
}

#[test]
fn a_package_context_is_its_directory_with_or_without_the_slash() {
    let c = Config::default();
    let crate_x = set(&["crates/x/Cargo.toml", "crates/x/src/lib.rs"]);
    assert_eq!(files("context:crates/x", &c, PATHS), Ok(crate_x.clone()));
    assert_eq!(files("context:crates/x/", &c, PATHS), Ok(crate_x));
    let root = set(&["Cargo.toml", "src/a.rs", "src/b/c.rs", "docs/r.md", "docs/sub/s.md"]);
    assert_eq!(files("context:/", &c, PATHS), Ok(root));
}

#[test]
fn a_file_scope_covers_that_file_only() {
    let paths = ["src/[id].ts", "src/i.ts", "src/*.ts", "src/{a,b}.ts", "src/a.ts"];
    for path in paths {
        assert_eq!(files(&file(path), &Config::default(), paths), Ok(set(&[path])), "{path}");
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(64))]

    #[test]
    fn any_scope_covers_only_given_paths(scope in "(layer:|context:|symbol:)?[a-z/*#.{},\\[\\]]{0,10}") {
        let layer = "[[layer]]\nname = \"src\"\npaths = [\"src/**\"]\n";
        let c = config(&format!("{layer}[[context]]\nname = \"docs\"\npaths = [\"docs/**\"]\n"));
        if let Ok(found) = files(&scope, &c, PATHS) {
            prop_assert!(found.iter().all(|f| PATHS.contains(&f.as_str())));
        }
    }

    #[test]
    fn a_layer_covers_the_union_of_its_globs(picked in prop::sample::subsequence(GLOBS.to_vec(), 1..=3)) {
        let c = config(&format!("[[layer]]\nname = \"l\"\npaths = {}\n", array(&picked)));
        let union: BTreeSet<String> = picked.iter().flat_map(|g| files(g, &c, PATHS).unwrap()).collect();
        prop_assert_eq!(files("layer:l", &c, PATHS).unwrap(), union);
    }

    #[test]
    fn a_lone_context_covers_the_union_of_its_globs(picked in prop::sample::subsequence(GLOBS.to_vec(), 1..=3)) {
        let c = config(&format!("[[context]]\nname = \"c\"\npaths = {}\n", array(&picked)));
        let union: BTreeSet<String> = picked.iter().flat_map(|g| files(g, &c, PATHS).unwrap()).collect();
        prop_assert_eq!(files("context:c", &c, PATHS).unwrap(), union);
    }
}
