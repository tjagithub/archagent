//! Layer verdicts per import target, configuration errors, and views that turn each module off.

mod common;

use archagent_core::facts::{Def, DefKind, FileFacts, Import};
use archagent_rules::{Analysis, evaluate, gate, missing_target};
use common::{analysis, def, function, policy};

fn file(specs: &[&str], defs: Vec<Def>) -> FileFacts {
    let imports = specs.iter().zip(1..).map(|(s, line)| Import {
        specifier: s.to_string(),
        line,
        names: None,
        reexport: false,
        type_only: false,
    });
    FileFacts { imports: imports.collect(), defs, ..FileFacts::default() }
}

fn snapshot(files: Vec<(&str, FileFacts)>) -> Analysis {
    analysis(files.into_iter().map(|(p, f)| (p.to_string(), f)))
}

const LAYERS: &str = r#"
[[layer]]
name = "domain"
paths = ["src/domain/**"]
may_import = ["shared"]
deny_packages = ["express*"]

[[layer]]
name = "infra"
paths = ["src/infra/**"]
may_import = ["domain", "shared"]

[[layer]]
name = "shared"
paths = ["src/shared/**"]

[[layer]]
name = "app"
paths = ["src/app/**"]
"#;

#[test]
fn each_kind_of_target_gets_its_layer_verdict() {
    let specs = ["./b", "../shared/s", "../infra/db", "../loose/x", "express", "lodash", "./gone"];
    let a = snapshot(vec![
        ("src/domain/a.ts", file(&specs, vec![])),
        ("src/domain/b.ts", FileFacts::default()),
        ("src/domain/m.rs", file(&["super::x"], vec![])),
        ("src/shared/s.ts", FileFacts::default()),
        ("src/infra/db.ts", FileFacts::default()),
        ("src/loose/x.ts", FileFacts::default()),
        ("src/app/x.ts", file(&["../domain/b"], vec![])),
    ]);
    let found = evaluate(&a, &policy(LAYERS)).unwrap().findings.into_iter().filter(|f| f.module == "layers");
    let got: Vec<_> = found.map(|f| (f.key, f.line, f.fix.unwrap())).collect();
    let want = [
        ("layers:src/app/x.ts:src/domain/b.ts", 1, "Depend on an interface owned by app and implement it in domain."),
        (
            "layers:src/domain/a.ts:package:express",
            5,
            "Move the express code to an outer layer behind an interface owned by domain.",
        ),
        (
            "layers:src/domain/a.ts:src/infra/db.ts",
            3,
            "Move the code it needs into a layer that domain and infra may both import (domain, shared), or depend \
             on an interface owned by domain and implement it in infra.",
        ),
    ];
    assert_eq!(got, want.map(|(k, l, f)| (k.to_string(), l, f.to_string())));
}

#[test]
fn a_glob_that_does_not_compile_is_a_configuration_error() {
    let a = snapshot(vec![("src/a.ts", FileFacts::default())]);
    let layer = |field: &str| format!("[[layer]]\nname = \"l\"\npaths = [\"src/**\"]\n{field} = [\"src/[a\"]\n");
    for toml in [layer("paths").replace("paths = [\"src/**\"]\n", ""), layer("deny_packages")] {
        assert!(evaluate(&a, &policy(&toml)).is_err(), "{toml}");
        assert!(gate(&a, &policy(&toml)).is_err(), "{toml}");
    }
    let context = "[[context]]\nname = \"c\"\npaths = [\"src/[a\"]\n";
    assert!(evaluate(&a, &policy(context)).is_err());
    assert!(gate(&a, &policy(context)).is_ok());
}

/// One snapshot with a finding of every module in `src/x`.
fn everything() -> Analysis {
    let mut a = file(&["./c", "../y/b", "./gone", "../../pkg/p"], vec![def("X", DefKind::Const, 9, true, Some("1"))]);
    a.functions = vec![function("deep", 1, 50)];
    snapshot(vec![
        ("src/x/a.ts", a),
        ("src/x/c.ts", file(&["./a"], vec![def("X", DefKind::Const, 1, true, Some("2"))])),
        ("src/y/b.ts", FileFacts::default()),
        ("pkg/package.json", FileFacts { package: Some("pkg".into()), ..FileFacts::default() }),
        ("pkg/p.ts", FileFacts::default()),
    ])
}

const MODULES: [&str; 6] =
    ["complexity", "layers", "cycles", "unresolved", "package-paths", "signature:conflicting-truth"];

#[test]
fn every_module_is_silent_where_a_view_turns_it_off() {
    let base = "[modules]\ncomplexity = { level = \"enforce\", max_cognitive = 3 }\n\n\
                [[layer]]\nname = \"x\"\npaths = [\"src/x/**\"]\n\n[[layer]]\nname = \"y\"\npaths = [\"src/y/**\"]\n";
    let a = everything();
    let modules = |toml: &str| -> Vec<String> {
        let mut m: Vec<_> = evaluate(&a, &policy(toml)).unwrap().findings.into_iter().map(|f| f.module).collect();
        m.dedup();
        m.sort();
        m
    };
    let all = modules(base);
    for m in MODULES {
        assert!(all.iter().any(|f| f == m), "{m} missing from {all:?}");
        let off = format!("{base}\n[[view]]\nname = \"quiet\"\npaths = [\"src/x/**\"]\n\"{m}\" = \"off\"\n");
        let rest: Vec<_> = all.iter().filter(|f| *f != m).cloned().collect();
        assert_eq!(modules(&off), rest, "{m} off");
    }
}

#[test]
fn the_missing_target_is_read_only_from_an_unresolved_key() {
    let found = evaluate(&everything(), &policy("")).unwrap().findings;
    let mut f = found.into_iter().find(|f| f.module == "unresolved").unwrap();
    assert_eq!(missing_target(&f), Some("src/x/gone"));
    for key in
        ["layers:src/x/a.ts:src/x/gone", "unresolvedsrc/x/a.ts:x", "unresolved:src/y/b.ts:x", "unresolved:src/x/a.ts"]
    {
        f.key = key.into();
        assert_eq!(missing_target(&f), None, "{key}");
    }
}
