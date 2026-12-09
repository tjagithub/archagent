use std::collections::BTreeMap;

use crate::delivery::Extent;
use crate::finding::compare;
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
