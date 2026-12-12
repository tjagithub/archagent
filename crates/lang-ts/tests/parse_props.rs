//! Properties of the TypeScript adapter on generated, mutated and arbitrary sources.

mod common;

use archagent_core::facts::FileFacts;
use archagent_lang_ts::analyze;
use common::{BREAKS, SPACES, edits, mutate, program, render};
use proptest::prelude::*;
use proptest::test_runner::TestCaseError;

const PATHS: &[&str] = &["src/a.ts", "src/a.tsx", "src/a.js", "src/a.mjs", "src/a.cts"];

/// Spans are ordered and inside the file, each definition has its symbol, members lie inside their class.
fn spans_hold(src: &str, f: &FileFacts) -> Result<(), TestCaseError> {
    let lines = src.split('\n').count() as u32;
    for s in &f.symbols {
        prop_assert!(1 <= s.line && s.line <= s.end && s.end <= lines, "{s:?} in {lines} lines");
        if let Some((ty, _)) = s.name.split_once('.') {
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
    prop_assert!(f.imports.is_sorted_by_key(|i| i.line), "imports out of line order");
    Ok(())
}

/// Imports and definitions without their lines. Imports sort by line only, so two on one line may swap.
fn shape(f: &FileFacts) -> (Vec<String>, Vec<String>) {
    let mut imports: Vec<String> = f.imports.iter().map(|i| format!("{} {:?}", i.specifier, i.names)).collect();
    imports.sort();
    let defs = f
        .defs
        .iter()
        .map(|d| format!("{} {:?} {} {:?} {} {:?}", d.name, d.kind, d.exported, d.value, d.fixed, d.members));
    (imports, defs.collect())
}

fn lines(f: &FileFacts) -> Vec<u32> {
    f.imports.iter().map(|i| i.line).chain(f.defs.iter().map(|d| d.line)).collect()
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(64))]

    #[test]
    fn generated_sources_parse_cleanly_with_spans_in_bounds(stmts in program(), pick in prop::collection::vec(0usize..8, 1..64)) {
        let src = render(&stmts, &[SPACES, BREAKS].concat(), &pick);
        let f = analyze("src/a.ts", &src);
        prop_assert!(f.parse_errors.is_empty(), "{:?}\n{src}", f.parse_errors);
        let quoting = stmts.iter().filter(|s| s.iter().any(|t| t.starts_with('"'))).count();
        prop_assert_eq!(f.imports.len(), quoting, "one import per statement that names a module");
        spans_hold(&src, &f)?;
    }

    #[test]
    fn imports_and_defs_are_stable_under_whitespace_changes(
        stmts in program(),
        a in prop::collection::vec(0usize..8, 1..64),
        b in prop::collection::vec(0usize..8, 1..64),
    ) {
        let ws = [SPACES, BREAKS].concat();
        let (one, two) = (analyze("src/a.ts", &render(&stmts, &ws, &a)), analyze("src/a.ts", &render(&stmts, &ws, &b)));
        prop_assert_eq!(shape(&one), shape(&two));
        let flat = (analyze("src/a.ts", &render(&stmts, SPACES, &a)), analyze("src/a.ts", &render(&stmts, SPACES, &b)));
        prop_assert_eq!(lines(&flat.0), lines(&flat.1), "spaces alone keep every line");
    }

    #[test]
    fn mutated_sources_never_panic_and_keep_spans_in_bounds(
        stmts in program(),
        e in edits(),
        path in prop::sample::select(PATHS),
    ) {
        let src = mutate(&render(&stmts, &[" ", "\n"], &[0, 1, 0]), &e);
        spans_hold(&src, &analyze(path, &src))?;
    }

    #[test]
    fn arbitrary_text_never_panics(src in "\\PC{0,300}", path in prop::sample::select(PATHS)) {
        spans_hold(&src, &analyze(path, &src))?;
    }

    #[test]
    fn arbitrary_configs_never_panic(src in r#"[{}\[\]":,/*\\ a-z0-9\n]{0,200}"#) {
        for path in ["package.json", "tsconfig.json", "a/jsconfig.json"] {
            let f = analyze(path, &src);
            prop_assert!(f.imports.is_empty() && f.defs.is_empty());
        }
    }
}
