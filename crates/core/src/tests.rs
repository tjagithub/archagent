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
