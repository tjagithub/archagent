use std::collections::BTreeSet;

use proptest::prelude::*;

use super::Contexts;
use crate::config::ContextConfig;

fn paths() -> impl Strategy<Value = BTreeSet<String>> {
    let dir = prop::collection::vec(prop::sample::select(vec!["a", "b", "c"]), 0..3);
    let file = prop::sample::select(vec!["x.ts", "Cargo.toml", "package.json"]);
    let path = (dir, file).prop_map(|(d, f)| d.into_iter().chain([f]).collect::<Vec<_>>().join("/"));
    prop::collection::btree_set(path, 0..12)
}

fn context(name: &str, globs: &[&str]) -> ContextConfig {
    ContextConfig { name: name.into(), paths: globs.iter().map(|g| g.to_string()).collect(), scope: String::new() }
}

/// The deepest directory with a manifest that holds `path`, as `dir/`; `/` for the root.
fn nearest_package(paths: &BTreeSet<String>, path: &str) -> String {
    let manifests = paths.iter().filter(|p| p.ends_with("Cargo.toml") || p.ends_with("package.json"));
    let dirs = manifests.filter_map(|p| p.rsplit_once('/').map(|(d, _)| d));
    format!("{}/", dirs.filter(|d| path.starts_with(&format!("{d}/"))).max_by_key(|d| d.len()).unwrap_or(""))
}

#[test]
fn an_unknown_path_has_no_context_and_a_bad_glob_fails() {
    let contexts = Contexts::new(["a/x.ts"], &[], &[]).unwrap();
    assert_eq!((contexts.of("a/x.ts"), contexts.of("b/x.ts")), (Some("/"), None));
    assert!(Contexts::new(["a/x.ts"], &[context("c", &["a/[x"])], &[]).is_err());
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(128))]

    #[test]
    fn every_path_is_in_exactly_one_context(paths in paths()) {
        let contexts = Contexts::new(paths.iter().map(String::as_str), &[], &[]).unwrap();
        prop_assert!(paths.iter().all(|p| contexts.of(p).is_some()));
        let names: BTreeSet<&str> = paths.iter().filter_map(|p| contexts.of(p)).collect();
        let mut seen: Vec<&str> = names.iter().flat_map(|n| contexts.files(n)).collect();
        seen.sort();
        prop_assert_eq!(seen, paths.iter().map(String::as_str).collect::<Vec<_>>());
    }

    #[test]
    fn an_unconfigured_path_is_in_its_nearest_package(paths in paths()) {
        let contexts = Contexts::new(paths.iter().map(String::as_str), &[], &[]).unwrap();
        for p in &paths {
            let want = nearest_package(&paths, p);
            prop_assert_eq!(contexts.of(p), Some(want.as_str()), "{}", p);
        }
    }

    #[test]
    fn the_most_specific_configured_glob_wins(paths in paths()) {
        let config = [context("inner", &["a/b/**"]), context("all", &["**"]), context("outer", &["a/**"])];
        let contexts = Contexts::new(paths.iter().map(String::as_str), &config, &[]).unwrap();
        for p in &paths {
            let want = if p.starts_with("a/b/") { "inner" } else if p.starts_with("a/") { "outer" } else { "all" };
            prop_assert_eq!(contexts.of(p), Some(want), "{}", p);
        }
    }
}
