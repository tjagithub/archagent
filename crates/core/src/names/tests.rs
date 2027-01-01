use std::collections::BTreeSet;

use super::*;

#[test]
fn every_rule_has_an_entry_and_every_entry_a_rule() {
    let rules: BTreeSet<&str> = RULES.iter().chain(&SIGNATURES).map(|(name, _)| *name).collect();
    let explained: BTreeSet<&str> = ids().map(|(_, rule)| rule).collect();
    assert_eq!(rules, explained);
}

#[test]
fn a_name_is_one_finding_and_no_group() {
    let all: Vec<&str> = ids().map(|(id, _)| id).collect();
    assert_eq!(all.iter().collect::<BTreeSet<_>>().len(), all.len());
    let groups: BTreeSet<&str> =
        RULES.iter().chain(&SIGNATURES).filter_map(|(r, _)| r.split_once(':')).map(|g| g.0).collect();
    for (id, rule) in ids() {
        assert!(!groups.contains(id), "{id}");
        assert!(id == rule || about(id).is_none(), "{id} is a rule of its own");
    }
}

#[test]
fn each_says_what_and_why() {
    for n in all() {
        assert!(!n.what.is_empty() && !n.why.is_empty(), "{}", n.name);
        assert!(n.why.ends_with('.') && !n.what.ends_with('.'), "{}", n.name);
    }
}
