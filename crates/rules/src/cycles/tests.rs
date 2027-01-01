use std::collections::BTreeSet;

use proptest::prelude::*;

use super::*;

const N: usize = 8;

/// Node names and a random edge list between them, self-loops included.
fn graph() -> impl Strategy<Value = Vec<(usize, usize)>> {
    prop::collection::vec((0..N, 0..N), 0..24)
}

fn names() -> Vec<String> {
    (0..N).map(|i| format!("src/d{}/n{i}.ts", i % 3)).collect()
}

fn adj<'a>(names: &'a [String], edges: &[(usize, usize)]) -> Adjacency<'a> {
    let mut adj: Adjacency = names.iter().map(|n| (n.as_str(), vec![])).collect();
    for (k, &(a, b)) in edges.iter().enumerate() {
        adj.get_mut(names[a].as_str()).unwrap().push((names[b].as_str(), k as u32 + 1));
    }
    adj
}

/// reach[i][j]: a path of one or more edges leads from i to j (Floyd-Warshall).
fn closure(edges: &[(usize, usize)]) -> [[bool; N]; N] {
    let mut r = [[false; N]; N];
    edges.iter().for_each(|&(a, b)| r[a][b] = true);
    for k in 0..N {
        for i in 0..N {
            for j in 0..N {
                r[i][j] |= r[i][k] && r[k][j];
            }
        }
    }
    r
}

/// The groups of two or more nodes that reach each other, by the closure.
fn naive_groups(edges: &[(usize, usize)]) -> BTreeSet<BTreeSet<usize>> {
    let r = closure(edges);
    let group = |i: usize| (0..N).filter(|&j| j == i || r[i][j] && r[j][i]).collect::<BTreeSet<_>>();
    (0..N).map(group).filter(|g| g.len() > 1).collect()
}

/// The fewest edges of a closed walk through `start` that stays in `group`.
fn naive_shortest(edges: &[(usize, usize)], group: &BTreeSet<usize>, start: usize) -> Option<usize> {
    let mut at: BTreeSet<usize> = [start].into();
    for len in 1..=N {
        let step = edges.iter().filter(|(a, b)| at.contains(a) && group.contains(b)).map(|&(_, b)| b);
        at = step.collect();
        if at.contains(&start) {
            return Some(len);
        }
    }
    None
}

proptest! {
    #[test]
    fn tarjan_agrees_with_the_transitive_closure(edges in graph()) {
        let names = names();
        let index = |s: &str| names.iter().position(|n| n == s).unwrap();
        let got: BTreeSet<BTreeSet<usize>> =
            components(&adj(&names, &edges)).into_iter().map(|g| g.into_iter().map(index).collect()).collect();
        prop_assert_eq!(got, naive_groups(&edges));
    }

    #[test]
    fn shortest_cycle_is_a_real_loop_of_minimal_length(edges in graph()) {
        let names = names();
        let adj = adj(&names, &edges);
        for group in naive_groups(&edges) {
            let start = *group.first().unwrap();
            let members: BTreeSet<&str> = group.iter().map(|&i| names[i].as_str()).collect();
            let cycle = shortest_cycle(&adj, &members, &names[start]);
            prop_assert_eq!(Some(cycle.len()), naive_shortest(&edges, &group, start));
            prop_assert_eq!(cycle[0].0, names[start].as_str());
            for (k, &(from, line)) in cycle.iter().enumerate() {
                let to = cycle.get(k + 1).map_or(names[start].as_str(), |c| c.0);
                prop_assert!(adj[from].contains(&(to, line)), "{from} -> {to} at {line} is no edge");
            }
        }
    }

    #[test]
    fn keys_are_unique_and_common_dir_holds_every_member(edges in graph()) {
        let names = names();
        let groups: Vec<BTreeSet<&str>> =
            components(&adj(&names, &edges)).into_iter().map(|g| g.into_iter().collect()).collect();
        let keys = keys(MODULE, &groups);
        prop_assert_eq!(keys.iter().collect::<BTreeSet<_>>().len(), groups.len());
        for g in &groups {
            let dir = common_dir(g);
            prop_assert!(dir == "." || g.iter().all(|m| m.starts_with(&format!("{dir}/"))), "{dir} of {g:?}");
        }
    }
}

#[test]
fn generated_files_are_known_by_name() {
    for path in ["src/routeTree.gen.ts", "a.generated.tsx", "src/__generated__/types.ts"] {
        assert!(generated(path), "{path}");
    }
    for path in ["src/gen.ts", "src/generated/a.ts", "src/genre.ts"] {
        assert!(!generated(path), "{path}");
    }
}

#[test]
fn rust_files_use_their_ancestors_and_crate_root() {
    assert!(uses_ancestor("src/a/b.rs", "src/a.rs"));
    assert!(uses_ancestor("src/a/b.rs", "src/lib.rs"));
    assert!(uses_ancestor("src/m/c.rs", "src/m/mod.rs"));
    assert!(uses_ancestor("x.rs", "lib.rs"));
    assert!(!uses_ancestor("src/a.rs", "src/b.rs"));
    assert!(!uses_ancestor("src/a/b.ts", "src/a.ts"), "TypeScript has no module nesting");
}
