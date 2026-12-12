//! Axes score in [0, 1], symmetrically; signatures only pair definitions whose names match.

mod common;

use std::collections::BTreeSet;

use archagent_core::facts::{Def, DefKind, FileFacts};
use archagent_rules::Graph;
use archagent_rules::axes::{BUILTIN, DefRef, normalize_name};
use common::{analysis, def, findings};
use proptest::prelude::*;

const KINDS: [DefKind; 9] = [
    DefKind::Const,
    DefKind::Variable,
    DefKind::Function,
    DefKind::Class,
    DefKind::Interface,
    DefKind::Type,
    DefKind::Enum,
    DefKind::Struct,
    DefKind::Trait,
];

fn a_def() -> impl Strategy<Value = Def> {
    let members = prop::collection::btree_set("[a-d]", 0..4).prop_map(|s| s.into_iter().collect::<Vec<_>>());
    (
        "[a-zA-Z_-]{1,6}",
        prop::sample::select(&KINDS[..]),
        any::<bool>(),
        prop::option::of("[0-9]{1,2}"),
        any::<bool>(),
        members,
    )
        .prop_map(|(name, kind, exported, value, fixed, members)| Def {
            name,
            kind,
            line: 1,
            exported,
            value,
            fixed,
            members,
        })
}

fn a_path() -> impl Strategy<Value = &'static str> {
    prop::sample::select(&["src/a.ts", "src/b.ts", "src/a.rs"][..])
}

/// A definition as (name, kind, exported, value).
type Spec = (String, DefKind, bool, String);

/// Files `src/f{i}.ts` with definitions from a small pool of names, and imports between them.
fn snapshot() -> impl Strategy<Value = Vec<(String, FileFacts)>> {
    let defs = prop::collection::vec(("[aA_]{1,2}", prop::sample::select(&KINDS[..3]), any::<bool>(), "[12]"), 0..4);
    prop::collection::vec((defs, prop::collection::vec(0..4usize, 0..3)), 4).prop_map(|files| {
        let file = |(i, (defs, to)): (usize, (Vec<Spec>, Vec<usize>))| {
            let defs = defs.iter().zip(1..).map(|((n, k, e, v), l)| def(n, *k, l, *e, Some(v))).collect();
            let imports = common::imports(&to.iter().map(|j| format!("./f{j}")).collect::<Vec<_>>()).imports;
            (format!("src/f{i}.ts"), FileFacts { defs, imports, ..FileFacts::default() })
        };
        files.into_iter().enumerate().map(file).collect()
    })
}

proptest! {
    #[test]
    fn every_axis_scores_in_bounds_and_symmetrically(x in a_def(), y in a_def(), p in a_path(), q in a_path()) {
        let (a, b, g) = (DefRef { path: p, def: &x }, DefRef { path: q, def: &y }, Graph::default());
        for ax in BUILTIN {
            let (s, t) = (ax.similarity(a, b, &g), ax.similarity(b, a, &g));
            prop_assert_eq!(s, t, "{} is not symmetric", ax.name());
            prop_assert!(s.is_none_or(|s| (0.0..=1.0).contains(&s)), "{} scored {:?}", ax.name(), s);
        }
    }

    #[test]
    fn a_definition_is_identical_to_itself(x in a_def(), p in a_path()) {
        let (a, g) = (DefRef { path: p, def: &x }, Graph::default());
        for name in ["name", "exact-name", "scope", "visible-name", "kind", "namespace", "file"] {
            let ax = BUILTIN.iter().find(|ax| ax.name() == name).unwrap();
            prop_assert_eq!(ax.similarity(a, a, &g), Some(1.0), "{}", name);
        }
        let value = BUILTIN.iter().find(|ax| ax.name() == "value").unwrap();
        prop_assert_eq!(value.similarity(a, a, &g), x.value.as_ref().map(|_| 1.0));
        let members = BUILTIN.iter().find(|ax| ax.name() == "members").unwrap();
        prop_assert_eq!(members.similarity(a, a, &g), (!x.members.is_empty()).then_some(1.0));
    }

    #[test]
    fn normalize_name_ignores_case_and_separators(name in "[a-zA-Z0-9_-]{0,10}", at in any::<prop::sample::Index>()) {
        let n = normalize_name(&name);
        prop_assert_eq!(normalize_name(&n), n.clone());
        let mut spelled = name.to_uppercase();
        spelled.insert(at.index(spelled.len() + 1), if name.len() % 2 == 0 { '_' } else { '-' });
        prop_assert_eq!(normalize_name(&spelled), n);
    }

    #[test]
    fn signatures_pair_only_matching_names_and_report_the_importer(files in snapshot()) {
        let a = analysis(files.clone());
        let g = Graph::build(&a);
        let modules = ["conflicting-truth", "duplicate-definition", "shadowing", "homonym"].map(|m| format!("signature:{m}"));
        for m in &modules {
            for f in findings(&a, "", m) {
                let parts: Vec<&str> = f.key.split(':').collect();
                let [_, _, b_path, b_name, a_path, a_name] = parts[..] else { panic!("{}", f.key) };
                prop_assert_eq!(normalize_name(b_name), normalize_name(a_name), "{}", f.key);
                prop_assert!((b_path, f.line) != (a_path, f.related[0].line), "a definition paired with itself");
                if g.imports_file(a_path, b_path) || g.imports_file(b_path, a_path) {
                    prop_assert!(g.imports_file(b_path, a_path), "{} is reported on the imported side", f.key);
                }
            }
        }
        let names: Vec<String> = files.iter().flat_map(|(_, f)| f.defs.iter().map(|d| normalize_name(&d.name))).collect();
        if names.iter().collect::<BTreeSet<_>>().len() == names.len() {
            prop_assert!(modules.iter().all(|m| findings(&a, "", m).is_empty()), "distinct names never overlap");
        }
    }
}
