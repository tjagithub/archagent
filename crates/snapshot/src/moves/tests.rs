use std::collections::BTreeSet;

use proptest::prelude::*;

use super::{SIMILAR, Text, pair};

#[test]
fn similarity_is_the_shared_share_of_the_larger_text() {
    let a = Text::new("one\ntwo\nsix\nten\n");
    assert_eq!(a.similarity(&Text::new("one\ntwo\nsix\nten\n")), 1.0);
    assert_eq!(a.similarity(&Text::new("one\ntwo\nsix\nnew\n")), 0.75);
    assert_eq!(a.similarity(&Text::new("one\n")), 0.0, "far smaller");
    assert_eq!(Text::new("").similarity(&Text::new("")), 0.0);
}

#[test]
fn the_best_score_wins_then_the_same_name() {
    let scored = vec![
        (1.0, "a/x.ts", "b/y.ts"),
        (1.0, "a/x.ts", "b/x.ts"),
        (0.9, "a/z.ts", "b/x.ts"),
        (0.6, "a/z.ts", "b/y.ts"),
    ];
    let got: Vec<_> = pair(scored).into_iter().collect();
    assert_eq!(got, [("a/x.ts", "b/x.ts"), ("a/z.ts", "b/y.ts")]);
}

fn text() -> impl Strategy<Value = String> {
    let line = prop::sample::select(vec!["a\n", "b\n", "import x;\n", "}\n", "", "long line of text\n", "c"]);
    proptest::collection::vec(line, 0..16).prop_map(|l| l.concat())
}

fn scored() -> impl Strategy<Value = Vec<(f64, String, String)>> {
    let path = || prop::sample::select(vec!["a/x.ts", "a/y.ts", "b/x.ts", "b/y.ts", "c/z.ts"]).prop_map(String::from);
    let score = (0u8..=4).prop_map(|s| 0.5 + f64::from(s) / 8.0);
    proptest::collection::vec((score, path(), path()), 0..12)
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(256))]

    #[test]
    fn similarity_is_symmetric_and_bounded(a in text(), b in text()) {
        let (x, y) = (Text::new(&a), Text::new(&b));
        let s = x.similarity(&y);
        prop_assert_eq!(s, y.similarity(&x));
        prop_assert!((0.0..=1.0).contains(&s), "{s}");
    }

    #[test]
    fn a_text_is_wholly_like_itself(a in text()) {
        let want = if a.is_empty() { 0.0 } else { 1.0 };
        prop_assert_eq!(Text::new(&a).similarity(&Text::new(&a)), want);
    }

    #[test]
    fn texts_of_very_different_size_never_match(a in text(), b in text()) {
        let (small, large) = (a.len().min(b.len()), a.len().max(b.len()));
        if (small as f64) < SIMILAR * large as f64 {
            prop_assert_eq!(Text::new(&a).similarity(&Text::new(&b)), 0.0);
        }
    }

    #[test]
    fn pair_uses_each_path_once_and_only_given_pairs(s in scored()) {
        let given: BTreeSet<(&str, &str)> = s.iter().map(|(_, a, b)| (a.as_str(), b.as_str())).collect();
        let got = pair(s.iter().map(|(x, a, b)| (*x, a.as_str(), b.as_str())).collect());
        let targets: BTreeSet<&str> = got.values().copied().collect();
        prop_assert_eq!(targets.len(), got.len(), "a new path taken twice: {:?}", got);
        prop_assert!(got.iter().all(|(a, b)| given.contains(&(*a, *b))));
    }

    #[test]
    fn pair_is_maximal(s in scored()) {
        let got = pair(s.iter().map(|(x, a, b)| (*x, a.as_str(), b.as_str())).collect());
        let taken: BTreeSet<&str> = got.values().copied().collect();
        for (_, a, b) in &s {
            prop_assert!(got.contains_key(a.as_str()) || taken.contains(b.as_str()), "{a} → {b} left out of {got:?}");
        }
    }

    #[test]
    fn pair_ignores_input_order(mut s in scored(), seed in any::<u64>()) {
        let one = pair(s.iter().map(|(x, a, b)| (*x, a.as_str(), b.as_str())).collect());
        let one: Vec<(String, String)> = one.into_iter().map(|(a, b)| (a.into(), b.into())).collect();
        let n = s.len().max(1);
        s.rotate_left((seed as usize) % n);
        s.reverse();
        let two = pair(s.iter().map(|(x, a, b)| (*x, a.as_str(), b.as_str())).collect());
        let two: Vec<(String, String)> = two.into_iter().map(|(a, b)| (a.into(), b.into())).collect();
        prop_assert_eq!(one, two);
    }
}
