//! Layer, gate and complexity findings agree with a direct reading of the configuration.

mod common;

use std::collections::BTreeSet;

use archagent_core::facts::FileFacts;
use archagent_rules::{evaluate, gate};
use common::{analysis, findings, function, imports, policy};
use proptest::prelude::*;

const N: usize = 8;
const K: usize = 3;

fn node(i: usize) -> String {
    format!("src/l{}/f{i}.ts", i % K)
}

/// A snapshot where each `(i, j)` imports file j from file i, and each `(i, p)` the package `pkg{p}`.
fn snapshot(edges: &[(usize, usize)], packages: &[(usize, usize)]) -> archagent_rules::Analysis {
    let specs = |i: usize| {
        let files = edges.iter().filter(|e| e.0 == i).map(|e| format!("../l{}/f{}", e.1 % K, e.1));
        files.chain(packages.iter().filter(|p| p.0 == i).map(|p| format!("pkg{}/sub", p.1))).collect::<Vec<_>>()
    };
    analysis((0..N).map(|i| (node(i), imports(&specs(i)))))
}

/// One `[[layer]]` per directory; `allowed[a][b]` lets layer a import layer b.
fn layers(allowed: &[[bool; K]; K], deny: &str) -> String {
    let block = |a: usize| {
        let may: Vec<String> = (0..K).filter(|&b| allowed[a][b]).map(|b| format!("\"l{b}\"")).collect();
        let deny = if a == 0 { deny } else { "" };
        format!("[[layer]]\nname = \"l{a}\"\npaths = [\"src/l{a}/**\"]\nmay_import = [{}]\n{deny}\n", may.join(", "))
    };
    (0..K).map(block).collect()
}

fn edges() -> impl Strategy<Value = Vec<(usize, usize)>> {
    prop::collection::vec((0..N, 0..N), 0..20)
}

fn keys(a: &archagent_rules::Analysis, toml: &str, module: &str) -> BTreeSet<String> {
    findings(a, toml, module).into_iter().map(|f| f.key).collect()
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(64))]

    #[test]
    fn a_layer_list_that_allows_everything_finds_nothing(edges in edges()) {
        let a = snapshot(&edges, &[]);
        prop_assert!(keys(&a, &layers(&[[true; K]; K], ""), "layers").is_empty());
        let one = "[[layer]]\nname = \"all\"\npaths = [\"src/**\"]\n";
        prop_assert!(keys(&a, one, "layers").is_empty());
    }

    #[test]
    fn a_finding_for_exactly_the_imports_across_a_closed_boundary(edges in edges(), allowed in any::<[[bool; K]; K]>()) {
        let want: BTreeSet<String> = edges
            .iter()
            .filter(|&&(i, j)| i != j && i % K != j % K && !allowed[i % K][j % K])
            .map(|&(i, j)| format!("layers:{}:{}", node(i), node(j)))
            .collect();
        prop_assert_eq!(keys(&snapshot(&edges, &[]), &layers(&allowed, ""), "layers"), want);
    }

    #[test]
    fn denied_packages_are_found_only_in_their_layer(packages in prop::collection::vec((0..N, 0..3usize), 0..12)) {
        let toml = layers(&[[true; K]; K], "deny_packages = [\"pkg0\"]");
        let want: BTreeSet<String> =
            packages.iter().filter(|&&(i, p)| i % K == 0 && p == 0).map(|&(i, _)| format!("layers:{}:package:pkg0", node(i))).collect();
        prop_assert_eq!(keys(&snapshot(&[], &packages), &toml, "layers"), want);
    }

    #[test]
    fn the_gate_reports_what_evaluate_reports_for_its_modules(edges in edges(), allowed in any::<[[bool; K]; K]>()) {
        let (a, p) = (snapshot(&edges, &[]), policy(&layers(&allowed, "")));
        let gated: BTreeSet<String> = gate(&a, &p).unwrap().into_iter().map(|f| f.key).collect();
        let all = evaluate(&a, &p).unwrap().findings;
        let gated_too = all.iter().filter(|f| archagent_rules::GATED.contains(&f.module.as_str())).map(|f| f.key.clone());
        prop_assert_eq!(gated, gated_too.collect::<BTreeSet<_>>());
        prop_assert!(all.is_sorted_by(|x, y| x.key <= y.key), "findings sorted by key");
        let again: Vec<String> = evaluate(&a, &p).unwrap().findings.into_iter().map(|f| f.key).collect();
        prop_assert_eq!(again, all.into_iter().map(|f| f.key).collect::<Vec<_>>());
    }

    #[test]
    fn complexity_finds_each_function_over_budget(
        scores in prop::collection::vec(("[ab]", 0u32..30), 0..10),
        budget in 1u32..20,
    ) {
        let functions = scores.iter().zip(1..).map(|((n, c), l)| function(n, l, *c)).collect();
        let a = analysis([("src/x.ts".to_string(), FileFacts { functions, ..FileFacts::default() })]);
        let toml = format!("[modules]\ncomplexity = {{ level = \"enforce\", max_cognitive = {budget} }}\n");
        let found = findings(&a, &toml, "complexity");
        prop_assert_eq!(found.len(), scores.iter().filter(|(_, c)| *c > budget).count());
        prop_assert_eq!(found.iter().map(|f| &f.key).collect::<BTreeSet<_>>().len(), found.len(), "keys unique");
    }
}
