use std::sync::Arc;

use archagent_core::{Config, Policy};

use crate::{Analysis, Graph, Target, evaluate};

fn analysis(files: &[(&str, &str)]) -> Analysis {
    let facts = |p: &str, s: &str| Arc::new(archagent_lang_ts::analyze(p, s));
    Analysis { files: files.iter().map(|(p, s)| (p.to_string(), facts(p, s))).collect(), ..Analysis::default() }
}

const LAYERS: &str = r#"
[[layer]]
name = "domain"
paths = ["src/domain/**"]

[[layer]]
name = "ui"
paths = ["src/ui/**"]
may_import = ["domain"]
"#;

/// The (path, line) of each finding of `module`.
fn found(a: &Analysis, module: &str) -> Vec<(String, u32)> {
    let policy = Policy::new(Config::parse(LAYERS, "test").unwrap()).unwrap();
    let eval = evaluate(a, &policy).unwrap();
    eval.findings.into_iter().filter(|f| f.module == module).map(|f| (f.path, f.line)).collect()
}

#[test]
fn layers_see_dynamic_worker_type_and_json_imports() {
    let a = analysis(&[
        ("src/domain/lazy.ts", "export const go = () => import('../ui/view');\n"),
        ("src/domain/worker.ts", "\nimport W from '../ui/w.ts?worker';\n"),
        ("src/domain/kind.ts", "export type V = import('../ui/view').View;\n"),
        ("src/domain/data.ts", "import d from '../ui/theme.json' with { type: 'json' };\n"),
        ("src/ui/view.ts", "import d from '../domain/rates.json' with { type: 'json' };\nimport './theme.json';\n"),
        ("src/ui/w.ts", "export {};\n"),
    ]);
    let expected = [("data", 1), ("kind", 1), ("lazy", 1), ("worker", 2)];
    assert_eq!(found(&a, "layers"), expected.map(|(f, l)| (format!("src/domain/{f}.ts"), l)));
}

#[test]
fn a_dynamic_import_closes_a_cycle() {
    let a = analysis(&[
        ("src/ui/a.ts", "import { b } from './b';\n"),
        ("src/ui/b.ts", "export const b = () => import('./a');\n"),
    ]);
    assert_eq!(found(&a, "cycles"), [("src/ui/a.ts".to_string(), 1)]);
}

#[test]
fn json_resolves_by_path_through_aliases_and_workspace_packages() {
    let a = analysis(&[
        ("tsconfig.json", r#"{"compilerOptions": {"paths": {"~/*": ["./src/*"]}}}"#),
        ("packages/d/package.json", r#"{"name": "@w/d", "exports": {"./*": "./data/*"}}"#),
        ("src/a.ts", "import '~/x.json';\nimport '@w/d/y.json';\nimport 'other/z.json';\nimport './gone';\n"),
    ]);
    let g = Graph::build(&a);
    let got: Vec<_> = g.imports["src/a.ts"].iter().map(|(t, _)| t.clone()).collect();
    let file = |f: &str| Target::File(f.into());
    let other = Target::Package("other".into());
    assert_eq!(got, [file("src/x.json"), file("packages/d/data/y.json"), other, Target::Missing("src/gone".into())]);
}

mod props {
    use std::collections::BTreeSet;

    use proptest::prelude::*;

    use crate::specifier::{capture, data_file, join, normalize, package_name, parent, probe};

    const SEG: &str = "[a-z0-9_-]{1,5}";

    proptest! {
        #[test]
        fn normalize_is_idempotent_and_leaves_no_dot_segments(path in "[a./]{0,24}") {
            if let Some(n) = normalize(&path) {
                prop_assert_eq!(normalize(&n), Some(n.clone()));
                prop_assert!(n.is_empty() || n.split('/').all(|s| !matches!(s, "" | "." | "..")), "{n}");
            }
        }

        #[test]
        fn a_dir_and_back_normalizes_to_itself(dir in prop::collection::vec(SEG, 1..4), name in SEG) {
            let dir = dir.join("/");
            prop_assert_eq!(normalize(&join(&dir, &format!("./{name}/.."))), Some(dir.clone()));
            let joined = join(&dir, &name);
            prop_assert_eq!(parent(&joined), dir.as_str());
            prop_assert_eq!(parent(&name), "");
        }

        #[test]
        fn capture_returns_what_the_star_stands_for(pre in "[a-z./@~#]{0,4}", star in "[a-z/.]{0,6}", post in "[a-z.]{0,4}") {
            let (key, spec) = (format!("{pre}*{post}"), format!("{pre}{star}{post}"));
            prop_assert_eq!(capture(&key, &spec), Some(star.as_str()));
            let exact = format!("{pre}{post}");
            prop_assert_eq!(capture(&exact, &exact), Some(""));
        }

        #[test]
        fn package_name_is_the_first_segment_or_the_scope_and_name(scope in prop::option::of(SEG), name in SEG, rest in "(/[a-z]{1,4}){0,3}") {
            let full = scope.as_ref().map_or(name.clone(), |s| format!("@{s}/{name}"));
            prop_assert_eq!(package_name(&format!("{full}{rest}")), full);
        }

        #[test]
        fn probe_finds_only_snapshot_files(files in prop::collection::btree_set("[ab]/[xy](\\.(ts|js|tsx|json))?(/index\\.ts)?", 0..8), base in "[ab]/[xy](\\.(js|jsx|mjs))?") {
            let set: BTreeSet<&str> = files.iter().map(String::as_str).collect();
            if let Some(found) = probe(&base, &set) {
                prop_assert!(set.contains(found.as_str()), "{found} not in {set:?}");
                prop_assert!(found.starts_with(base.split('.').next().unwrap()), "{found} from {base}");
            }
            for f in &set {
                prop_assert_eq!(probe(&format!("./{f}"), &set), Some(f.to_string()), "a file names itself");
            }
            prop_assert_eq!(data_file(&base), None::<String>);
        }
    }
}
