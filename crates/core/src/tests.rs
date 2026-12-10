use std::collections::BTreeMap;

use crate::delivery::Extent;
use crate::finding::compare;
use crate::inbox::{Mark, Marked, fingerprint, pending};
use crate::runtime::{Resolved, ViewSettings};
use crate::{Finding, Level};

fn finding(module: &str, path: &str, level: Level) -> Finding {
    Finding {
        module: module.into(),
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
