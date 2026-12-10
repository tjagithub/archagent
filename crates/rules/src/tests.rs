use std::sync::Arc;

use archagent_core::{Config, Level, Policy};

use super::*;

fn analyze(path: &str, src: &str) -> archagent_core::facts::FileFacts {
    if archagent_lang_rust::is_source(path) {
        archagent_lang_rust::analyze(path, src)
    } else {
        archagent_lang_ts::analyze(path, src)
    }
}

fn analysis(files: &[(&str, &str)]) -> Analysis {
    Analysis {
        files: files.iter().map(|(p, s)| (p.to_string(), Arc::new(analyze(p, s)))).collect(),
        ..Analysis::default()
    }
}

fn policy(toml: &str) -> Policy {
    Policy::new(Config::parse(toml, "test").unwrap()).unwrap()
}

#[test]
fn conflicting_truth_across_an_import() {
    let a = analysis(&[
        ("src/file1.ts", "export const FOOBAR = 0;\n"),
        ("src/file2.ts", "import { x } from './file1';\nexport const FOOBAR = 1;\n"),
    ]);
    let eval = evaluate(&a, &policy("")).unwrap();
    let f: Vec<_> = eval.findings.iter().filter(|f| f.module == "signature:conflicting-truth").collect();
    assert_eq!(f.len(), 1, "{:#?}", eval.findings);
    assert_eq!((f[0].path.as_str(), f[0].line), ("src/file2.ts", 2));
    assert!(f[0].message.contains("Differs: value (0 → 1)"), "{}", f[0].message);
    assert_eq!(f[0].related[0].path, "src/file1.ts");
}

#[test]
fn only_fixed_values_under_one_spelling_conflict() {
    let a = analysis(&[
        ("src/a.ts", "export const RATE = 3;\nexport const MODES = ['a'];\nexport const tempo = 5;\n"),
        ("src/b.ts", "import { x } from './a';\nexport const RATE = load();\nexport const MODES = ['b'];\n"),
        ("src/c.ts", "import { x } from './a';\nconst TEMPO = 6;\nconst r = 1;\nconst R = 2;\n"),
    ]);
    let findings = evaluate(&a, &policy("")).unwrap().findings;
    let keys: Vec<&str> = findings.iter().map(|f| f.key.as_str()).collect();
    assert_eq!(keys, ["signature:conflicting-truth:src/b.ts:MODES:src/a.ts:MODES"], "{findings:#?}");
}

#[test]
fn no_overlap_without_visibility() {
    let a = analysis(&[("src/a.ts", "export const LIMIT = 1;\n"), ("src/b.ts", "export const LIMIT = 2;\n")]);
    let eval = evaluate(&a, &policy("")).unwrap();
    assert!(eval.findings.iter().all(|f| !f.module.starts_with("signature:")), "{:#?}", eval.findings);
}

#[test]
fn duplicate_and_shadowing() {
    let a = analysis(&[
        ("src/a.ts", "export const RATE = 3;\nexport class Order {}\nexport type Id = string;\n"),
        (
            "src/b.ts",
            "export * from './a';\nexport const rate = 3;\nexport function Order() {}\nexport const Id = 1;\n",
        ),
        ("src/c.ts", "type ParsedArgs = {};\nconst parsedArgs = 1;\nfunction ApiList() {}\nconst apiList = 2;\n"),
        ("src/re.ts", "export const email = /x/;\nexport const uuid = /y/;\n"),
        ("src/d.ts", "import * as re from './re';\nexport function email() {}\n"),
        ("src/e.ts", "import { uuid as u } from './re';\nexport function uuid() {}\n"),
    ]);
    let findings = evaluate(&a, &policy("")).unwrap().findings;
    let modules: Vec<&str> = findings.iter().map(|f| f.module.as_str()).collect();
    assert!(modules.contains(&"signature:duplicate-definition"), "{modules:?}");
    // A type and a value may share a name, case alone does not make two meanings, and `ns.x` does not hide `x`.
    let shadowing: Vec<_> = findings.iter().filter(|f| f.module == "signature:shadowing").map(|f| &f.key).collect();
    assert_eq!(shadowing, ["signature:shadowing:src/b.ts:Order:src/a.ts:Order"], "{findings:#?}");
}

#[test]
fn layer_violation_and_denied_package() {
    let toml = r#"
[[layer]]
name = "domain"
paths = ["src/domain/**"]
deny_packages = ["express"]

[[layer]]
name = "infra"
paths = ["src/infra/**"]
may_import = ["domain"]
"#;
    let a = analysis(&[
        ("src/domain/order.ts", "import { db } from '../infra/db.js';\nimport e from 'express';\n"),
        ("src/infra/db.ts", "import { Order } from '../domain/order';\nexport const db = 1;\n"),
    ]);
    let eval = evaluate(&a, &policy(toml)).unwrap();
    let layers: Vec<_> = eval.findings.iter().filter(|f| f.module == "layers").collect();
    assert_eq!(layers.len(), 2, "{layers:#?}");
    assert!(layers.iter().any(|f| f.key == "layers:src/domain/order.ts:src/infra/db.ts"));
    assert!(layers.iter().any(|f| f.key == "layers:src/domain/order.ts:package:express"));
}

#[test]
fn complexity_budget_and_views() {
    let src = "export function f(a: number) { if (a) { if (a > 1) { if (a > 2) { return 1; } } } return 0; }\n";
    let toml = r#"
[modules]
complexity = { level = "enforce", max_cognitive = 3 }

[[view]]
name = "legacy"
paths = ["legacy/**"]
complexity = "off"
"#;
    let a = analysis(&[("src/f.ts", src), ("legacy/f.ts", src)]);
    let eval = evaluate(&a, &policy(toml)).unwrap();
    let c: Vec<_> = eval.findings.iter().filter(|f| f.module == "complexity").collect();
    assert_eq!(c.len(), 1, "{c:#?}");
    assert_eq!(c[0].level, Level::Enforce);
    assert_eq!(c[0].metric.as_ref().unwrap().budget, 3.0);
}

#[test]
fn unknown_axis_disables_signature_with_notice() {
    let toml = r#"
[[signature]]
name = "broken-boundary"
same = ["concept"]
differ = ["layer"]
"#;
    let p = policy(toml);
    let eval = evaluate(&analysis(&[]), &p).unwrap();
    assert_eq!(eval.notices.len(), 1);
    assert!(eval.notices[0].message.contains("concept, layer"));
    let info = modules(&p).into_iter().find(|m| m.name == "signature:broken-boundary").unwrap();
    assert!(info.inactive.is_some());
}

#[test]
fn rust_paths_resolve_across_modules_and_crates() {
    let toml = r#"
[[layer]]
name = "core"
paths = ["crates/core/**"]
deny_packages = ["tokio"]

[[layer]]
name = "app"
paths = ["crates/app/**"]
may_import = ["core"]
"#;
    let a = analysis(&[
        ("Cargo.toml", "[workspace]\nmembers = [\"crates/*\"]\n"),
        ("crates/core/Cargo.toml", "[package]\nname = \"my-core\"\n"),
        ("crates/core/src/lib.rs", "pub mod model;\nmod store;\n"),
        ("crates/core/src/model.rs", "use super::store::Db;\npub fn f() { my_app::run(); tokio::spawn(); }\n"),
        ("crates/core/src/store/mod.rs", "pub struct Db;\nuse crate::model::f;\n"),
        ("crates/app/Cargo.toml", "[package]\nname = \"my-app\"\n"),
        ("crates/app/src/lib.rs", "use my_core::model::f;\npub fn run() { f() }\n"),
        ("crates/app/tests/it.rs", "use my_app::run;\nmod common;\nfn t() { common::x(); }\n"),
        ("crates/app/tests/common.rs", "pub fn x() {}\n"),
    ]);
    let g = Graph::build(&a);
    assert!(g.imports_file("crates/core/src/model.rs", "crates/core/src/store/mod.rs"));
    assert!(g.imports_file("crates/core/src/store/mod.rs", "crates/core/src/model.rs"));
    assert!(g.imports_file("crates/app/src/lib.rs", "crates/core/src/model.rs"));
    assert!(g.imports_file("crates/app/tests/it.rs", "crates/app/src/lib.rs"));
    assert!(g.imports_file("crates/app/tests/it.rs", "crates/app/tests/common.rs"));
    let eval = evaluate(&a, &policy(toml)).unwrap();
    let mut keys: Vec<_> = eval.findings.iter().filter(|f| f.module == "layers").map(|f| f.key.as_str()).collect();
    keys.sort_unstable();
    assert_eq!(
        keys,
        ["layers:crates/core/src/model.rs:crates/app/src/lib.rs", "layers:crates/core/src/model.rs:package:tokio"]
    );
}

#[test]
fn rust_names_differ_by_case() {
    let a = analysis(&[
        ("src/lib.rs", "pub mod a;\npub mod b;\n"),
        ("src/a.rs", "pub struct Summary;\n"),
        ("src/b.rs", "use crate::a::Summary;\npub fn summary() -> Summary { Summary }\n"),
    ]);
    let eval = evaluate(&a, &policy("")).unwrap();
    assert!(eval.findings.iter().all(|f| !f.module.starts_with("signature:")), "{:#?}", eval.findings);
}

#[test]
fn import_cycle_reports_its_shortest_loop() {
    let a = analysis(&[
        ("src/a.ts", "import './b';\n"),
        ("src/b.ts", "import './c';\nimport './d';\n"),
        ("src/c.ts", "import './a';\n"),
        ("src/d.ts", "import './b';\n"),
        ("src/e.ts", "import './a';\n"),
    ]);
    let eval = evaluate(&a, &policy("")).unwrap();
    let f: Vec<_> = eval.findings.iter().filter(|f| f.module == "cycles").collect();
    assert_eq!(f.len(), 1, "{f:#?}");
    assert_eq!((f[0].key.as_str(), f[0].line), ("cycles:src", 1));
    assert!(
        f[0].message.starts_with("Import cycle: src/a.ts → src/b.ts → src/c.ts → src/a.ts (4 files"),
        "{}",
        f[0].message
    );
    assert_eq!(f[0].metric.as_ref().unwrap().value, 4.0);
    assert_eq!(f[0].related.len(), 2);
    assert_eq!(f[0].related[1].note.as_deref(), Some("imports src/a.ts"));
}

#[test]
fn rust_modules_may_use_their_parents_and_off_files_break_cycles() {
    let a = analysis(&[
        ("Cargo.toml", "[package]\nname = \"app\"\n"),
        ("src/lib.rs", "pub mod a;\npub mod b;\npub mod m;\npub use a::f;\npub struct T;\n"),
        ("src/a.rs", "pub fn f(_: crate::T) { crate::b::g() }\n"),
        ("src/b.rs", "pub fn g() { crate::a::f(crate::T) }\n"),
        ("src/m/mod.rs", "mod child;\npub use child::Y;\npub struct Z;\n"),
        ("src/m/child.rs", "pub struct Y(super::Z);\n"),
    ]);
    let keys = |toml: &str| -> Vec<String> {
        let eval = evaluate(&a, &policy(toml)).unwrap();
        eval.findings.into_iter().filter(|f| f.module == "cycles").map(|f| f.key).collect()
    };
    let g = Graph::build(&a);
    assert!(g.imports_file("src/a.rs", "src/b.rs") && g.imports_file("src/b.rs", "src/a.rs"), "{:#?}", g.imports);
    assert!(g.imports_file("src/m/mod.rs", "src/m/child.rs"), "{:#?}", g.imports);
    assert_eq!(keys(""), ["cycles:src"]);
    assert!(keys("[[view]]\nname = \"b\"\npaths = [\"src/b.rs\"]\ncycles = \"off\"\n").is_empty());
}

#[test]
fn workspace_packages_resolve_through_their_exports() {
    let a = analysis(&[
        (
            "packages/core/package.json",
            r#"{"name": "@w/core", "exports": {".": {"source": "./src/index.ts", "import": "./dist/index.js"}, "./sub/*": "./src/sub/*.js"}}"#,
        ),
        (
            "packages/core/src/index.ts",
            "import { u } from '@w/util';
",
        ),
        (
            "packages/core/src/sub/x.ts",
            "export const x = 1;
",
        ),
        ("packages/util/package.json", r#"{"name": "@w/util", "main": "./lib.js"}"#),
        (
            "packages/util/lib.ts",
            "import { x } from '@w/core/sub/x';
import '@w/core';
",
        ),
        (
            "packages/util/src/y.ts",
            "import 'left-pad';
import '@w/util/src/missing';
",
        ),
    ]);
    let g = Graph::build(&a);
    assert!(g.imports_file("packages/core/src/index.ts", "packages/util/lib.ts"), "{:#?}", g.imports);
    assert!(g.imports_file("packages/util/lib.ts", "packages/core/src/sub/x.ts"), "{:#?}", g.imports);
    assert!(g.imports_file("packages/util/lib.ts", "packages/core/src/index.ts"), "{:#?}", g.imports);
    let y: Vec<_> = g.imports["packages/util/src/y.ts"].iter().map(|(t, _)| t.clone()).collect();
    assert_eq!(y, [Target::Package("left-pad".into()), Target::Package("@w/util".into())]);
    let eval = evaluate(&a, &policy("")).unwrap();
    assert!(eval.findings.iter().any(|f| f.module == "cycles"), "{:#?}", eval.findings);
}

#[test]
fn a_cycle_keeps_its_key_when_an_earlier_file_joins() {
    let cycles = |files: &[(&str, &str)]| -> Vec<String> {
        let eval = evaluate(&analysis(files), &policy("")).unwrap();
        eval.findings.into_iter().filter(|f| f.module == "cycles").map(|f| f.key).collect()
    };
    let small = [("src/m/b.ts", "import './c';\n"), ("src/m/c.ts", "import './b';\n")];
    let grown =
        [("src/m/a.ts", "import './b';\n"), ("src/m/b.ts", "import './c';\n"), ("src/m/c.ts", "import './a';\n")];
    assert_eq!(cycles(&small), ["cycles:src/m"]);
    assert_eq!(cycles(&grown), ["cycles:src/m"]);
    let two = [
        ("x/a.ts", "import './b';\n"),
        ("x/b.ts", "import './a';\n"),
        ("x/c.ts", "import './d';\n"),
        ("x/d.ts", "import './c';\n"),
    ];
    assert_eq!(cycles(&two), ["cycles:x:x/a.ts", "cycles:x:x/c.ts"]);
}
