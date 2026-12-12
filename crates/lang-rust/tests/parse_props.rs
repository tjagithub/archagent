//! Properties of the Rust adapter on generated, mutated and arbitrary sources.

mod common;

use std::collections::BTreeSet;

use archagent_core::facts::{DefKind, FileFacts};
use archagent_lang_rust::analyze;
use common::{BREAKS, SPACES, edits, mutate, program, render};
use proptest::prelude::*;
use proptest::test_runner::TestCaseError;

/// Spans are ordered and inside the file, each definition has its symbol, trait methods lie inside their trait.
fn spans_hold(src: &str, f: &FileFacts) -> Result<(), TestCaseError> {
    let lines = src.split('\n').count() as u32;
    let traits: BTreeSet<&str> = f.defs.iter().filter(|d| d.kind == DefKind::Trait).map(|d| d.name.as_str()).collect();
    for s in &f.symbols {
        prop_assert!(1 <= s.line && s.line <= s.end && s.end <= lines, "{s:?} in {lines} lines");
        if let Some((ty, _)) = s.name.split_once('.')
            && traits.contains(ty)
        {
            let inside = f.symbols.iter().any(|t| t.name == ty && t.line <= s.line && s.end <= t.end);
            prop_assert!(inside, "{s:?} outside {ty}: {:?}", f.symbols);
        }
    }
    for line in f.imports.iter().map(|i| i.line).chain(f.defs.iter().map(|d| d.line)) {
        prop_assert!((1..=lines).contains(&line), "line {line} of {lines}");
    }
    for d in &f.defs {
        prop_assert!(f.symbols.iter().any(|s| s.name == d.name && s.line == d.line), "{} has no symbol", d.name);
    }
    let unique: BTreeSet<&str> = f.imports.iter().map(|i| i.specifier.as_str()).collect();
    prop_assert_eq!(unique.len(), f.imports.len(), "each specifier once");
    Ok(())
}

/// Imports and definitions without their lines.
fn shape(f: &FileFacts) -> (Vec<String>, Vec<String>) {
    let imports = f.imports.iter().map(|i| i.specifier.clone()).collect();
    let defs = f
        .defs
        .iter()
        .map(|d| format!("{} {:?} {} {:?} {} {:?}", d.name, d.kind, d.exported, d.value, d.fixed, d.members));
    (imports, defs.collect())
}

fn lines(f: &FileFacts) -> Vec<u32> {
    let symbols = f.symbols.iter().flat_map(|s| [s.line, s.end]);
    f.imports.iter().map(|i| i.line).chain(f.defs.iter().map(|d| d.line)).chain(symbols).collect()
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(64))]

    #[test]
    fn generated_sources_parse_cleanly_with_spans_in_bounds(items in program(), pick in prop::collection::vec(0usize..8, 1..64)) {
        let src = render(&items, &[SPACES, BREAKS].concat(), &pick);
        let f = analyze("src/lib.rs", &src);
        prop_assert!(f.parse_errors.is_empty(), "{:?}\n{src}", f.parse_errors);
        let uses = items.iter().filter(|i| i[0] == "use").count();
        prop_assert!(f.imports.len() >= uses.min(1), "a use item gives an import");
        spans_hold(&src, &f)?;
    }

    #[test]
    fn imports_and_defs_are_stable_under_whitespace_changes(
        items in program(),
        a in prop::collection::vec(0usize..8, 1..64),
        b in prop::collection::vec(0usize..8, 1..64),
    ) {
        let ws = [SPACES, BREAKS].concat();
        let (one, two) = (analyze("src/a.rs", &render(&items, &ws, &a)), analyze("src/a.rs", &render(&items, &ws, &b)));
        prop_assert_eq!(shape(&one), shape(&two));
        let flat = (analyze("src/a.rs", &render(&items, SPACES, &a)), analyze("src/a.rs", &render(&items, SPACES, &b)));
        prop_assert_eq!(lines(&flat.0), lines(&flat.1), "spaces alone keep every line");
    }

    #[test]
    fn mutated_sources_never_panic_and_keep_spans_in_bounds(items in program(), e in edits()) {
        let src = mutate(&render(&items, &[" ", "\n"], &[0, 1, 0]), &e);
        spans_hold(&src, &analyze("src/m.rs", &src))?;
    }

    #[test]
    fn arbitrary_text_never_panics(src in "\\PC{0,300}") {
        spans_hold(&src, &analyze("src/m.rs", &src))?;
    }

    #[test]
    fn manifests_name_the_library_crate_with_underscores(
        package in "[a-z][a-z0-9_-]{0,10}",
        lib in prop::option::of("[a-z][a-z0-9_]{0,10}"),
    ) {
        let mut src = format!("[package]\nname = \"{package}\"\n");
        if let Some(lib) = &lib {
            src.push_str(&format!("[lib]\nname = \"{lib}\"\n"));
        }
        let want = lib.unwrap_or_else(|| package.replace('-', "_"));
        prop_assert_eq!(analyze("crates/x/Cargo.toml", &src).package, Some(want));
    }

    #[test]
    fn arbitrary_manifests_never_panic(src in r#"[\[\]a-z="\n .-]{0,120}"#) {
        let f = analyze("Cargo.toml", &src);
        prop_assert!(f.imports.is_empty() && f.defs.is_empty());
    }
}
