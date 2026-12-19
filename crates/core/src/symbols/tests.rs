use std::collections::BTreeSet;

use proptest::prelude::*;

use super::*;

fn sym(name: &str, line: u32, end: u32) -> Symbol {
    Symbol { name: name.into(), line, end }
}

#[test]
fn scopes_parse() {
    assert_eq!(scope("symbol:src/a.ts#A.run"), Some(("src/a.ts", "A.run")));
    assert_eq!(scope("symbol:#x"), None);
    assert_eq!(scope("context:x"), None);
}

#[test]
fn change_is_the_region_between_shared_lines() {
    assert_eq!(change("a\nb\nc", "a\nb\nc"), None);
    assert_eq!(change("a\nb\nc", "a\nB\nc"), Some(Change { first: 2, last: 2 }));
    // Inserting a line before `c`.
    assert_eq!(change("a\nb\nc", "a\nb\nx\nc"), Some(Change { first: 3, last: 2 }));
    assert_eq!(change("a\nb\nc", "a\nc"), Some(Change { first: 2, last: 2 }));
}

#[test]
fn an_insertion_hits_inside_a_span_only() {
    let at = |first| Change { first, last: first - 1 };
    assert!(at(3).hits((2, 4)));
    assert!(!at(2).hits((2, 4)), "before the first line");
    assert!(!at(5).hits((2, 4)), "after the last line");
    assert!(Change { first: 4, last: 6 }.hits((2, 4)));
    assert!(!Change { first: 5, last: 6 }.hits((2, 4)));
}

#[test]
fn a_type_covers_its_members_and_touched_keeps_the_innermost() {
    let s = [sym("A", 1, 10), sym("A.run", 2, 4), sym("A.stop", 6, 8), sym("b", 12, 14)];
    assert_eq!(spans(&s, "A").len(), 3);
    assert_eq!(spans(&s, "A.r"), vec![]);
    assert_eq!(touched(&s, Change { first: 3, last: 3 }), vec!["A.run"]);
    assert_eq!(touched(&s, Change { first: 5, last: 5 }), vec!["A"]);
    assert!(overlap(&s, "A", "A.stop"));
    assert!(!overlap(&s, "A.run", "A.stop"));
    assert_eq!(created(&s[..2], &s), vec!["A.stop", "b"]);
}

#[test]
fn an_edit_claims_the_members_it_changes_or_adds() {
    let old = [sym("A", 1, 10), sym("A.run", 2, 4), sym("A.stop", 6, 8)];
    let added = [sym("A", 1, 14), sym("A.run", 2, 4), sym("A.stop", 6, 8), sym("A.go", 10, 12)];
    assert_eq!(to_claim(&old, &added, Change { first: 10, last: 9 }), ["A.go"], "not A, which holds the others");
    assert_eq!(to_claim(&old, &added, Change { first: 9, last: 9 }), ["A", "A.go"], "a line of A changed too");
    assert_eq!(to_claim(&old, &old, Change { first: 3, last: 7 }), ["A.run", "A.stop"]);
    assert_eq!(to_claim(&[], &old, Change { first: 1, last: 0 }), ["A"], "a new type covers its members");
}

#[test]
fn a_line_names_a_symbol_by_whole_words() {
    for (line, name, expected) in [
        ("let p = plan(1);", "plan", true),
        ("let p = replan(1) + plan2;", "plan", false),
        ("$plan + plan_", "plan", false),
        ("replan(); plan();", "plan", true),
        ("p.stop();", "Plan.stop", true),
        ("Plan::stop(p)", "Plan.stop", true),
        ("stop();", "Plan.stop", false),
        ("p.stopped()", "Plan.stop", false),
        ("new Plan()", "Plan.constructor", true),
        ("new Other()", "Plan.constructor", false),
        ("é.plan", "plan", true),
    ] {
        assert_eq!(named(line, name), expected, "{name} in {line}");
    }
}

#[test]
fn a_claim_on_a_path_with_a_hash_round_trips() {
    assert_eq!(scope(&claim("docs/#1.ts", "f")), Some(("docs/#1.ts", "f")));
}

const NAMES: [&str; 7] = ["A", "A.run", "A.stop", "Ab", "B", "B.x", "c"];

fn text() -> impl Strategy<Value = String> {
    prop::collection::vec(prop::sample::select(vec!["a", "b", "c", ""]), 0..8).prop_map(|l| l.join("\n"))
}

fn name() -> impl Strategy<Value = &'static str> {
    prop::sample::select(NAMES.to_vec())
}

fn symbols() -> impl Strategy<Value = Vec<Symbol>> {
    let one = (name(), 1u32..20, 0u32..6).prop_map(|(n, line, len)| sym(n, line, line + len));
    prop::collection::vec(one, 0..6)
}

fn member_of(name: &str, of: &str) -> bool {
    name.strip_prefix(of).is_some_and(|rest| rest.starts_with('.'))
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(256))]

    #[test]
    fn change_is_none_exactly_when_the_texts_are_equal(old in text(), new in text()) {
        prop_assert_eq!(change(&old, &new).is_none(), old == new);
    }

    #[test]
    fn change_keeps_the_longest_shared_head_and_tail(old in text(), new in text()) {
        let Some(Change { first, last }) = change(&old, &new) else { return Ok(()) };
        let (a, b): (Vec<&str>, Vec<&str>) = (old.split('\n').collect(), new.split('\n').collect());
        let (head, tail, short) = (first as usize - 1, a.len() - last as usize, a.len().min(b.len()));
        prop_assert!(head + tail <= short);
        prop_assert_eq!(&a[..head], &b[..head]);
        prop_assert_eq!(&a[a.len() - tail..], &b[b.len() - tail..]);
        prop_assert!(head == short || a[head] != b[head], "the head is as long as it can be");
        prop_assert!(head + tail == short || a[a.len() - tail - 1] != b[b.len() - tail - 1], "so is the tail");
    }

    #[test]
    fn change_starts_at_the_same_line_both_ways(old in text(), new in text()) {
        prop_assert_eq!(change(&old, &new).map(|c| c.first), change(&new, &old).map(|c| c.first));
    }

    #[test]
    fn a_replacement_hits_the_spans_it_shares_a_line_with(first in 1u32..12, len in 0u32..4, line in 1u32..12, size in 0u32..4) {
        let (c, end) = (Change { first, last: first + len }, line + size);
        prop_assert_eq!(c.hits((line, end)), (first..=first + len).any(|l| (line..=end).contains(&l)));
    }

    #[test]
    fn an_insertion_hits_a_span_only_between_two_of_its_lines(first in 1u32..12, line in 1u32..12, size in 0u32..4) {
        let span = line..=line + size;
        let between = span.contains(&(first - 1)) && span.contains(&first);
        prop_assert_eq!(Change { first, last: first - 1 }.hits((line, line + size)), between);
    }

    #[test]
    fn touched_is_the_sorted_innermost_hit_symbols(s in symbols(), first in 1u32..25, len in 0u32..5) {
        let c = Change { first, last: first + len - 1 };
        let hit: BTreeSet<&str> = s.iter().filter(|x| c.hits((x.line, x.end))).map(|x| x.name.as_str()).collect();
        let got = touched(&s, c);
        prop_assert!(got.windows(2).all(|w| w[0] < w[1]));
        prop_assert!(got.iter().all(|n| hit.contains(n.as_str())));
        for name in &hit {
            let innermost = !hit.iter().any(|h| member_of(h, name));
            prop_assert_eq!(got.iter().any(|g| g == name), innermost, "{}", name);
        }
    }

    #[test]
    fn created_is_the_sorted_names_old_lacks(old in symbols(), new in symbols()) {
        let names = |s: &[Symbol]| s.iter().map(|x| x.name.clone()).collect::<BTreeSet<_>>();
        let want: Vec<String> = names(&new).difference(&names(&old)).cloned().collect();
        prop_assert_eq!(created(&old, &new), want);
        prop_assert!(created(&new, &new).is_empty());
    }

    #[test]
    fn an_edit_claims_only_what_it_touched_or_created_and_misses_no_created_name(
        old in symbols(), new in symbols(), first in 1u32..25, len in 0u32..5,
    ) {
        let c = Change { first, last: first + len - 1 };
        let (hit, made, got) = (touched(&old, c), created(&old, &new), to_claim(&old, &new, c));
        prop_assert!(got.windows(2).all(|w| w[0] < w[1]));
        prop_assert!(got.iter().all(|n| hit.contains(n) || made.contains(n)));
        prop_assert!(made.iter().all(|m| got.iter().any(|g| within(m, g))), "{:?} lacks one of {:?}", got, made);
        if len > 0 {
            prop_assert!(hit.iter().all(|h| got.contains(h)), "a replaced line counts for what holds it");
        }
    }

    #[test]
    fn overlap_is_symmetric_and_a_present_name_overlaps_itself(s in symbols(), a in name(), b in name()) {
        prop_assert_eq!(overlap(&s, a, b), overlap(&s, b, a));
        prop_assert_eq!(overlap(&s, a, a), !spans(&s, a).is_empty());
    }

    #[test]
    fn a_name_spans_every_member_below_it(s in symbols()) {
        for x in &s {
            let mut owners = x.name.match_indices('.').map(|(i, _)| &x.name[..i]).chain([x.name.as_str()]);
            prop_assert!(owners.all(|o| spans(&s, o).contains(&(x.line, x.end))), "{}", x.name);
        }
    }

    #[test]
    fn a_symbol_claim_round_trips_through_its_scope(path in "[a-z/._#-]{1,12}", name in "[A-Za-z_.]{1,8}") {
        let text = claim(&path, &name);
        prop_assert_eq!(scope(&text), Some((path.as_str(), name.as_str())));
    }

    #[test]
    fn scope_finds_only_non_empty_parts_it_can_rebuild(text in "(symbol:)?[a-z#:/]{0,10}") {
        if let Some((path, name)) = scope(&text) {
            prop_assert!(!path.is_empty() && !name.is_empty() && !name.contains('#'));
            prop_assert_eq!(claim(path, name), text);
        }
    }

    #[test]
    fn a_name_is_found_between_any_separators(name in "[a-z]{1,6}", head in "([a-z]{0,4}[ (.,])?", tail in "([ ).,][a-z]{0,4})?") {
        let (alone, joined) = (format!("{head}{name}{tail}"), format!("{head}_{name}_{tail}"));
        prop_assert!(named(&alone, &name));
        prop_assert!(!named(&joined, &name) || head.contains(&name) || tail.contains(&name));
    }

    #[test]
    fn named_never_panics(line in "\\PC{0,30}", name in "\\PC{0,6}") {
        named(&line, &name);
    }
}
