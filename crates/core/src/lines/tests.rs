use proptest::prelude::*;

use super::*;

fn span(first: u32, last: u32) -> Change {
    Change { first, last }
}

fn moved(old: (u32, u32), new: (u32, u32)) -> Move {
    Move { old: span(old.0, old.1), new: span(new.0, new.1) }
}

#[test]
fn a_scope_names_a_path_and_an_ordered_range() {
    assert_eq!(scope("lines:a:b.md:3-7"), Some(("a:b.md", span(3, 7))));
    assert_eq!(scope(&claim("x.md", span(5, 4))), Some(("x.md", span(5, 4))));
    for bad in ["lines:x.md", "lines:x.md:3", "lines::1-2", "lines:x.md:0-2", "lines:x.md:5-3", "symbol:x.md:1-2"] {
        assert_eq!(scope(bad), None, "{bad}");
    }
}

#[test]
fn a_span_follows_its_lines() {
    let held = span(4, 6);
    let at = |m: Move| forward(held, &[m]);
    assert_eq!(at(moved((1, 0), (1, 2))), span(6, 8), "lines added above");
    assert_eq!(at(moved((4, 3), (4, 4))), span(5, 7), "inserted before it");
    assert_eq!(at(moved((7, 6), (7, 8))), held, "inserted after it");
    assert_eq!(at(moved((5, 4), (5, 6))), span(4, 8), "inserted inside");
    assert_eq!(at(moved((6, 8), (6, 6))), span(4, 6), "a change over its end");
    assert_eq!(at(moved((2, 4), (2, 2))), span(2, 4), "a change over its start");
    assert_eq!(at(moved((4, 6), (4, 3))), span(4, 3), "deleted");
}

#[test]
fn an_empty_span_takes_what_is_put_at_its_place() {
    let point = span(4, 3);
    let at = |m: Move| forward(point, &[m]);
    assert_eq!(at(moved((4, 3), (4, 9))), span(4, 9));
    assert_eq!(at(moved((1, 1), (1, 3))), span(6, 5));
    assert_eq!(at(moved((4, 5), (4, 4))), point, "the lines after it changed");
    assert_eq!(at(moved((2, 3), (2, 2))), span(3, 2), "the lines before it changed");
    assert!(hits(point, point) && !hits(span(3, 5), point) && !overlap(span(4, 4), point));
    assert!(overlap(span(3, 5), point) == hits(point, span(3, 5)));
}

/// Moves that lie apart, in order, as a line diff gives them.
fn moves() -> impl Strategy<Value = Vec<Move>> {
    prop::collection::vec((1u32..5, 0u32..4, 0u32..4), 0..4).prop_map(|steps| {
        let (mut old, mut new) = (1, 1);
        let mut out = Vec::new();
        for (kept, gone, added) in steps {
            let (a, b) = (old + kept, new + kept);
            if gone + added > 0 {
                out.push(Move { old: span(a, a + gone - 1), new: span(b, b + added - 1) });
            }
            (old, new) = (a + gone, b + added);
        }
        out
    })
}

proptest! {
    #[test]
    fn a_line_no_move_touches_goes_there_and_back(line in 1u32..30, moves in moves()) {
        let one = span(line, line);
        prop_assume!(!moves.iter().any(|m| m.old.first <= line && line <= m.old.last));
        let there = forward(one, &moves);
        prop_assert_eq!(there.first, there.last);
        prop_assert_eq!(back(there, &moves), one);
    }

    #[test]
    fn a_mapped_span_stays_ordered(first in 1u32..30, len in 0u32..6, moves in moves()) {
        let out = forward(span(first, first + len - 1), &moves);
        prop_assert!(out.first >= 1 && out.last + 1 >= out.first, "{:?}", out);
    }
}
