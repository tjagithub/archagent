use std::collections::BTreeSet;

use proptest::prelude::*;

use super::Graph;

type Edges = BTreeSet<(String, String)>;

fn edges(list: &[(&str, &str)]) -> Edges {
    list.iter().map(|(a, b)| (a.to_string(), b.to_string())).collect()
}

fn graph(plain: &[(&str, &str)], passing: &[(&str, &str)]) -> Graph {
    let reexports = edges(passing);
    Graph { file_edges: edges(plain).union(&reexports).cloned().collect(), reexports, ..Graph::default() }
}

#[test]
fn importers_come_through_reexports_but_not_through_plain_imports() {
    let g = graph(&[("direct", "a"), ("far", "top"), ("user", "direct")], &[("index", "a"), ("top", "index")]);
    assert_eq!(g.importers("a"), BTreeSet::from(["direct", "far", "index", "top"]));
    assert!(g.importers("user").is_empty());
}

#[test]
fn files_that_reexport_each_other_end_the_search() {
    let g = graph(&[("user", "b")], &[("a", "b"), ("b", "a")]);
    assert_eq!(g.importers("a"), BTreeSet::from(["b", "user"]));
}

fn some() -> impl Strategy<Value = Edges> {
    prop::collection::btree_set(("[a-f]", "[a-f]"), 0..12)
}

proptest! {
    #[test]
    fn importers_hold_every_direct_one_and_never_the_file(plain in some(), reexports in some(), file in "[a-f]") {
        let g = Graph { file_edges: plain.union(&reexports).cloned().collect(), reexports, ..Graph::default() };
        let found = g.importers(&file);
        prop_assert!(!found.contains(file.as_str()));
        for (from, to) in &g.file_edges {
            prop_assert!(to != &file || from == &file || found.contains(from.as_str()));
        }
    }
}
