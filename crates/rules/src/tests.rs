use std::sync::Arc;

use archagent_core::{Config, Level, Policy};
use archagent_lang_ts::analyze;

use super::*;

fn analysis(files: &[(&str, &str)]) -> Analysis {
    Analysis { files: files.iter().map(|(p, s)| (p.to_string(), Arc::new(analyze(p, s)))).collect() }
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
fn no_overlap_without_visibility() {
    let a = analysis(&[("src/a.ts", "export const LIMIT = 1;\n"), ("src/b.ts", "export const LIMIT = 2;\n")]);
    let eval = evaluate(&a, &policy("")).unwrap();
    assert!(eval.findings.iter().all(|f| !f.module.starts_with("signature:")), "{:#?}", eval.findings);
}

#[test]
fn duplicate_and_shadowing() {
    let a = analysis(&[
        ("src/a.ts", "export const RATE = 3;\nexport class Order {}\n"),
        ("src/b.ts", "import './a';\nexport const rate = 3;\nexport function order() {}\n"),
    ]);
    let modules: Vec<String> = evaluate(&a, &policy("")).unwrap().findings.into_iter().map(|f| f.module).collect();
    assert!(modules.contains(&"signature:duplicate-definition".into()), "{modules:?}");
    assert!(modules.contains(&"signature:shadowing".into()), "{modules:?}");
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
