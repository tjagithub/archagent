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
fn line_endings_do_not_count() {
    assert!(moves("a\nb\n", "a\r\nb\r\n").is_empty());
}
