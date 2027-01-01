//! What `archagent explain` prints.

use archagent_core::names;

use crate::explain::{list, long, pick};

fn names_of(name: &str) -> Vec<&'static str> {
    pick(Some(name)).iter().map(|n| n.name).collect()
}

#[test]
fn a_finding_a_rule_and_a_group_are_found() {
    assert_eq!(names_of("skipped-headings"), ["skipped-headings"]);
    assert_eq!(names_of("types:any-crossing"), ["any-crossings", "unchecked-files"]);
    assert!(names_of("markdown").contains(&"gfm.table"));
    assert!(names_of("skiped-headings").is_empty());
}

#[test]
fn the_list_names_every_rule_once_and_every_finding() {
    let text = list(&names::all());
    for (name, _) in names::RULES.iter().chain(&names::SIGNATURES) {
        assert_eq!(text.lines().filter(|l| l.starts_with(&format!("{name} ("))).count(), 1, "{name}");
    }
    for (id, rule) in names::ids().filter(|(id, rule)| id != rule) {
        assert!(text.contains(&format!("\n  {id}: ")), "{id} of {rule}");
    }
}

#[test]
fn an_explanation_ends_with_a_setting_that_config_reads() {
    for n in names::all() {
        let text = long(&n);
        let setting = text.lines().last().unwrap().trim();
        let config = archagent_core::Config::parse(&format!("[modules]\n{setting}\n"), "t").unwrap();
        let level = config.modules.get(n.name).and_then(|s| s.level());
        assert!(level.is_some_and(|l| l != n.default), "{text}");
    }
}
