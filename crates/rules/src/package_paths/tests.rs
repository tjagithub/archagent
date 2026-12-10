use std::sync::Arc;

use archagent_core::{Config, Policy};

use crate::{Analysis, evaluate};

fn found(files: &[(&str, &str)]) -> Vec<String> {
    let facts = |p: &str, s: &str| Arc::new(archagent_lang_ts::analyze(p, s));
    let files = files.iter().map(|(p, s)| (p.to_string(), facts(p, s))).collect();
    let a = Analysis { files, ..Analysis::default() };
    let findings = evaluate(&a, &Policy::new(Config::default()).unwrap()).unwrap().findings;
    findings.into_iter().filter(|f| f.module == "package-paths").map(|f| f.key).collect()
}

#[test]
fn a_relative_path_into_another_package_is_found() {
    let got = found(&[
        ("package.json", r#"{"name": "app"}"#),
        ("packages/a/package.json", r#"{"name": "@w/a"}"#),
        (
            "packages/a/src/x.ts",
            "import '../../b/src/y';\nimport '../../b/src/y.js';\nimport './own';\nimport '@w/b';\n",
        ),
        ("packages/a/src/own.ts", "import '../../../shared';\nimport '../../b/src/gone';\n"),
        ("packages/b/package.json", r#"{"name": "@w/b", "main": "./src/y.ts"}"#),
        ("packages/b/src/y.ts", ""),
        ("packages/b/index.ts", ""),
        ("shared.ts", ""),
        ("src/app.ts", "import '../packages/b';\n"),
    ]);
    let want = ["packages/a/src/x.ts:packages/b/src/y.ts", "src/app.ts:packages/b/index.ts"];
    assert_eq!(got, want.map(|k| format!("package-paths:{k}")));
}

#[test]
fn a_manifest_without_a_name_is_no_package() {
    let got = found(&[
        ("package.json", r#"{"name": "app"}"#),
        ("src/a.ts", "import '../esm/b';\n"),
        ("esm/package.json", r#"{"type": "module"}"#),
        ("esm/b.ts", "import '../src/a';\n"),
    ]);
    assert!(got.is_empty(), "{got:?}");
}
