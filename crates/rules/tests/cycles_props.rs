//! Cycle findings agree with a naive reachability check on random import graphs.

mod common;

use std::collections::BTreeSet;

use common::{findings, graph, node};
use proptest::prelude::*;

const N: usize = 8;

/// Groups of two or more files that reach each other, from the transitive closure; `live` files only.
fn naive(edges: &[(usize, usize)], live: impl Fn(usize) -> bool) -> BTreeSet<BTreeSet<String>> {
    let mut r = [[false; N]; N];
    edges.iter().filter(|(a, b)| a != b && live(*a) && live(*b)).for_each(|&(a, b)| r[a][b] = true);
    for k in 0..N {
        for i in 0..N {
            for j in 0..N {
                r[i][j] |= r[i][k] && r[k][j];
            }
        }
    }
    let group = |i: usize| (0..N).filter(|&j| j == i || r[i][j] && r[j][i]).map(node).collect::<BTreeSet<_>>();
    (0..N).filter(|&i| live(i)).map(group).filter(|g| g.len() > 1).collect()
}

fn edges() -> impl Strategy<Value = Vec<(usize, usize)>> {
    prop::collection::vec((0..N, 0..N), 0..20)
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(64))]

    #[test]
    fn one_finding_per_group_that_the_closure_finds(edges in edges()) {
        let groups = naive(&edges, |_| true);
        let found = findings(&graph(N, &edges), "", "cycles");
        prop_assert_eq!(found.len(), groups.len(), "{:#?}", found);
        let mut keys = BTreeSet::new();
        for f in &found {
            let group = groups.iter().find(|g| g.first() == Some(&f.path));
            prop_assert!(group.is_some(), "{} anchors no group", f.path);
            prop_assert_eq!(f.metric.as_ref().unwrap().value, group.unwrap().len() as f64);
            prop_assert!(keys.insert(f.key.clone()), "duplicate key {}", f.key);
        }
    }

    #[test]
    fn the_reported_chain_follows_real_imports(edges in edges()) {
        let set: BTreeSet<(String, String)> = edges.iter().map(|&(a, b)| (node(a), node(b))).collect();
        for f in findings(&graph(N, &edges), "", "cycles") {
            let chain: Vec<&str> = f.message.trim_start_matches("Import cycle: ").split(" (").next().unwrap().split(" → ").collect();
            prop_assert_eq!(chain.first(), chain.last());
            for w in chain.windows(2) {
                prop_assert!(set.contains(&(w[0].to_string(), w[1].to_string())), "{} → {} is no import", w[0], w[1]);
            }
        }
    }

    #[test]
    fn imports_only_forward_give_no_cycle(edges in edges()) {
        let forward: Vec<_> = edges.into_iter().map(|(a, b)| (a.min(b), a.max(b))).filter(|(a, b)| a != b).collect();
        prop_assert!(findings(&graph(N, &forward), "", "cycles").is_empty());
    }

    #[test]
    fn files_turned_off_leave_the_cycles_of_the_rest(edges in edges()) {
        let off = "[[view]]\nname = \"b\"\npaths = [\"src/b/**\"]\ncycles = \"off\"\n";
        let groups = naive(&edges, |i| i % 2 == 0);
        let found: BTreeSet<String> = findings(&graph(N, &edges), off, "cycles").into_iter().map(|f| f.path).collect();
        prop_assert_eq!(found, groups.iter().map(|g| g.first().unwrap().clone()).collect::<BTreeSet<_>>());
    }
}
