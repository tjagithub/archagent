//! Signature settings and their edge cases: replaced defaults, value keys, a missing blocking key, orientation.

mod common;

use archagent_core::facts::{Def, DefKind, FileFacts, Import};
use archagent_rules::{Analysis, evaluate, modules};
use common::{analysis, def, policy};

fn file(imports: &[&str], defs: Vec<Def>) -> FileFacts {
    let imports = imports
        .iter()
        .map(|s| Import { specifier: s.to_string(), line: 1, names: None, reexport: false, type_only: false })
        .collect();
    FileFacts { imports, defs, ..FileFacts::default() }
}

fn konst(name: &str, line: u32, value: Option<&str>) -> Def {
    def(name, DefKind::Const, line, true, value)
}

/// (module, path, line) of each signature finding.
fn found(a: &Analysis, toml: &str) -> Vec<(String, String, u32)> {
    let eval = evaluate(a, &policy(toml)).unwrap();
    let sigs = eval.findings.into_iter().filter(|f| f.module.starts_with("signature:"));
    sigs.map(|f| (f.module, f.path, f.line)).collect()
}

#[test]
fn a_signature_named_like_a_default_replaces_it() {
    let toml = "[[signature]]\nname = \"shadowing\"\nsame = [\"name\", \"kind\"]\n";
    let p = policy(toml);
    let shadowing: Vec<_> = modules(&p).into_iter().filter(|m| m.name == "signature:shadowing").collect();
    assert_eq!(shadowing.len(), 1);
    assert_eq!(shadowing[0].requires, ["axis:name", "axis:kind"]);
    let a = analysis([
        ("src/a.ts".to_string(), file(&[], vec![konst("X", 1, Some("1"))])),
        ("src/b.ts".to_string(), file(&[], vec![konst("X", 2, Some("2"))])),
    ]);
    let want = [("signature:shadowing".to_string(), "src/b.ts".to_string(), 2)];
    assert_eq!(found(&a, toml), want);
}

#[test]
fn a_signature_keyed_by_value_compares_only_definitions_with_one() {
    let toml = "[[signature]]\nname = \"same-value\"\nsame = [\"value\", \"kind\"]\n";
    let p = policy(toml);
    let info = modules(&p).into_iter().find(|m| m.name == "signature:same-value").unwrap();
    assert_eq!(info.about, "definitions with the same value, kind");
    let a = analysis([
        ("src/a.ts".to_string(), file(&[], vec![konst("A", 1, Some("7")), konst("N", 2, None)])),
        ("src/b.ts".to_string(), file(&[], vec![konst("B", 1, Some("7")), konst("M", 2, None)])),
    ]);
    let got: Vec<_> = found(&a, toml).into_iter().filter(|f| f.0 == "signature:same-value").collect();
    assert_eq!(got, [("signature:same-value".to_string(), "src/b.ts".to_string(), 1)]);
}

#[test]
fn a_signature_without_name_or_value_is_disabled_with_a_notice() {
    let toml = "[[signature]]\nname = \"kinds\"\nsame = [\"kind\"]\n";
    let eval = evaluate(&analysis([]), &policy(toml)).unwrap();
    assert_eq!(eval.notices.len(), 1, "{:?}", eval.notices);
    assert_eq!(eval.notices[0].module, "signature:kinds");
    assert_eq!(eval.notices[0].message, "disabled: `same` must include name or value");
}

/// The finding goes to the definition that can see the other: the importer, else the later line or path.
#[test]
fn an_overlap_is_reported_at_the_side_that_sees_the_other() {
    let dup = |line| konst("X", line, Some("1"));
    let toml = "[[signature]]\nname = \"twin\"\nsame = [\"name\", \"kind\", \"value\"]\n";
    type Row = (&'static [(&'static str, &'static [&'static str], &'static [u32])], (&'static str, u32));
    let cases: [Row; 5] = [
        (&[("src/a.ts", &["./b"], &[1]), ("src/b.ts", &[], &[2])], ("src/a.ts", 1)),
        (&[("src/a.ts", &[], &[1]), ("src/b.ts", &["./a"], &[2])], ("src/b.ts", 2)),
        (&[("src/a.ts", &[], &[1, 3])], ("src/a.ts", 3)),
        (&[("src/a.ts", &[], &[3, 1])], ("src/a.ts", 3)),
        (&[("src/a.ts", &[], &[2]), ("src/b.ts", &[], &[1])], ("src/b.ts", 1)),
    ];
    for (i, (files, (path, line))) in cases.into_iter().enumerate() {
        let a = analysis(
            files.iter().map(|(p, i, lines)| (p.to_string(), file(i, lines.iter().map(|l| dup(*l)).collect()))),
        );
        let twin: Vec<_> = found(&a, toml).into_iter().filter(|f| f.0 == "signature:twin").collect();
        assert_eq!(twin, [("signature:twin".to_string(), path.to_string(), line)], "case {i}");
    }
}
