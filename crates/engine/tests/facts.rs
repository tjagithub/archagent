//! `facts`, `is_source` and `policy_sha`: pure functions of their input.

mod support;

use archagent_engine::{facts, is_source, policy_sha};
use archagent_snapshot::blob_id;
use proptest::prelude::*;
use support::git;

fn json<T: serde::Serialize>(v: &T) -> serde_json::Value {
    serde_json::to_value(v).unwrap()
}

fn default() -> serde_json::Value {
    json(&archagent_core::facts::FileFacts::default())
}

const PIECES: [&str; 10] = [
    "import { a } from './a';",
    "import * as b from \"../b\";",
    "export const X = 1;",
    "export function f(n: number) { if (n) { for (;;) {} } return n; }",
    "use crate::x::Y;",
    "pub struct S { a: u8 }",
    "fn g() -> u8 { match 1 { _ => 2 } }",
    "}{)(",
    "",
    "// comment",
];

fn source() -> impl Strategy<Value = String> {
    let line = prop_oneof![prop::sample::select(PIECES.to_vec()).prop_map(String::from), "\\PC{0,30}"];
    proptest::collection::vec(line, 0..12).prop_map(|l| l.join("\n"))
}

fn path() -> impl Strategy<Value = String> {
    let ext = prop::sample::select(vec!["ts", "tsx", "js", "mjs", "rs", "css", "md", "json", "txt"]);
    ("[a-z]{1,5}(/[a-z]{1,5}){0,2}", ext).prop_map(|(p, e)| format!("{p}.{e}"))
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(64))]

    #[test]
    fn facts_never_panic_and_are_deterministic(p in path(), text in source()) {
        prop_assert_eq!(json(&facts(&p, &text)), json(&facts(&p, &text)));
    }

    #[test]
    fn a_path_no_adapter_reads_has_no_facts(p in path(), text in source()) {
        if !is_source(&p) {
            prop_assert_eq!(json(&facts(&p, &text)), default());
        }
    }

    #[test]
    fn fact_lines_lie_inside_the_text(p in path(), text in source()) {
        let lines = text.lines().count().max(1) as u32;
        let f = facts(&p, &text);
        let all = f.imports.iter().map(|i| i.line).chain(f.defs.iter().map(|d| d.line));
        let all: Vec<u32> = all.chain(f.functions.iter().map(|m| m.line)).collect();
        prop_assert!(all.iter().all(|l| (1..=lines).contains(l)), "{all:?} outside 1..={lines} in {text:?}");
    }

    #[test]
    fn policy_sha_is_the_blob_id_prefix(text in "\\PC{0,200}") {
        let sha = policy_sha(&text);
        prop_assert_eq!(sha.len(), 8);
        prop_assert!(blob_id(text.as_bytes()).starts_with(&sha));
    }
}

#[test]
fn sources_are_typescript_javascript_rust_and_cargo_manifests() {
    for p in ["a.ts", "a.tsx", "a.js", "a.mjs", "src/lib.rs", "crates/x/Cargo.toml"] {
        assert!(is_source(p), "{p}");
    }
    for p in ["a.css", "README.md", "a.txt", "Makefile"] {
        assert!(!is_source(p), "{p}");
    }
}

#[test]
fn facts_list_imports_and_exported_definitions() {
    let f = facts("src/a.ts", "import { b } from './b';\nexport const A = 1;\n");
    let imports: Vec<_> = f.imports.iter().map(|i| (i.specifier.as_str(), i.line)).collect();
    assert_eq!(imports, [("./b", 1)]);
    assert!(f.defs.iter().any(|d| d.name == "A" && d.exported && d.line == 2), "{:?}", f.defs);
    let r = facts("src/lib.rs", "use crate::x::Y;\npub fn f() {}\n");
    assert!(r.defs.iter().any(|d| d.name == "f"), "{:?}", r.defs);
}

#[test]
fn policy_sha_matches_git_hash_object() {
    let tmp = tempfile::tempdir().unwrap();
    let text = "[modules]\nlayers = \"enforce\"\n";
    std::fs::write(tmp.path().join("archagent.toml"), text).unwrap();
    let full = git(tmp.path(), &["hash-object", "archagent.toml"]);
    assert_eq!(policy_sha(text), full[..8]);
}
