use archagent_core::{Compared, Status};
use proptest::prelude::*;

use super::*;
use crate::tests::support::{compared, output};

/// The lines `finding` writes for `c`, counted from its fields.
fn expected_lines(c: &Compared) -> usize {
    let f = &c.finding;
    let tag = !c.accepted.is_empty() || c.is_regression();
    1 + usize::from(f.metric.is_some())
        + f.related.len()
        + usize::from(f.fix.is_some())
        + usize::from(tag)
        + usize::from(!f.views.is_empty())
}

const VERDICTS: [&str; 4] = [
    "FAIL: an enforced rule is new or worse",
    "FAIL: an enforced rule is new or worse, but not shown here: archagent check run --budget 0",
    "ok: only warnings are new or worse",
    "ok",
];

proptest! {
    #![proptest_config(ProptestConfig::with_cases(256))]

    #[test]
    fn count_is_singular_only_for_one(n in 0usize..10_000, what in "[a-z]{1,10}") {
        let text = count(n, &what);
        prop_assert_eq!(text.clone(), if n == 1 { format!("1 {what}") } else { format!("{n} {what}s") });
    }

    #[test]
    fn number_reads_back_within_rounding(v in -1e9f64..1e9) {
        let text = number(v);
        let back: f64 = text.parse().unwrap();
        prop_assert!((back - v).abs() <= 0.05 + 1e-9, "{v} printed as {text}");
        prop_assert_eq!(v.fract() == 0.0, !text.contains('.'));
    }

    #[test]
    fn a_finding_writes_one_line_per_part(c in compared()) {
        let mut out = String::from("before\n");
        finding(&mut out, &c);
        let text = out.strip_prefix("before\n").unwrap();
        prop_assert!(text.ends_with('\n'));
        let lines: Vec<&str> = text.lines().collect();
        prop_assert_eq!(lines.len(), expected_lines(&c), "{}", text);
        let f = &c.finding;
        prop_assert_eq!(lines[0].to_string(), format!("  {}:{}  {}", f.path, f.line, wrong(f)));
        prop_assert!(lines[1..].iter().all(|l| l.starts_with("    ")), "details are indented");
        let key = format!("    key: {}", f.key);
        prop_assert_eq!(lines.contains(&key.as_str()), c.is_regression() && c.accepted.is_empty());
        prop_assert_eq!(text.contains("    accepted: "), !c.accepted.is_empty());
        let gone = c.status == Status::Resolved && c.before.is_some() && f.metric.is_some();
        prop_assert_eq!(text.contains("→ gone"), gone);
    }

    #[test]
    fn check_ends_with_the_verdict_that_matches_the_selection(report in output(), range in prop::collection::vec("[a-z]{1,5}", 0..3)) {
        let text = check(&report, &range, true);
        let sel = &report.selection;
        let last = text.lines().last().unwrap();
        prop_assert!(VERDICTS.contains(&last), "{last}");
        prop_assert_eq!(last.starts_with("FAIL"), sel.fails);
        let shown = sel.groups.iter().flat_map(|g| &g.findings).any(Compared::fails);
        prop_assert_eq!(last == VERDICTS[1], sel.fails && !shown);
        let s = &sel.summary;
        prop_assert_eq!(last == VERDICTS[2], !sel.fails && s.new + s.worsened > s.accepted);
    }

    #[test]
    fn check_lists_every_group_finding_and_notice(report in output(), range in prop::collection::vec("[a-z]{1,5}", 0..3)) {
        let text = check(&report, &range, true);
        let sel = &report.selection;
        prop_assert!(text.starts_with("archagent check: main → worktree\n"));
        for g in &sel.groups {
            let head = format!("\n{} {} {} ({})\n", g.level.as_str(), g.module, g.status.as_str(), g.findings.len());
            prop_assert!(text.contains(&head), "{head}");
            for c in &g.findings {
                let line = format!("  {}:{}  {}\n", c.finding.path, c.finding.line, wrong(&c.finding));
                prop_assert!(text.contains(&line));
            }
        }
        let notices = text.lines().filter(|l| l.starts_with("notice: ")).count();
        prop_assert_eq!(notices, report.notices.len());
        let more = format!("more groups: archagent check run{} --page {}", range.iter().map(|r| format!(" {r}")).collect::<String>(), sel.page + 1);
        prop_assert_eq!(text.contains(&more), sel.remaining > 0);
        prop_assert_eq!(text.contains(" accepted."), sel.summary.accepted > 0);
    }
}

#[test]
fn a_resolved_metric_reads_as_gone_and_a_changed_one_as_before_and_after() {
    let base = archagent_core::Finding {
        module: "complexity".into(),
        name: "complexity".into(),
        key: "complexity:a.rs:f".into(),
        path: "a.rs".into(),
        line: 3,
        symbol: None,
        message: "f is too complex".into(),
        fix: None,
        metric: Some(archagent_core::finding::Metric { name: "cognitive".into(), value: 21.0, budget: 15.0 }),
        related: vec![],
        level: archagent_core::Level::Warn,
        views: vec![],
    };
    let resolved = Compared { status: Status::Resolved, finding: base.clone(), before: Some(18.5), accepted: vec![] };
    let mut out = String::new();
    finding(&mut out, &resolved);
    assert_eq!(out, "  a.rs:3  f is too complex\n    cognitive: 18.5 → gone (budget 15)\n");
    let worse = Compared { status: Status::Worsened, finding: base, before: Some(18.0), accepted: vec![] };
    let mut out = String::new();
    finding(&mut out, &worse);
    assert_eq!(out, "  a.rs:3  f is too complex\n    cognitive: 18 → 21 (budget 15)\n    key: complexity:a.rs:f\n");
}

#[test]
fn the_name_ends_the_first_line_unless_it_is_the_rule_or_in_the_message() {
    let mut f = crate::tests::support::sample().finding;
    f.message = "a skips a level".into();
    for (module, name, want) in [
        ("markdown:structure", "skipped-headings", "a skips a level [skipped-headings]"),
        ("complexity", "complexity", "a skips a level"),
        ("complexity", "", "a skips a level"),
    ] {
        (f.module, f.name) = (module.into(), name.into());
        assert_eq!(wrong(&f), want);
    }
    (f.name, f.message) = ("gfm.table".into(), "a table (`gfm.table`) is not shown".into());
    assert_eq!(wrong(&f), f.message);
}

/// `n` findings that differ only in their place.
fn places(n: u32, level: archagent_core::Level) -> Vec<Compared> {
    let at = |i: u32| {
        let mut c = crate::tests::support::sample();
        let f = &mut c.finding;
        (f.path, f.line, f.key) = (format!("{}.md", i / 2), i, format!("m:{i}"));
        (f.module, f.message, f.fix) = ("m".into(), "a div".into(), Some("Use an alert.".into()));
        (f.metric, f.related, f.level) = (None, vec![], level);
        (c.status, c.before, c.accepted) = (Status::New, None, vec![]);
        c
    };
    (0..n).map(at).collect()
}

#[test]
fn a_warning_repeated_in_three_places_is_one_line_unless_verbose() {
    use archagent_core::Level::{Enforce, Warn};
    let text = |found: &[Compared], verbose| {
        let mut out = String::new();
        let shortened = findings(&mut out, found, verbose);
        (out, shortened)
    };
    let one = "  3 times in 2 files, first 0.md:0  a div [forbidden-layer-imports]. fix: Use an alert.\n";
    assert_eq!(text(&places(3, Warn), false), (one.to_string(), true));
    for (found, verbose) in [(places(3, Warn), true), (places(2, Warn), false), (places(3, Enforce), false)] {
        let (out, shortened) = text(&found, verbose);
        assert!(!shortened);
        assert!(found.iter().all(|c| out.contains(&format!("key: {}\n", c.finding.key))), "{out}");
    }
}
