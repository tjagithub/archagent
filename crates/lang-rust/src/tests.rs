use archagent_core::facts::DefKind;

use crate::{analyze, is_source};

const SRC: &str = r#"
//! A module.
use std::collections::BTreeMap;
use crate::store::{Store, sessions::{self, Session as S}};
use super::*;
pub use other_crate::Thing;

mod helpers;

pub const LIMIT: usize = 3 * 100;
pub(crate) struct Widget;
enum Mode { A }
pub trait Shape {}
type Map = BTreeMap<String, u32>;
static COUNT: u32 = 0;

pub fn run(x: u32) -> u32 {
    let s = S::default();
    let _ = helpers::assist(sessions::open());
    let _ = std::env::var("X");
    if x > 1 { crate::lock(x) } else { Self::other() }
}

#[cfg(test)]
mod tests {
    use crate::testing::only;
}
"#;

#[test]
fn reads_items_uses_and_qualified_paths() {
    let f = analyze("crates/a/src/lib.rs", SRC);
    assert!(f.parse_errors.is_empty(), "{:?}", f.parse_errors);
    let defs: Vec<_> = f.defs.iter().map(|d| (d.name.as_str(), d.kind, d.exported)).collect();
    assert_eq!(
        defs,
        [
            ("LIMIT", DefKind::Const, true),
            ("Widget", DefKind::Struct, true),
            ("Mode", DefKind::Enum, false),
            ("Shape", DefKind::Trait, true),
            ("Map", DefKind::Type, false),
            ("COUNT", DefKind::Variable, false),
            ("run", DefKind::Function, true),
        ]
    );
    assert_eq!(f.defs[0].value.as_deref(), Some("3 * 100"));
    let specs: Vec<_> = f.imports.iter().map(|i| i.specifier.as_str()).collect();
    assert_eq!(
        specs,
        [
            "std::collections::BTreeMap",
            "crate::store::Store",
            "crate::store::sessions",
            "crate::store::sessions::Session",
            "super",
            "other_crate::Thing",
            "self::helpers::assist",
            "crate::store::sessions::open",
            "std::env::var",
            "crate::lock",
        ]
    );
    assert_eq!(f.imports[1].line, 4);
    assert!(f.functions.iter().any(|m| m.name == "run" && m.cyclomatic >= 2));
}

#[test]
fn a_syntax_error_is_reported_not_fatal() {
    let f = analyze("src/lib.rs", "fn broken( {");
    assert_eq!(f.parse_errors.len(), 1);
    assert!(f.imports.is_empty());
}

#[test]
fn manifests_name_the_library_crate() {
    assert_eq!(
        analyze("crates/x/Cargo.toml", "[package]\nname = \"archagent-x\"\n").package.as_deref(),
        Some("archagent_x")
    );
    let lib = "[package]\nname = \"a-b\"\n[lib]\nname = \"ab\"\n";
    assert_eq!(analyze("Cargo.toml", lib).package.as_deref(), Some("ab"));
    assert_eq!(analyze("Cargo.toml", "[workspace]\nmembers = []\n").package, None);
    assert!(is_source("Cargo.toml") && is_source("crates/a/src/x.rs") && !is_source("README.md"));
}

#[test]
fn lists_fields_variants_and_trait_items() {
    let src = "pub struct A { pub y: u8, x: u8 }\npub struct T(u8);\npub enum E { Two, One(u8) }\n\
               pub trait P { type Out; fn go(&self); }\npub trait Q: P { fn more(&self); }\n";
    let f = analyze("src/lib.rs", src);
    let members: Vec<_> = f.defs.iter().map(|d| (d.name.as_str(), d.members.join(","))).collect();
    let expected = [("A", "x,y"), ("T", ""), ("E", "One,Two"), ("P", "Out,go"), ("Q", "")];
    assert_eq!(members, expected.map(|(name, list)| (name, list.to_string())));
}

#[test]
fn symbols_span_items_and_impl_members() {
    let src = "pub struct Plan;\n\nimpl Plan {\n    pub fn start(&self) {\n        let _ = 1;\n    }\n    const N: u8 = 1;\n}\n\ntrait T {\n    fn d(&self) {}\n    fn r(&self);\n}\n";
    let f = analyze("src/p.rs", src);
    let spans: Vec<(&str, u32, u32)> = f.symbols.iter().map(|s| (s.name.as_str(), s.line, s.end)).collect();
    assert_eq!(spans, [("Plan", 1, 1), ("Plan.start", 4, 6), ("Plan.N", 7, 7), ("T.d", 11, 11), ("T", 10, 13)]);
}

#[test]
fn a_raw_identifier_names_its_symbol_without_r_hash() {
    let f = analyze("src/k.rs", "pub fn r#type() {}\nstruct S;\nimpl S {\n    fn r#match(&self) {}\n}\n");
    let names: Vec<&str> = f.symbols.iter().map(|s| s.name.as_str()).collect();
    assert_eq!(names, ["type", "S", "S.match"]);
}

#[test]
fn only_a_visible_use_is_a_reexport() {
    let src = "use crate::a::A;\npub use crate::b::{B, C};\npub(crate) use crate::d::D;\nfn f() { crate::e::run() }\n";
    let f = analyze("crates/a/src/lib.rs", src);
    let passed: Vec<_> = f.imports.iter().filter(|i| i.reexport).map(|i| i.specifier.as_str()).collect();
    assert_eq!(passed, ["crate::b::B", "crate::b::C", "crate::d::D"]);
}
