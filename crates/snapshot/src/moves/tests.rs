use super::{Text, pair};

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
