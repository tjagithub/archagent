//! Each axis, case by case: every condition of its decision flips the score alone (MC/DC).

mod common;

use archagent_core::contexts::Contexts;
use archagent_core::facts::{Def, DefKind, FileFacts, Import};
use archagent_rules::axes::{DefRef, find, normalize_name};
use archagent_rules::{Analysis, Graph};
use common::{analysis, def};

/// A snapshot where each `(from, to, names)` imports `to` from `from`; `names` `None` binds all.
fn snapshot(edges: &[(&str, &str, Option<&[&str]>)]) -> Analysis {
    let files = ["src/a.ts", "src/b.ts"].map(|p| {
        let imports = edges.iter().filter(|e| e.0 == p).map(|(_, to, names)| Import {
            specifier: format!("./{}", to.trim_start_matches("src/").trim_end_matches(".ts")),
            line: 1,
            names: names.map(|n| n.iter().map(|s| s.to_string()).collect()),
            reexport: false,
            type_only: false,
        });
        (p.to_string(), FileFacts { imports: imports.collect(), ..FileFacts::default() })
    });
    analysis(files)
}

fn score(axis: &str, a: (&str, &Def), b: (&str, &Def), graph: &Graph) -> Option<f32> {
    let (a, b) = (DefRef { path: a.0, def: a.1 }, DefRef { path: b.0, def: b.1 });
    find(axis).unwrap().similarity(a, b, graph)
}

fn describe(axis: &str, a: &Def, b: &Def) -> Option<String> {
    find(axis).unwrap().describe(DefRef { path: "a.ts", def: a }, DefRef { path: "b.ts", def: b })
}

fn named(name: &str, exported: bool) -> Def {
    def(name, DefKind::Const, 1, exported, None)
}

#[test]
fn name_compares_exactly_when_either_side_is_rust() {
    let (upper, lower) = (named("Foo_Bar", false), named("foobar", false));
    let g = Graph::default();
    for (pa, pb, want) in [("a.ts", "b.ts", 1.0), ("a.rs", "b.ts", 0.0), ("a.ts", "b.rs", 0.0), ("a.rs", "b.rs", 0.0)] {
        assert_eq!(score("name", (pa, &upper), (pb, &lower), &g), Some(want), "{pa} {pb}");
    }
    assert_eq!(normalize_name("a_b-C"), "abc");
}

#[test]
fn scope_needs_one_file_or_an_import_of_an_exported_definition() {
    let (a, b) = ("src/a.ts", "src/b.ts");
    type Row<'a> = (&'a str, bool, bool, &'a [(&'a str, &'a str, Option<&'a [&'a str]>)], f32);
    let cases: [Row<'_>; 8] = [
        (b, false, false, &[], 0.0),
        (a, false, false, &[], 1.0),
        (b, true, false, &[(b, a, None)], 1.0),
        (b, true, false, &[], 0.0),
        (b, false, false, &[(b, a, None)], 0.0),
        (b, false, true, &[(a, b, None)], 1.0),
        (b, false, true, &[], 0.0),
        (b, false, false, &[(a, b, None)], 0.0),
    ];
    for (i, (pb, a_exported, b_exported, edges, want)) in cases.into_iter().enumerate() {
        let g = Graph::build(&snapshot(edges));
        let (da, db) = (named("X", a_exported), named("X", b_exported));
        assert_eq!(score("scope", (a, &da), (pb, &db), &g), Some(want), "case {i}");
    }
}

#[test]
fn a_visible_name_is_in_one_file_or_imported_by_name() {
    let (a, b) = ("src/a.ts", "src/b.ts");
    type Row<'a> = (&'a str, bool, &'a [(&'a str, &'a str, Option<&'a [&'a str]>)], f32);
    let cases: [Row<'_>; 7] = [
        (b, true, &[], 0.0),
        (a, false, &[], 1.0),
        (b, true, &[(a, b, Some(&["X"]))], 1.0),
        (b, true, &[(b, a, Some(&["X"]))], 1.0),
        (b, false, &[(b, a, Some(&["X"]))], 0.0),
        (b, true, &[(b, a, Some(&["Y"]))], 0.0),
        (b, true, &[(b, a, None)], 1.0),
    ];
    for (i, (pb, exported, edges, want)) in cases.into_iter().enumerate() {
        let g = Graph::build(&snapshot(edges));
        let x = named("X", exported);
        assert_eq!(score("visible-name", (a, &x), (pb, &x), &g), Some(want), "case {i}");
    }
}

#[test]
fn fixed_and_exported_need_both_sides() {
    let g = Graph::default();
    for (fa, fb, want) in [(true, true, 1.0), (false, true, 0.0), (true, false, 0.0)] {
        let (mut x, mut y) = (named("X", fa), named("X", fb));
        (x.fixed, y.fixed) = (fa, fb);
        assert_eq!(score("fixed", ("a.ts", &x), ("b.ts", &y), &g), Some(want), "fixed {fa} {fb}");
        assert_eq!(score("exported", ("a.ts", &x), ("b.ts", &y), &g), Some(want), "exported {fa} {fb}");
    }
}

#[test]
fn namespaces_overlap_on_a_shared_type_or_value_side() {
    use DefKind::*;
    let g = Graph::default();
    let cases =
        [(Type, Interface, 1.0), (Const, Function, 1.0), (Type, Const, 0.0), (Class, Const, 1.0), (Trait, Enum, 1.0)];
    for (ka, kb, want) in cases {
        let (x, y) = (def("X", ka, 1, true, None), def("X", kb, 1, true, None));
        assert_eq!(score("namespace", ("a.ts", &x), ("b.ts", &y), &g), Some(want), "{ka:?} {kb:?}");
    }
}

#[test]
fn namespace_describe_names_every_kind() {
    use DefKind::*;
    let kinds = [
        (Const, "value"),
        (Variable, "value"),
        (Function, "value"),
        (Interface, "type"),
        (Trait, "type"),
        (Type, "type"),
        (Class, "type and value"),
        (Struct, "type and value"),
        (Enum, "type and value"),
    ];
    for (kind, want) in kinds {
        let (x, c) = (def("X", kind, 1, true, None), def("X", Const, 1, true, None));
        assert_eq!(describe("namespace", &x, &c).as_deref(), Some(format!("{want} → value").as_str()));
    }
}

#[test]
fn value_and_context_cannot_compare_an_unknown_side() {
    let (one, none) = (def("X", DefKind::Const, 1, true, Some("1")), named("X", true));
    assert_eq!(describe("value", &one, &one).as_deref(), Some("1 → 1"));
    assert_eq!(describe("value", &none, &one), None);
    assert_eq!(describe("value", &one, &none), None);
    assert_eq!(score("value", ("a.ts", &one), ("b.ts", &none), &Graph::default()), None);
    let mut g = Graph::default();
    g.contexts = Contexts::new(["a.ts", "c.ts"], &[], &[]).unwrap();
    assert_eq!(score("context", ("a.ts", &one), ("c.ts", &one), &g), Some(1.0));
    assert_eq!(score("context", ("a.ts", &one), ("b.ts", &one), &g), None);
    assert_eq!(score("context", ("b.ts", &one), ("a.ts", &one), &g), None);
}

#[test]
fn members_show_at_most_four_of_their_own() {
    let with = |members: &[&str]| Def { members: members.iter().map(|m| m.to_string()).collect(), ..named("X", true) };
    let (many, one, none) = (with(&["a", "b", "c", "d", "e", "f"]), with(&["a"]), with(&[]));
    assert_eq!(describe("members", &many, &one).as_deref(), Some("b, c, d, e, … → none of its own"));
    assert_eq!(describe("members", &one, &with(&["a", "z"])).as_deref(), Some("none of its own → z"));
    let g = Graph::default();
    assert_eq!(score("members", ("a.ts", &many), ("b.ts", &one), &g), Some(1.0 / 6.0));
    assert_eq!(score("members", ("a.ts", &many), ("b.ts", &none), &g), None);
    assert_eq!(score("members", ("a.ts", &none), ("b.ts", &many), &g), None);
}
