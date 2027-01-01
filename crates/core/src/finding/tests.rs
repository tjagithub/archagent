use std::collections::BTreeSet;

use proptest::prelude::*;

use super::*;

fn f(key: &str, value: Option<f64>) -> Finding {
    Finding {
        module: "m".into(),
        name: "m".into(),
        key: key.into(),
        path: "a.ts".into(),
        line: 1,
        symbol: None,
        message: String::new(),
        fix: None,
        metric: value.map(|value| Metric { name: "x".into(), value, budget: 10.0 }),
        related: vec![],
        level: Level::Enforce,
        views: vec![],
    }
}

#[test]
fn statuses() {
    let original = [f("same", Some(12.0)), f("worse", Some(11.0)), f("better", Some(20.0)), f("gone", None)];
    let changed = [f("same", Some(12.0)), f("worse", Some(14.0)), f("better", Some(12.0)), f("fresh", None)];
    let got: BTreeMap<String, (Status, Option<f64>)> =
        compare(&original, &changed).into_iter().map(|c| (c.finding.key.clone(), (c.status, c.before))).collect();
    assert_eq!(got["same"], (Status::Unchanged, Some(12.0)));
    assert_eq!(got["worse"], (Status::Worsened, Some(11.0)));
    assert_eq!(got["better"], (Status::Improved, Some(20.0)));
    assert_eq!(got["gone"].0, Status::Resolved);
    assert_eq!(got["fresh"], (Status::New, None));
}

fn findings() -> impl Strategy<Value = Vec<Finding>> {
    let by_key = prop::collection::btree_map("[a-e]", prop::option::of(0u8..6), 0..6);
    by_key.prop_map(|m| m.into_iter().map(|(k, v)| f(&k, v.map(f64::from))).collect())
}

/// The metric of the finding with `key`: None when absent, Some(None) when it has no metric.
fn metric(fs: &[Finding], key: &str) -> Option<Option<f64>> {
    fs.iter().find(|f| f.key == key).map(|f| f.metric.as_ref().map(|m| m.value))
}

#[test]
fn level_and_status_names_match_their_json() {
    let levels = [Level::Off, Level::Observe, Level::Warn, Level::Enforce];
    assert!(levels.windows(2).all(|w| w[0] < w[1]), "quietest to strictest");
    for l in levels {
        assert_eq!(serde_json::to_value(l).unwrap(), l.as_str());
        assert_eq!(l.delivers(), l >= Level::Warn);
    }
    for s in [Status::New, Status::Worsened, Status::Unchanged, Status::Improved, Status::Resolved] {
        assert_eq!(serde_json::to_value(s).unwrap(), s.as_str());
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(128))]

    #[test]
    fn compare_with_itself_is_all_unchanged(fs in findings()) {
        let out = compare(&fs, &fs);
        prop_assert_eq!(out.len(), fs.len());
        let same = |c: &Compared| c.status == Status::Unchanged && c.before == c.finding.metric.as_ref().map(|m| m.value);
        prop_assert!(out.iter().all(same));
    }

    #[test]
    fn from_nothing_all_is_new_and_to_nothing_all_is_resolved(fs in findings()) {
        prop_assert!(compare(&[], &fs).iter().all(|c| c.status == Status::New && c.before.is_none()));
        let gone = compare(&fs, &[]);
        prop_assert!(gone.len() == fs.len() && gone.iter().all(|c| c.status == Status::Resolved));
    }

    #[test]
    fn compare_gives_each_key_once_with_its_metric_trend(old in findings(), new in findings()) {
        let out = compare(&old, &new);
        let keys: BTreeSet<&str> = old.iter().chain(&new).map(|f| f.key.as_str()).collect();
        prop_assert_eq!(out.len(), keys.len());
        prop_assert_eq!(out.iter().map(|c| c.finding.key.as_str()).collect::<BTreeSet<_>>(), keys);
        for c in &out {
            let (before, after) = (metric(&old, &c.finding.key), metric(&new, &c.finding.key));
            let want = match (before, after) {
                (None, _) => Status::New,
                (_, None) => Status::Resolved,
                (Some(Some(b)), Some(Some(a))) if a > b => Status::Worsened,
                (Some(Some(b)), Some(Some(a))) if a < b => Status::Improved,
                _ => Status::Unchanged,
            };
            prop_assert_eq!((c.status, c.before), (want, before.flatten()));
        }
    }
}
