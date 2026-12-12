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
