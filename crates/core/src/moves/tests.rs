use proptest::prelude::*;

use super::{Groups, Moves, follow};
use crate::finding::{Location, Metric, compare};
use crate::{Finding, Level, Status};

fn finding(key: &str, path: &str, message: &str) -> Finding {
    Finding {
        module: key.split(':').next().unwrap().into(),
        name: String::new(),
        key: key.into(),
        path: path.into(),
        line: 1,
        symbol: None,
        message: message.into(),
        fix: None,
        metric: None,
        related: vec![],
        level: Level::Enforce,
        views: vec![],
    }
}

fn complex(path: &str, value: f64, budget: f64, level: Level) -> Finding {
    let metric = Some(Metric { name: "cognitive".into(), value, budget });
    Finding { metric, level, symbol: Some("f".into()), ..finding(&format!("complexity:{path}:f#1"), path, "") }
}

fn cycle(key: &str, files: [&str; 2]) -> Finding {
    let related = vec![Location { path: files[1].into(), line: 1, note: None }];
    Finding { related, ..finding(key, files[0], "") }
}

/// The statuses after `old` became `new` while the files of `moves` moved.
fn statuses(old: Finding, new: Finding, moves: &[(&str, &str)]) -> Vec<Status> {
    let moves: Moves = moves.iter().map(|(a, b)| (a.to_string(), b.to_string())).collect();
    let mut original = [old];
    let changed = [new];
    follow(&mut original, &changed, &moves, &Groups::new());
    compare(&original, &changed).into_iter().map(|c| c.status).collect()
}

const AB: &[(&str, &str)] = &[("a.ts", "lib/b.ts")];
const NEW: [Status; 2] = [Status::New, Status::Resolved];

#[test]
fn a_moved_metric_keeps_its_history() {
    let old = || complex("a.ts", 18.0, 15.0, Level::Enforce);
    let new = |value| complex("lib/b.ts", value, 15.0, Level::Enforce);
    assert_eq!(statuses(old(), new(18.0), AB), [Status::Unchanged]);
    assert_eq!(statuses(old(), new(20.0), AB), [Status::Worsened]);
    assert_eq!(statuses(old(), new(18.0), &[]), NEW);
}

#[test]
fn a_move_to_a_stricter_place_is_new() {
    let old = || complex("a.ts", 18.0, 15.0, Level::Warn);
    assert_eq!(statuses(old(), complex("lib/b.ts", 18.0, 15.0, Level::Enforce), AB), NEW);
    assert_eq!(statuses(old(), complex("lib/b.ts", 18.0, 10.0, Level::Warn), AB), NEW);
}

#[test]
fn a_layer_break_carries_over_only_between_the_same_layers() {
    let old = || finding("layers:a.ts:db.ts", "a.ts", "a.ts (app) imports db.ts (infra). Layer app");
    let new = |layer| {
        let message = format!("lib/b.ts ({layer}) imports db.ts (infra). Layer {layer}");
        finding("layers:lib/b.ts:db.ts", "lib/b.ts", &message)
    };
    assert_eq!(statuses(old(), new("app"), AB), [Status::Unchanged]);
    assert_eq!(statuses(old(), new("domain"), AB), NEW);
}

#[test]
fn a_cycle_follows_its_files_to_another_directory() {
    let moves = [("x/a.ts", "y/a.ts"), ("x/b.ts", "y/b.ts")];
    let old = || cycle("cycles:x", ["x/a.ts", "x/b.ts"]);
    assert_eq!(statuses(old(), cycle("cycles:y", ["y/a.ts", "y/b.ts"]), &moves), [Status::Unchanged]);
    assert_eq!(statuses(old(), cycle("cycles:y", ["y/a.ts", "y/c.ts"]), &moves), NEW);
}

#[test]
fn a_cycle_that_spreads_to_another_directory_keeps_its_history() {
    let sized = |value, f| Finding { metric: Some(Metric { name: "files".into(), value, budget: 1.0 }), ..f };
    let status = |members: &[&str], module: &str| {
        let key = format!("{module}:.");
        let mut original = [sized(2.0, cycle("cycles:x", ["x/a.ts", "x/b.ts"]))];
        let changed = [sized(3.0, cycle(&key, ["w/c.ts", "x/a.ts"]))];
        let groups = Groups::from([(key, members.iter().map(|m| m.to_string()).collect())]);
        follow(&mut original, &changed, &Moves::new(), &groups);
        compare(&original, &changed).into_iter().map(|c| c.status).collect::<Vec<_>>()
    };
    assert_eq!(status(&["w/c.ts", "x/a.ts", "x/b.ts"], "cycles"), [Status::Worsened]);
    assert_eq!(status(&["w/c.ts", "w/d.ts", "x/a.ts"], "cycles"), NEW, "one shared file is not the same cycle");
    assert_eq!(status(&["w/c.ts", "x/a.ts", "x/b.ts"], "type-cycles").len(), 2);
}

#[test]
fn an_overlap_survives_a_move_that_swaps_its_sides() {
    let pair = |key: &str, path: &str, other: &str| Finding { symbol: Some("X".into()), ..cycle(key, [path, other]) };
    let old = pair("sig:b.ts:X:a.ts:X", "b.ts", "a.ts");
    let new = pair("sig:c.ts:X:b.ts:X", "c.ts", "b.ts");
    assert_eq!(statuses(old, new, &[("a.ts", "c.ts")]), [Status::Unchanged]);
}

const FILES: [&str; 5] = ["a.ts", "b.ts", "c.ts", "d.ts", "e.ts"];

/// A layer break in `path`, keyed and worded as the layers rule does.
fn break_in(path: &str) -> Finding {
    finding(&format!("layers:{path}:db.ts"), path, &format!("{path} (app) imports db.ts (infra). Layer app"))
}

fn key() -> impl Strategy<Value = String> {
    let file = || prop::sample::select(FILES.to_vec());
    (file(), file()).prop_map(|(a, b)| format!("layers:{a}:{b}"))
}

fn moves() -> impl Strategy<Value = Moves> {
    let to = prop::sample::select(vec!["lib/a.ts", "b.ts", "x.ts"]).prop_map(String::from);
    prop::collection::btree_map(prop::sample::select(FILES.to_vec()).prop_map(String::from), to, 0..3)
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(128))]

    #[test]
    fn findings_that_only_moved_stay_unchanged(picked in prop::sample::subsequence(FILES.to_vec(), 0..=5), moved in prop::collection::vec(any::<bool>(), 5)) {
        let moves: Moves =
            picked.iter().zip(&moved).filter(|(_, m)| **m).map(|(p, _)| (p.to_string(), format!("lib/{p}"))).collect();
        let mut original: Vec<Finding> = picked.iter().map(|p| break_in(p)).collect();
        let changed: Vec<Finding> = picked.iter().map(|p| break_in(moves.get(*p).map_or(p, String::as_str))).collect();
        follow(&mut original, &changed, &moves, &Groups::new());
        prop_assert!(compare(&original, &changed).iter().all(|c| c.status == Status::Unchanged));
    }

    #[test]
    fn follow_keeps_keys_unique_and_takes_only_unmatched_new_keys(
        old in prop::collection::btree_set(key(), 0..5),
        new in prop::collection::btree_set(key(), 0..5),
        moves in moves(),
    ) {
        let at = |k: &String| k.split(':').nth(1).unwrap().to_string();
        let mut original: Vec<Finding> = old.iter().map(|k| finding(k, &at(k), "")).collect();
        let changed: Vec<Finding> = new.iter().map(|k| finding(k, &at(k), "")).collect();
        follow(&mut original, &changed, &moves, &Groups::new());
        let after: Vec<&String> = original.iter().map(|f| &f.key).collect();
        prop_assert_eq!(after.iter().collect::<std::collections::BTreeSet<_>>().len(), after.len());
        for (before, now) in old.iter().zip(&after) {
            let kept = new.contains(before) || moves.is_empty();
            prop_assert!(*now == before || (!kept && new.contains(*now) && !old.contains(*now)), "{} -> {}", before, now);
        }
    }
}
