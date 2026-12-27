use proptest::prelude::*;

use super::*;

fn text() -> impl Strategy<Value = String> {
    prop::collection::vec("[ab]?", 0..12).prop_map(|l| l.join("\n"))
}

proptest! {
    #[test]
    fn applying_the_moves_gives_the_new_text(old in text(), new in text()) {
        let (a, b): (Vec<&str>, Vec<&str>) = (old.split('\n').collect(), new.split('\n').collect());
        let mut out = a.clone();
        for m in moves(&old, &new).iter().rev() {
            let range = m.old.first as usize - 1..m.old.last as usize;
            out.splice(range, b[m.new.first as usize - 1..m.new.last as usize].iter().copied());
        }
        prop_assert_eq!(out, b);
    }
}

#[test]
fn each_block_is_a_change_of_its_own() {
    let at = |first, last| Change { first, last };
    assert_eq!(changes("a\nb\nc", "a\nb\nc"), []);
    assert_eq!(changes("a\nb\nc\nd", "A\nb\nc\nD"), [at(1, 1), at(4, 4)]);
    assert_eq!(changes("a\nb\nc", "a\nb\nx\nc"), [at(3, 2)], "an insertion is the place before a line");
    assert_eq!(changes("f {\n}\nz", "f {\n}\ng {\n}\nz"), [at(3, 2)], "after f, not inside it");
}

#[test]
fn line_endings_do_not_count() {
    assert!(moves("a\nb\n", "a\r\nb\r\n").is_empty());
}
