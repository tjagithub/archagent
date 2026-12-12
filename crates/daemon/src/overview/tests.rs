//! What a watcher sees of a worktree's last check.

use std::collections::BTreeMap;

use archagent_core::Compared;
use proptest::collection::vec;
use proptest::prelude::*;

use super::{LISTED, change};
use crate::state::{LastCheck, severe_first};
use crate::tests::arb::{compared, summary};

/// Distinct keys, as the check's map has them.
fn last() -> impl Strategy<Value = LastCheck> {
    (vec(compared(), 0..30), summary(), any::<bool>(), 0usize..50).prop_map(|(found, summary, fails, files)| {
        let findings = found.into_iter().enumerate().map(|(k, mut c)| {
            c.finding.key = format!("k{k}");
            (c.finding.key.clone(), c)
        });
        LastCheck { findings: findings.collect::<BTreeMap<_, _>>(), summary, fails, files }
    })
}

fn rank(c: &Compared) -> (std::cmp::Reverse<archagent_core::Level>, &str, u32) {
    (std::cmp::Reverse(c.finding.level), &c.finding.path, c.finding.line)
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(64))]

    #[test]
    fn the_counts_cover_every_unaccepted_finding_and_the_list_the_first_twenty(l in last()) {
        let open: Vec<&Compared> = l.findings.values().filter(|c| c.accepted.is_empty()).collect();
        let enforce = open.iter().filter(|c| c.fails()).count();
        let (files, sum) = (l.files, serde_json::to_value(&l.summary).unwrap());
        let ch = change(l.clone());
        prop_assert_eq!((ch.enforce, ch.warn), (enforce, open.len() - enforce));
        prop_assert_eq!(ch.open.len(), open.len().min(LISTED));
        prop_assert_eq!((ch.files, serde_json::to_value(&ch.summary).unwrap()), (files, sum));
        for o in &ch.open {
            let c = &l.findings[&o.key];
            prop_assert!(c.accepted.is_empty(), "an accepted finding is not open");
            prop_assert_eq!(o.enforce, c.fails());
            prop_assert_eq!((&o.path, o.line, &o.message, &o.fix), (&c.finding.path, c.finding.line, &c.finding.message, &c.finding.fix));
        }
    }

    #[test]
    fn the_listed_findings_are_the_most_severe_in_order(l in last()) {
        let mut open: Vec<Compared> = l.findings.values().filter(|c| c.accepted.is_empty()).cloned().collect();
        severe_first(&mut open);
        let listed = change(l).open;
        let keys: Vec<&str> = open.iter().take(LISTED).map(|c| c.finding.key.as_str()).collect();
        prop_assert_eq!(listed.iter().map(|o| o.key.as_str()).collect::<Vec<_>>(), keys);
    }

    #[test]
    fn severe_first_sorts_a_permutation_by_level_then_place(found in vec(compared(), 0..30)) {
        let mut sorted = found.clone();
        severe_first(&mut sorted);
        prop_assert!(sorted.windows(2).all(|w| rank(&w[0]) <= rank(&w[1])));
        let keys = |v: &[Compared]| {
            let mut k: Vec<String> = v.iter().map(|c| serde_json::to_string(c).unwrap()).collect();
            k.sort();
            k
        };
        prop_assert_eq!(keys(&sorted), keys(&found));
        let mut again = sorted.clone();
        severe_first(&mut again);
        prop_assert_eq!(keys(&again), keys(&sorted));
    }
}
