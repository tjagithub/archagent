use proptest::prelude::*;

use super::*;
use crate::finding::Finding;

fn c(module: &str, path: &str, status: Status, level: Level) -> Compared {
    let finding = Finding {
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
    };
    Compared { status, finding, before: None, accepted: vec![] }
}

fn sample() -> Vec<Compared> {
    vec![
        c("complexity", "a.ts", Status::Unchanged, Level::Warn),
        c("complexity", "b.ts", Status::Unchanged, Level::Warn),
        c("signature:x", "a.ts", Status::New, Level::Warn),
        c("layers", "a.ts", Status::New, Level::Enforce),
        c("layers", "c.ts", Status::Resolved, Level::Enforce),
        c("quiet", "a.ts", Status::New, Level::Observe),
    ]
}

fn modules(sel: &Selection) -> Vec<(&str, Status, usize)> {
    sel.groups.iter().map(|g| (g.module.as_str(), g.status, g.findings.len())).collect()
}

#[test]
fn extents() {
    let touched = BTreeSet::from(["a.ts".to_string()]);
    let change = select(&sample(), Extent::Change, &touched, 0, 1);
    assert_eq!(modules(&change), vec![("layers", Status::New, 1), ("signature:x", Status::New, 1)]);
    assert!(change.fails);
    assert_eq!(change.summary, Summary { new: 2, worsened: 0, unchanged: 2, improved: 0, resolved: 1, accepted: 0 });

    let t = select(&sample(), Extent::Touched, &touched, 0, 1);
    assert_eq!(modules(&t)[2], ("complexity", Status::Unchanged, 1));
    let g = select(&sample(), Extent::Global, &touched, 0, 1);
    assert_eq!(modules(&g)[2], ("complexity", Status::Unchanged, 2));
}

#[test]
fn pages_by_budget() {
    let all = select(&sample(), Extent::Global, &BTreeSet::new(), 0, 1);
    assert_eq!(all.groups.len(), 3);
    let p1 = select(&sample(), Extent::Global, &BTreeSet::new(), 2, 1);
    assert_eq!((p1.groups.len(), p1.remaining), (2, 1));
    let p2 = select(&sample(), Extent::Global, &BTreeSet::new(), 2, 2);
    assert_eq!((modules(&p2), p2.remaining), (vec![("complexity", Status::Unchanged, 2)], 0));
}

fn compared() -> impl Strategy<Value = Compared> {
    let status = prop::sample::select(vec![
        Status::New,
        Status::Worsened,
        Status::Unchanged,
        Status::Improved,
        Status::Resolved,
    ]);
    let level = prop::sample::select(vec![Level::Off, Level::Observe, Level::Warn, Level::Enforce]);
    let place =
        (prop::sample::select(vec!["a", "b", "c"]), prop::sample::select(vec!["x.ts", "y.ts", "z.ts"]), 1u32..4);
    (place, status, level, any::<bool>()).prop_map(|((module, path, line), status, level, accepted)| {
        let mut out = c(module, path, status, level);
        out.finding.line = line;
        if accepted {
            out.accepted = vec!["trailer".into()];
        }
        out
    })
}

fn every() -> impl Strategy<Value = Vec<Compared>> {
    prop::collection::vec(compared(), 0..16)
}

type Shape = Vec<(String, Status, Vec<(String, u32)>)>;

fn shape(groups: &[Group]) -> Shape {
    let at = |g: &Group| g.findings.iter().map(|c| (c.finding.path.clone(), c.finding.line)).collect();
    groups.iter().map(|g| (g.module.clone(), g.status, at(g))).collect()
}

fn count(sel: &Selection) -> usize {
    sel.groups.iter().map(|g| g.findings.len()).sum()
}

#[test]
#[ignore = "bug: (page - 1) * budget overflows, a panic in debug and a wrap to an early page in release"]
fn select_takes_any_page() {
    let sel = select(&sample(), Extent::Global, &BTreeSet::new(), 2, usize::MAX);
    assert_eq!((sel.groups.len(), sel.remaining), (0, 0));
}

fn paths(list: &[&str]) -> BTreeSet<String> {
    list.iter().map(|p| p.to_string()).collect()
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(128))]

    #[test]
    fn the_summary_counts_each_delivered_finding_once(all in every()) {
        let s = select(&all, Extent::Global, &BTreeSet::new(), 0, 1).summary;
        let delivered: Vec<&Compared> = all.iter().filter(|c| c.finding.level.delivers()).collect();
        prop_assert_eq!(s.new + s.worsened + s.unchanged + s.improved + s.resolved, delivered.len());
        prop_assert_eq!(s.accepted, delivered.iter().filter(|c| !c.accepted.is_empty()).count());
    }

    #[test]
    fn pages_split_the_unpaged_groups(all in every(), budget in 1usize..5) {
        let touched = paths(&["x.ts"]);
        let whole = select(&all, Extent::Touched, &touched, 0, 1);
        let mut paged = Vec::new();
        for page in 1..=whole.groups.len() / budget + 1 {
            let sel = select(&all, Extent::Touched, &touched, budget, page);
            prop_assert_eq!((sel.page, sel.remaining), (page, whole.groups.len().saturating_sub(page * budget)));
            paged.extend(sel.groups);
        }
        prop_assert_eq!(shape(&paged), shape(&whole.groups));
        let (zero, one) = (select(&all, Extent::Touched, &touched, budget, 0), select(&all, Extent::Touched, &touched, budget, 1));
        prop_assert_eq!((shape(&zero.groups), zero.page), (shape(&one.groups), 1));
    }

    #[test]
    fn groups_are_ranked_and_hold_one_module_and_status(all in every()) {
        let groups = select(&all, Extent::Global, &BTreeSet::new(), 0, 1).groups;
        let rank = |g: &Group| (std::cmp::Reverse(g.level), g.status, g.findings[0].finding.path.clone());
        prop_assert!(groups.windows(2).all(|w| rank(&w[0]) <= rank(&w[1])));
        let mut keys = BTreeSet::new();
        for g in &groups {
            prop_assert!(keys.insert((g.module.clone(), g.status)), "one group per module and status");
            prop_assert!(g.findings.iter().all(|c| c.finding.module == g.module && c.status == g.status));
            prop_assert_eq!(Some(g.level), g.findings.iter().map(|c| c.finding.level).max());
            let at: Vec<_> = g.findings.iter().map(|c| (&c.finding.path, c.finding.line)).collect();
            prop_assert!(at.windows(2).all(|w| w[0] <= w[1]));
        }
    }

    #[test]
    fn a_wider_extent_shows_more_and_none_shows_resolved(all in every()) {
        let every = paths(&["x.ts", "y.ts", "z.ts"]);
        let change = select(&all, Extent::Change, &every, 0, 1);
        let touched = select(&all, Extent::Touched, &paths(&["x.ts"]), 0, 1);
        let global = select(&all, Extent::Global, &BTreeSet::new(), 0, 1);
        prop_assert!(count(&change) <= count(&touched) && count(&touched) <= count(&global));
        prop_assert_eq!(shape(&select(&all, Extent::Touched, &every, 0, 1).groups), shape(&global.groups));
        let regressions = all.iter().filter(|c| c.finding.level.delivers() && c.is_regression()).count();
        prop_assert_eq!(count(&change), regressions);
        prop_assert!(global.groups.iter().all(|g| g.status != Status::Resolved));
    }

    #[test]
    fn a_selection_fails_on_an_unaccepted_enforced_regression(all in every(), budget in 0usize..3, page in 0usize..3) {
        let want = all.iter().any(|c| c.finding.level == Level::Enforce && c.is_regression() && c.accepted.is_empty());
        prop_assert_eq!(select(&all, Extent::Change, &BTreeSet::new(), budget, page).fails, want);
    }
}
