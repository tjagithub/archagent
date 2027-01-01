use std::collections::BTreeMap;

use proptest::prelude::*;

use crate::delivery::Extent;
use crate::finding::{Compared, compare};
use crate::inbox::{Mark, Marked, fingerprint, pending};
use crate::runtime::{Resolved, ViewSettings};
use crate::{Finding, Level};

fn finding(module: &str, path: &str, level: Level) -> Finding {
    Finding {
        module: module.into(),
        name: module.into(),
        key: format!("{module}:{path}"),
        path: path.into(),
        line: 1,
        symbol: None,
        message: String::new(),
        fix: None,
        metric: None,
        related: vec![],
        level,
        views: vec![],
    }
}

fn settings(paths: &[&str], raise: &[(&str, Level)]) -> ViewSettings {
    let raise: BTreeMap<_, _> = raise.iter().map(|(m, l)| (m.to_string(), *l)).collect();
    ViewSettings { paths: paths.iter().map(|p| p.to_string()).collect(), raise, ..ViewSettings::default() }
}

#[test]
fn a_child_narrows_paths_and_levels_only_go_up() {
    let outer = ViewSettings { extent: Some(Extent::Touched), ..settings(&["src/**"], &[("layers", Level::Enforce)]) };
    let inner = ViewSettings { budget: Some(5), ..settings(&["src/billing/**"], &[("layers", Level::Observe)]) };
    let r = Resolved::new([("v1", &outer), ("v1.1", &inner)]).unwrap();
    assert!(r.contains("src/billing/a.ts") && !r.contains("src/other/a.ts") && !r.contains("lib/billing/a.ts"));
    assert_eq!((r.extent, r.budget), (Some(Extent::Touched), Some(5)));

    let found = [
        finding("layers", "src/billing/a.ts", Level::Warn),
        finding("signature:shadowing", "src/billing/b.ts", Level::Warn),
        finding("layers", "src/other/c.ts", Level::Warn),
    ];
    let mut compared = compare(&[], &found);
    r.apply(&mut compared);
    let levels: Vec<_> = compared.iter().map(|c| (c.finding.path.as_str(), c.finding.level)).collect();
    assert_eq!(levels, [("src/billing/a.ts", Level::Enforce), ("src/billing/b.ts", Level::Warn)]);
    assert_eq!(compared[0].finding.views, ["v1", "v1.1"]);
}

#[test]
fn a_group_raise_covers_its_members_and_never_lowers() {
    let s = settings(&[], &[("signature", Level::Enforce), ("complexity", Level::Observe)]);
    let r = Resolved::new([("v1", &s)]).unwrap();
    let found = [finding("signature:shadowing", "a.ts", Level::Warn), finding("complexity", "b.ts", Level::Warn)];
    let mut compared = compare(&[], &found);
    r.apply(&mut compared);
    let levels: BTreeMap<_, _> = compared.iter().map(|c| (c.finding.module.as_str(), c.finding.level)).collect();
    assert_eq!(levels, BTreeMap::from([("complexity", Level::Warn), ("signature:shadowing", Level::Enforce)]));
    assert!(compared.iter().all(|c| c.finding.views.len() == usize::from(c.finding.module != "complexity")));
}

#[test]
fn a_sent_finding_waits_until_it_changes() {
    let found = [finding("layers", "a.ts", Level::Warn), finding("layers", "b.ts", Level::Warn)];
    let compared = compare(&[], &found);
    let mut marks = BTreeMap::new();
    marks.insert("layers:a.ts".to_string(), Marked::new(Mark::Delivered, Some(fingerprint(&compared[0])), None));
    marks.insert("layers:b.ts".to_string(), Marked::new(Mark::Acked, None, None));
    assert!(pending(&compared, &marks).0.is_empty(), "sent, and acked before it was sent");

    let raised = compare(&[], &[finding("layers", "a.ts", Level::Enforce)]);
    let (out, changed) = pending(&raised, &marks);
    assert_eq!((out.len(), changed), (1, vec!["layers:a.ts".to_string()]));
}

#[test]
fn a_claim_scope_is_a_layer_or_a_glob() {
    let config =
        crate::config::Config::parse("[[layer]]\nname = \"domain\"\npaths = [\"src/domain/**\"]\n", "t").unwrap();
    let paths = ["src/domain/a.ts", "src/domain/x/b.ts", "src/infra/c.ts"];
    let files = |s| crate::claims::files(s, &config, paths);
    assert_eq!(files("layer:domain").unwrap().len(), 2);
    assert_eq!(files("src/**/c.ts").unwrap().into_iter().collect::<Vec<_>>(), ["src/infra/c.ts"]);
    assert!(files("src/app/**").unwrap().is_empty());
    assert_eq!(files("layer:app").unwrap_err(), "no layer app in archagent.toml");
}

#[test]
fn a_claim_on_a_context_takes_each_file_once() {
    let block = |name: &str, glob: &str| format!("[[context]]\nname = \"{name}\"\npaths = [\"{glob}\"]\n");
    let toml = block("shop", "src/**") + &block("shipping", "src/shipping/**") + &block("planned", "src2/**");
    let config = crate::config::Config::parse(&toml, "t").unwrap();
    let paths = [
        "package.json",
        "tool.ts",
        "src/cart.ts",
        "src/shipping/box.ts",
        "packages/core/package.json",
        "packages/core/a.ts",
    ];
    let files = |s| crate::claims::files(s, &config, paths).map(|f| f.into_iter().collect::<Vec<_>>());
    assert_eq!(files("context:shop").unwrap(), ["src/cart.ts"], "the nested context owns its files");
    assert_eq!(files("context:shipping").unwrap(), ["src/shipping/box.ts"]);
    assert!(files("context:planned").unwrap().is_empty(), "configured, without files yet");
    let core = ["packages/core/a.ts", "packages/core/package.json"];
    assert_eq!(files("context:packages/core").unwrap(), core);
    assert_eq!(files("context:packages/core/").unwrap(), core);
    assert_eq!(files("context:/").unwrap(), ["package.json", "tool.ts"]);
    for unknown in ["context:", "context:packages", "context:billing"] {
        assert!(files(unknown).unwrap_err().starts_with("no context "), "{unknown}");
    }
}

#[test]
fn a_group_round_trips_through_its_lean_json() {
    use crate::delivery::Group;
    use crate::finding::{Compared, Location, Metric, Status};
    let item = |path: &str, level, fix: &str| {
        let mut f = finding("layers", path, level);
        (f.symbol, f.message, f.fix) = (Some("f".into()), "m".into(), Some(fix.into()));
        f.metric = Some(Metric { name: "n".into(), value: 2.0, budget: 1.0 });
        f.related = vec![Location { path: "r.ts".into(), line: 2, note: Some("why".into()) }];
        f.views = vec!["v".into()];
        Compared { status: Status::Worsened, finding: f, before: Some(1.0), accepted: vec!["t".into()] }
    };
    let group = |findings| Group { module: "layers".into(), level: Level::Enforce, status: Status::Worsened, findings };
    let mut same = group(vec![item("a.ts", Level::Enforce, "x"), item("b.ts", Level::Warn, "x")]);
    (same.findings[0].before, same.findings[1].before) = (Some(2.0), None);
    let json = serde_json::to_value(&same).unwrap();
    assert_eq!(json["fix"], "x");
    let items = json["findings"].as_array().unwrap();
    assert!(items.iter().all(|i| ["module", "fix", "finding", "status"].iter().all(|k| i.get(*k).is_none())));
    assert_eq!((items[0].get("before"), &items[1]["before"]), (None, &serde_json::Value::Null));
    assert_eq!((items[0].get("level"), &items[1]["level"]), (None, &serde_json::json!("warn")));
    let back: Group = serde_json::from_value(json).unwrap();
    assert_eq!(back.findings, same.findings);

    let differ = group(vec![item("a.ts", Level::Enforce, "x"), item("b.ts", Level::Enforce, "y")]);
    let json = serde_json::to_value(&differ).unwrap();
    assert!(json.get("fix").is_none() && json["findings"][1]["fix"] == "y");
    assert_eq!(serde_json::from_value::<Group>(json).unwrap().findings, differ.findings);
}

fn level() -> impl Strategy<Value = Level> {
    prop::sample::select(vec![Level::Off, Level::Observe, Level::Warn, Level::Enforce])
}

fn numbered(found: &[(&str, Level)]) -> Vec<Finding> {
    found.iter().enumerate().map(|(i, (m, l))| finding(m, &format!("{i}.ts"), *l)).collect()
}

#[test]
fn findings_go_to_a_view_before_a_session() {
    use crate::inbox::recipient;
    assert_eq!(recipient(Some("v1"), Some("3")).as_deref(), Some("view:v1"));
    assert_eq!((recipient(None, Some("3")).as_deref(), recipient(None, None)), (Some("session:3"), None));
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(128))]

    #[test]
    fn a_raise_never_lowers_and_labels_only_what_it_raised(
        found in prop::collection::vec((prop::sample::select(vec!["layers", "signature:x", "complexity"]), level()), 0..8),
        raise in prop::collection::btree_map(prop::sample::select(vec!["layers", "signature", "complexity"]), level(), 0..3),
    ) {
        let s = ViewSettings { raise: raise.into_iter().map(|(m, l)| (m.to_string(), l)).collect(), ..ViewSettings::default() };
        let mut compared = compare(&[], &numbered(&found));
        let before = compared.clone();
        Resolved::new([("v1", &s)]).unwrap().apply(&mut compared);
        prop_assert_eq!(compared.len(), before.len());
        for (b, a) in before.iter().zip(&compared) {
            prop_assert!(a.finding.level >= b.finding.level);
            prop_assert_eq!(a.finding.views.is_empty(), a.finding.level == b.finding.level);
        }
    }

    #[test]
    fn the_innermost_view_that_sets_a_value_wins(
        chain in prop::collection::vec((prop::option::of(0usize..9), prop::option::of(prop::sample::select(vec![Extent::Change, Extent::Global])), prop::option::of("[a-z]{1,4}")), 1..4),
    ) {
        let settings: Vec<ViewSettings> = chain
            .iter()
            .map(|(budget, extent, base)| ViewSettings { budget: *budget, extent: *extent, base: base.clone(), ..ViewSettings::default() })
            .collect();
        let ids: Vec<String> = (1..=settings.len()).map(|i| format!("v{i}")).collect();
        let r = Resolved::new(ids.iter().map(String::as_str).zip(&settings)).unwrap();
        prop_assert_eq!(r.budget, chain.iter().rev().find_map(|c| c.0));
        prop_assert_eq!(r.extent, chain.iter().rev().find_map(|c| c.1));
        prop_assert_eq!(r.base.clone(), chain.iter().rev().find_map(|c| c.2.clone()));
        prop_assert!(r.contains("any/path.ts"), "no paths means every path");
    }

    #[test]
    fn a_finding_is_pending_until_its_fingerprint_is_marked(
        levels in prop::collection::vec(level(), 0..6),
        mark in prop::sample::select(vec![Mark::Delivered, Mark::Acked, Mark::Deferred]),
    ) {
        let found: Vec<(&str, Level)> = levels.iter().map(|l| ("layers", *l)).collect();
        let compared = compare(&[], &numbered(&found));
        let keys: Vec<String> = compared.iter().map(|c| c.finding.key.clone()).collect();
        prop_assert_eq!(pending(&compared, &BTreeMap::new()), (compared.clone(), vec![]));
        let marked = |print: &dyn Fn(&Compared) -> Option<String>| -> BTreeMap<String, Marked> {
            compared.iter().map(|c| (c.finding.key.clone(), Marked::new(mark, print(c), None))).collect()
        };
        prop_assert!(pending(&compared, &marked(&|c| Some(fingerprint(c)))).0.is_empty());
        prop_assert!(pending(&compared, &marked(&|_| None)).0.is_empty(), "marked before it was sent");
        prop_assert_eq!(pending(&compared, &marked(&|_| Some("stale".into()))), (compared.clone(), keys));
    }
}
