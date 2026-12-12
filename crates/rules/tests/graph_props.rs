//! Import resolution: targets exist or are named missing, edges are unique, and the rules built on them agree.

mod common;

use std::collections::BTreeSet;

use archagent_core::facts::{FileFacts, TsConfig};
use archagent_rules::{Graph, Target, missing_target, resolve};
use common::{analysis, findings, graph, imports, node, spec};
use proptest::prelude::*;

fn files() -> impl Strategy<Value = BTreeSet<String>> {
    prop::collection::btree_set("src/[ab]/f[0-4]\\.(ts|tsx|js)", 0..10)
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(64))]

    #[test]
    fn a_relative_spec_finds_a_snapshot_file_or_names_a_missing_one(files in files(), s in "(\\.\\./[ab]|\\.)/f[0-6](\\.(js|ts|json))?") {
        let set: BTreeSet<&str> = files.iter().map(String::as_str).collect();
        match resolve("src/a/x.ts", &s, &set) {
            Target::File(f) => prop_assert!(set.contains(f.as_str()) || f.ends_with(".json"), "{f}"),
            Target::Missing(m) => {
                prop_assert!(m.starts_with("src/") && !m.split('/').any(|x| x == ".." || x == "."), "{m}");
                prop_assert!(!set.contains(m.as_str()));
            }
            t => prop_assert!(false, "{t:?}"),
        }
        for f in &set {
            let to = f.strip_prefix("src/").unwrap();
            prop_assert_eq!(resolve("src/a/x.ts", &format!("../{to}"), &set), Target::File(f.to_string()));
            let stem = format!("../{}", to.rsplit_once('.').unwrap().0);
            let Target::File(found) = resolve("src/a/x.ts", &stem, &set) else { panic!("{stem}") };
            let prefix = format!("src/{}", &stem[3..]);
            prop_assert!(set.contains(found.as_str()) && found.starts_with(&prefix), "{} from {}", found, stem);
        }
    }

    #[test]
    fn a_bare_spec_names_its_package(scope in prop::option::of("[a-z]{1,4}"), name in "[a-z][a-z0-9.-]{0,6}", rest in "(/[a-z]{1,3}){0,2}") {
        let pkg = scope.map_or(name.clone(), |s| format!("@{s}/{name}"));
        prop_assert_eq!(resolve("a.ts", &format!("{pkg}{rest}"), &BTreeSet::new()), Target::Package(pkg));
        prop_assert_eq!(resolve("a.ts", &format!("/{name}"), &BTreeSet::new()), Target::Unresolved);
    }

    #[test]
    fn graph_edges_are_unique_and_match_file_edges(edges in prop::collection::vec((0..6usize, 0..6usize), 0..24)) {
        let g = Graph::build(&graph(6, &edges));
        let mut from_imports = BTreeSet::new();
        for (path, targets) in &g.imports {
            let unique: BTreeSet<String> = targets.iter().map(|(t, _)| format!("{t:?}")).collect();
            prop_assert_eq!(unique.len(), targets.len(), "{} has a target twice", path);
            for (t, _) in targets {
                if let Target::File(to) = t {
                    prop_assert!(to != path, "{path} imports itself");
                    from_imports.insert((path.clone(), to.clone()));
                }
            }
        }
        prop_assert_eq!(&from_imports, &g.file_edges);
        for &(a, b) in &edges {
            prop_assert_eq!(g.imports_file(&node(a), &node(b)), a != b);
        }
    }

    #[test]
    fn unresolved_names_each_missing_file_once(edges in prop::collection::vec((0..4usize, 0..8usize), 0..16)) {
        let found = findings(&graph(4, &edges), "", "unresolved");
        let got: BTreeSet<(String, String)> =
            found.iter().map(|f| (f.path.clone(), missing_target(f).unwrap().to_string())).collect();
        let want: BTreeSet<(String, String)> = edges
            .iter()
            .filter(|e| e.1 >= 4)
            .map(|&(i, j)| (node(i), node(j).trim_end_matches(".ts").to_string()))
            .collect();
        prop_assert_eq!(found.len(), got.len(), "one finding per missing target");
        prop_assert_eq!(got, want);
    }

    #[test]
    fn a_path_alias_leads_to_its_file_or_names_it_missing(
        present in prop::collection::btree_set("[a-z]{1,4}", 0..5),
        asked in prop::collection::vec("[a-z]{1,4}", 1..6),
    ) {
        let paths = vec![("~/*".to_string(), vec!["./src/*".to_string()]), ("~/x/*".into(), vec!["./deep/*".into()])];
        let tsconfig = TsConfig { extends: vec![], base_url: None, paths: Some(paths) };
        let config = FileFacts { tsconfig: Some(tsconfig), ..FileFacts::default() };
        let specs: Vec<String> = asked.iter().flat_map(|n| [format!("~/{n}"), format!("~/x/{n}")]).collect();
        let mut files: Vec<(String, FileFacts)> = vec![("tsconfig.json".into(), config), ("app/main.ts".into(), imports(&specs))];
        files.extend(present.iter().flat_map(|n| [format!("src/{n}.ts"), format!("deep/{n}.ts")]).map(|p| (p, FileFacts::default())));
        let g = Graph::build(&analysis(files));
        let want: Vec<Target> = asked
            .iter()
            .flat_map(|n| ["src", "deep"].map(|d| (d, n)))
            .map(|(d, n)| if present.contains(n) { Target::File(format!("{d}/{n}.ts")) } else { Target::Missing(format!("{d}/{n}")) })
            .collect();
        let mut seen = BTreeSet::new();
        let want: Vec<Target> = want.into_iter().filter(|t| seen.insert(format!("{t:?}"))).collect();
        let got: Vec<Target> = g.imports["app/main.ts"].iter().map(|(t, _)| t.clone()).collect();
        prop_assert_eq!(got, want);
    }

    #[test]
    fn relative_imports_are_flagged_exactly_when_they_cross_a_package(edges in prop::collection::vec((0..6usize, 0..6usize), 0..16)) {
        let path = |i: usize| format!("packages/p{}/src/f{i}.ts", i % 3);
        let specs = |i: usize| edges.iter().filter(|e| e.0 == i).map(|e| format!("../../p{}/src/f{}", e.1 % 3, e.1)).collect::<Vec<_>>();
        let manifest = |name: &str| FileFacts { package: Some(name.into()), ..FileFacts::default() };
        let mut files: Vec<(String, FileFacts)> = (0..6).map(|i| (path(i), imports(&specs(i)))).collect();
        files.push(("package.json".into(), manifest("app")));
        files.extend((0..3).map(|k| (format!("packages/p{k}/package.json"), manifest(&format!("@w/p{k}")))));
        let got: BTreeSet<String> = findings(&analysis(files), "", "package-paths").into_iter().map(|f| f.key).collect();
        let want: BTreeSet<String> =
            edges.iter().filter(|e| e.0 % 3 != e.1 % 3).map(|&(i, j)| format!("package-paths:{}:{}", path(i), path(j))).collect();
        prop_assert_eq!(got, want);
    }
}

#[test]
fn spec_reaches_node_from_either_directory() {
    let set: BTreeSet<&str> = ["src/a/f0.ts", "src/b/f1.ts"].into();
    for from in ["src/a/x.ts", "src/b/x.ts"] {
        assert_eq!(resolve(from, &spec(1), &set), Target::File(node(1)));
    }
}
