use archagent_core::finding::Metric;
use archagent_core::{Finding, Level};
use proptest::prelude::*;

use super::{Line, SCHEMA, Set, parse, policy_id, render};

fn finding(key: &str, value: Option<f64>) -> Finding {
    Finding {
        module: "layers".into(),
        name: "forbidden-layer-imports".into(),
        key: key.into(),
        path: "src/a.ts".into(),
        line: 1,
        symbol: None,
        message: format!("{key} breaks a rule"),
        fix: None,
        metric: value.map(|value| Metric { name: "m".into(), value, budget: 1.0 }),
        related: vec![],
        level: Level::Enforce,
        views: vec![],
    }
}

/// Findings with unique keys and metrics that JSON writes exactly.
fn findings() -> impl Strategy<Value = Vec<Finding>> {
    let one = proptest::option::of(0u32..10_000).prop_map(|v| v.map(|v| f64::from(v) / 4.0));
    proptest::collection::btree_map("[a-z:/._-]{1,12}", one, 0..8)
        .prop_map(|m| m.into_iter().map(|(k, v)| finding(&k, v)).collect())
}

fn json(f: &[Finding]) -> Vec<String> {
    let mut out: Vec<String> = f.iter().map(|f| serde_json::to_string(f).unwrap()).collect();
    out.sort();
    out
}

fn sets(note: &str) -> Vec<(String, String, Vec<String>)> {
    parse(note).into_iter().map(|(t, p, f): Set| (t, p, json(&f))).collect()
}

/// `git notes merge -s cat_sort_uniq`: the lines of both notes, sorted, without repeats.
fn cat_sort_uniq(a: &str, b: &str) -> String {
    let mut lines: Vec<&str> = a.lines().chain(b.lines()).filter(|l| !l.is_empty()).collect();
    lines.sort();
    lines.dedup();
    lines.join("\n") + "\n"
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(64))]

    #[test]
    fn render_then_parse_round_trips(f in findings(), tool in "[0-9.a-z+-]{1,10}", policy in "[0-9a-f]{16}") {
        let note = render("", &tool, &policy, &f);
        prop_assert_eq!(sets(&note), vec![(tool, policy, json(&f))]);
    }

    #[test]
    fn render_is_idempotent_and_sorted(f in findings(), g in findings()) {
        let once = render("", "t1", "p", &f);
        let twice = render(&render(&once, "t2", "p", &g), "t2", "p", &g);
        prop_assert_eq!(&twice, &render(&once, "t2", "p", &g));
        let lines: Vec<&str> = twice.lines().collect();
        prop_assert!(lines.windows(2).all(|w| w[0] < w[1]), "sorted and unique: {lines:?}");
        prop_assert!(twice.ends_with('\n'));
    }

    #[test]
    fn render_replaces_only_its_own_set(f in findings(), g in findings(), h in findings()) {
        let note = render(&render("", "a", "p", &f), "b", "p", &g);
        let note = render(&note, "a", "p", &h);
        let want = vec![("a".into(), "p".into(), json(&h)), ("b".into(), "p".into(), json(&g))];
        prop_assert_eq!(sets(&note), want);
    }

    #[test]
    fn a_set_missing_any_line_is_not_complete(f in findings(), drop in any::<prop::sample::Index>()) {
        let note = render("", "t", "p", &f);
        let lines: Vec<&str> = note.lines().collect();
        let gone = drop.index(lines.len());
        let cut: Vec<&str> = lines.iter().enumerate().filter(|(i, _)| *i != gone).map(|(_, l)| *l).collect();
        prop_assert!(parse(&cut.join("\n")).is_empty(), "dropped line {gone} of {lines:?}");
    }

    #[test]
    fn cat_sort_uniq_merges_keep_every_writers_set(f in findings(), g in findings()) {
        let (a, b) = (render("", "a", "p", &f), render("", "b", "q", &g));
        let merged = cat_sort_uniq(&a, &b);
        prop_assert_eq!(sets(&merged), vec![("a".into(), "p".into(), json(&f)), ("b".into(), "q".into(), json(&g))]);
        prop_assert_eq!(sets(&cat_sort_uniq(&merged, &a)), sets(&merged), "merging again changes nothing");
    }

    #[test]
    fn parse_never_panics_on_any_text(note in "(\\PC{0,40}\n){0,6}") {
        let _ = parse(&note);
    }

    #[test]
    fn policy_id_is_16_hex_digits(text in proptest::collection::vec(any::<u8>(), 0..256)) {
        let id = policy_id(&text);
        prop_assert_eq!(id.len(), 16);
        prop_assert!(id.chars().all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase()));
        prop_assert_eq!(&id, &policy_id(&text));
    }
}

#[test]
fn policy_id_is_fnv1a_64() {
    assert_eq!(policy_id(b""), "cbf29ce484222325");
    assert_eq!(policy_id(b"a"), "af63dc4c8601ec8c");
    assert_ne!(policy_id(b"ab"), policy_id(b"ba"));
}

#[test]
fn lines_of_another_schema_are_skipped() {
    let line = |v, count, finding| {
        serde_json::to_string(&Line { v, tool: "t".into(), policy: "p".into(), count, finding }).unwrap()
    };
    let future = [line(SCHEMA + 1, Some(1), None), line(SCHEMA + 1, None, Some(finding("k", None)))].join("\n");
    assert!(parse(&future).is_empty());
    let empty = line(SCHEMA, Some(0), None);
    assert_eq!(sets(&format!("garbage\n{empty}\n{{}}\n")), vec![("t".into(), "p".into(), vec![])]);
}

#[test]
fn a_set_of_this_build_under_another_policy_is_kept() {
    let first = render("", "1.0", "a", &[]);
    let both = render(&format!("\n{first}\nnot json\n"), "1.0", "b", &[finding("k", None)]);
    assert_eq!(sets(&both).len(), 2);
    assert!(both.contains("not json") && !both.contains("\n\n"), "{both:?}");
}

#[test]
fn a_metric_survives_a_note_exactly() {
    let f = vec![finding("k", Some(1.6240462518325155e-252))];
    assert_eq!(sets(&render("", "t", "p", &f)), vec![("t".into(), "p".into(), json(&f))]);
}
