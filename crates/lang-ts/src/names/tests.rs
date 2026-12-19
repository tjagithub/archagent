use proptest::prelude::*;

use crate::analyze;

fn names(src: &str) -> Vec<String> {
    analyze("src/x.tsx", src).functions.into_iter().map(|f| f.name).collect()
}

#[test]
fn a_function_without_a_name_is_named_by_its_place() {
    let cases: [(&str, &[&str]); 12] = [
        ("const foo = (a) => (b) => (c) => 1;", &["foo", "foo()", "foo()()"]),
        ("function foo() { return () => 1; }", &["foo", "foo()"]),
        ("foo((x) => x);", &["foo(ƒ)"]),
        ("foo(0)((x) => x);", &["foo()(ƒ)"]),
        ("a.b.items.filter(Boolean).map((x) => x);", &["filter().map(ƒ)"]),
        ("new Promise((done) => done());", &["new Promise(ƒ)"]),
        ("(() => 1)();", &["IIFE"]),
        ("export default () => 1;", &["default export"]),
        ("window.onload = function () {};", &["window.onload"]),
        (
            "function Player() { const save = useCallback(() => 1, []); return <b onClick={() => 2} />; }",
            &["Player", "Player › save › useCallback(ƒ)", "Player › onClick"],
        ),
        ("const load = () => q.then((r) => r);", &["load", "load › q.then(ƒ)"]),
        ("const xs = [() => 1, function () {}];", &["xs › arrow", "xs › function"]),
    ];
    for (src, expected) in cases {
        assert_eq!(names(src), expected, "{src}");
    }
}

#[test]
fn an_unrelated_callback_renames_nothing() {
    let busy = "useEffect(() => 1);";
    let before = names(busy);
    let after = names(&format!("items.map((x) => x);\n{busy}"));
    assert_eq!(after[1..], before[..]);
    assert_ne!(after[0], after[1]);
}

proptest! {
    #[test]
    fn every_function_gets_a_name(parts in prop::collection::vec(prop::sample::select(vec![
        "foo((x) => x);", "const a = () => () => 1;", "(function () {})();", "class C { m() { return () => 1; } }",
        "if (a) { b(() => 1) } else { c(function () {}) }", "switch (a) { case 1: d(() => 2); }",
        "const o = { k: () => 1, n() {} };", "x?.y(() => a && b(() => 1));", "declare function z(): void;",
    ]), 0..6)) {
        let found = names(&parts.join("\n"));
        prop_assert!(found.iter().all(|n| !n.is_empty() && n != "<anonymous>"), "{:?}", found);
    }
}
