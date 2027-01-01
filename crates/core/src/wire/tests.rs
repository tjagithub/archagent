use proptest::prelude::*;
use serde_json::Value;

use crate::delivery::Group;
use crate::finding::{Compared, Finding, Location, Metric, Status};
use crate::level::Level;

fn level() -> impl Strategy<Value = Level> {
    prop::sample::select(vec![Level::Off, Level::Observe, Level::Warn, Level::Enforce])
}

fn status() -> impl Strategy<Value = Status> {
    prop::sample::select(vec![Status::New, Status::Worsened, Status::Unchanged, Status::Improved, Status::Resolved])
}

/// Halves from 0 to 9.5: exact in JSON, and often equal to each other.
fn half() -> impl Strategy<Value = f64> {
    (0u8..20).prop_map(|v| f64::from(v) / 2.0)
}

fn item(module: &'static str) -> impl Strategy<Value = Compared> {
    let fix = prop::option::of(prop::sample::select(vec!["x", "y"]));
    let metric = prop::option::of(half().prop_map(|value| Metric { name: "cognitive".into(), value, budget: 4.0 }));
    let related = prop::collection::vec(("[a-z]{1,3}", 1u32..9, prop::option::of("[a-z ]{0,5}")), 0..3);
    let tags = || prop::collection::vec("[a-z]{1,4}", 0..3);
    let name = prop::sample::select(vec![module, "", "forbidden-packages"]);
    let place = ("[a-z]{1,3}\\.ts", 1u32..99, prop::option::of("[A-Za-z.]{1,6}"), "[a-z ]{0,8}", name);
    let rest = (fix, metric, related, level(), tags(), status(), prop::option::of(half()), tags());
    (place, rest).prop_map(move |((path, line, symbol, message, name), rest)| {
        let (fix, metric, related, level, views, status, before, accepted) = rest;
        let related = related.into_iter().map(|(path, line, note)| Location { path, line, note }).collect();
        let (key, fix) = (format!("{module}:{path}"), fix.map(String::from));
        let (module, name) = (module.into(), name.into());
        let finding = Finding { module, name, key, path, line, symbol, message, fix, metric, related, level, views };
        Compared { status, finding, before, accepted }
    })
}

fn group() -> impl Strategy<Value = Group> {
    let head = (prop::sample::select(vec!["layers", "signature:x"]), level(), status());
    head.prop_flat_map(|(module, level, status)| {
        let findings = prop::collection::vec(item(module), 0..4);
        findings.prop_map(move |findings| Group { module: module.into(), level, status, findings })
    })
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(128))]

    #[test]
    fn a_group_round_trips_through_its_json(group in group()) {
        let value = serde_json::to_value(&group).unwrap();
        let back: Group = serde_json::from_value(value.clone()).unwrap();
        prop_assert_eq!((&back.module, back.level, back.status), (&group.module, group.level, group.status));
        prop_assert_eq!(&back.findings, &group.findings);
        let text: Group = serde_json::from_str(&value.to_string()).unwrap();
        prop_assert_eq!(text.findings, group.findings);
    }

    #[test]
    fn an_item_leaves_out_what_its_group_says(group in group()) {
        let value = serde_json::to_value(&group).unwrap();
        let fixes: Vec<Option<String>> = group.findings.iter().map(|c| c.finding.fix.clone()).collect();
        let shared = fixes.first().cloned().flatten().filter(|f| fixes.iter().all(|x| x.as_ref() == Some(f)));
        prop_assert_eq!(value.get("fix").and_then(Value::as_str), shared.as_deref());
        let items = value["findings"].as_array().unwrap();
        prop_assert_eq!(items.len(), group.findings.len());
        for (item, c) in items.iter().zip(&group.findings) {
            prop_assert!(item.get("module").is_none() && item.get("finding").is_none());
            prop_assert_eq!(item.get("name").is_some(), c.finding.name != group.module);
            prop_assert_eq!(item.get("status").is_some(), c.status != group.status);
            prop_assert_eq!(item.get("level").is_some(), c.finding.level != group.level);
            prop_assert_eq!(item.get("fix").is_some(), shared.is_none() && c.finding.fix.is_some());
            prop_assert_eq!(item.get("before").is_none(), c.before == c.finding.metric.as_ref().map(|m| m.value));
        }
    }
}
