use std::collections::BTreeSet;

use archagent_core::{Compared, Finding, Level, Status};
use proptest::prelude::*;

use super::{Acceptances, FLAG, TRAILER, apply};

const STATUSES: [Status; 5] = [Status::New, Status::Worsened, Status::Unchanged, Status::Improved, Status::Resolved];

fn compared(key: &str, status: Status, level: Level) -> Compared {
    let finding = Finding {
        module: "layers".into(),
        name: "forbidden-layer-imports".into(),
        key: key.into(),
        path: "a.ts".into(),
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

fn findings() -> impl Strategy<Value = Vec<Compared>> {
    let level = prop::sample::select(vec![Level::Observe, Level::Warn, Level::Enforce]);
    let one = (prop::sample::select(STATUSES.to_vec()), level);
    proptest::collection::btree_map("k[0-9]", one, 0..8)
        .prop_map(|m| m.into_iter().map(|(k, (s, l))| compared(&k, s, l)).collect())
}

/// Keys, each accepted by the flag, a trailer or both.
fn acceptances() -> impl Strategy<Value = Acceptances> {
    let sources = prop::sample::select(vec![
        vec![FLAG.to_string()],
        vec![format!("{TRAILER} in abc")],
        vec![FLAG.to_string(), format!("{TRAILER} in def")],
    ]);
    proptest::collection::btree_map("k[0-9]", sources, 0..6)
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(256))]

    #[test]
    fn only_new_or_worse_findings_are_accepted(mut c in findings(), acc in acceptances()) {
        let before = c.clone();
        apply(&mut c, &acc);
        for (old, new) in before.iter().zip(&c) {
            let accepted = acc.get(&old.finding.key).cloned().unwrap_or_default();
            let want = if old.is_regression() { accepted } else { vec![] };
            prop_assert_eq!(&new.accepted, &want);
            prop_assert_eq!((&new.finding, new.status), (&old.finding, old.status));
        }
    }

    #[test]
    fn an_accepted_finding_never_fails(mut c in findings(), acc in acceptances()) {
        apply(&mut c, &acc);
        prop_assert!(c.iter().filter(|c| acc.contains_key(&c.finding.key)).all(|c| !c.fails()));
        let failing = c.iter().filter(|c| c.fails()).count();
        let gate = |c: &&Compared| c.is_regression() && c.finding.level == Level::Enforce;
        let want = c.iter().filter(gate).filter(|c| !acc.contains_key(&c.finding.key)).count();
        prop_assert_eq!(failing, want);
    }

    #[test]
    fn notices_name_exactly_the_unused_flag_keys(mut c in findings(), acc in acceptances()) {
        let regressions: BTreeSet<String> =
            c.iter().filter(|c| c.is_regression()).map(|c| c.finding.key.clone()).collect();
        let notices = apply(&mut c, &acc);
        let named: BTreeSet<&str> = notices.iter().map(|n| n.message.split(' ').next().unwrap()).collect();
        let want: BTreeSet<&str> = acc
            .iter()
            .filter(|(k, s)| !regressions.contains(*k) && s.iter().any(|s| s == FLAG))
            .map(|(k, _)| k.as_str())
            .collect();
        prop_assert_eq!(named, want);
        prop_assert!(notices.iter().all(|n| n.module == "accept"));
    }
}

#[test]
fn a_trailer_for_an_unchanged_finding_is_silent() {
    let mut c = vec![compared("k1", Status::Unchanged, Level::Enforce)];
    let acc = Acceptances::from([("k1".to_string(), vec![format!("{TRAILER} in abc")])]);
    assert!(apply(&mut c, &acc).is_empty());
    assert!(c[0].accepted.is_empty());
}
