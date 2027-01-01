use std::collections::BTreeMap;
use std::sync::Arc;

use archagent_core::facts::{Entry, EntryKind, FileFacts, Import};
use archagent_core::{Config, Level, Policy};
use proptest::prelude::*;

use super::*;

const RULES: &str = r#"
[modules]
"types:any-crossing" = "enforce"

[[layer]]
name = "core"
paths = ["core/**"]

[[layer]]
name = "app"
paths = ["app/**"]
"#;

fn policy() -> Policy {
    Policy::new(Config::parse(RULES, "archagent.toml").unwrap()).unwrap()
}

fn analysis(files: &[(&str, &[&str])]) -> Analysis {
    let facts = |specifiers: &[&str]| {
        let imports = specifiers
            .iter()
            .map(|s| Import { specifier: (*s).into(), line: 1, names: None, reexport: false, type_only: false })
            .collect();
        Arc::new(FileFacts { imports, ..FileFacts::default() })
    };
    let files: BTreeMap<_, _> = files.iter().map(|(p, s)| (p.to_string(), facts(s))).collect();
    Analysis { files, ..Analysis::default() }
}

fn entry(kind: EntryKind, name: &str, from: Option<&str>, callee: Option<&str>) -> Entry {
    let (from, callee) = (from.map(str::to_string), callee.map(str::to_string));
    Entry { kind, name: name.into(), from, callee, line: 1, position: 0 }
}

#[test]
fn only_what_comes_from_outside_crosses() {
    let analysis = analysis(&[("core/a.ts", &["./b", "../app/c", "pkg"]), ("core/b.ts", &[]), ("app/c.ts", &[])]);
    let policy = policy();
    let boundary = Boundary::new(&analysis, &policy).unwrap();
    let crosses = |from| boundary.crosses("core/a.ts", &entry(EntryKind::Import, "x", from, None));
    assert!(!crosses(Some("./b")));
    assert!(crosses(Some("../app/c")));
    assert!(crosses(Some("pkg")));
    assert!(crosses(None));
}

#[test]
fn covers_typescript_where_the_rule_is_on() {
    let analysis = analysis(&[("core/a.ts", &[]), ("core/b.js", &[])]);
    assert_eq!(covered(&analysis, &policy()), ["core/a.ts"]);
    let off = Policy::new(Config::default()).unwrap();
    assert!(covered(&analysis, &off).is_empty());
}

#[test]
fn each_of_its_findings_has_a_level_of_its_own() {
    let toml = RULES.replace("[modules]", "[modules]\nany-crossings = \"off\"");
    let policy = Policy::new(Config::parse(&toml, "archagent.toml").unwrap()).unwrap();
    let import = entry(EntryKind::Import, "parse", Some("pkg"), None);
    assert!(findings("core/a.ts", &[Loose { entry: &import, returns: false }], &policy).is_empty());
    let file = unchecked("core/a.ts", &policy).unwrap();
    assert_eq!((file.name.as_str(), file.level), ("unchecked-files", Level::Enforce));
}

#[test]
fn a_result_of_a_reported_import_is_one_cause() {
    let import = entry(EntryKind::Import, "parse", Some("pkg"), None);
    let result = entry(EntryKind::Result, "a", Some("pkg"), Some("parse"));
    let global = entry(EntryKind::Result, "b", None, Some("JSON.parse"));
    let loose = [
        Loose { entry: &import, returns: true },
        Loose { entry: &result, returns: false },
        Loose { entry: &global, returns: false },
    ];
    let found = findings("core/a.ts", &loose, &policy());
    let keys: Vec<&str> = found.iter().map(|f| f.key.as_str()).collect();
    assert_eq!(keys, ["types:any-crossing:core/a.ts:parse#1", "types:any-crossing:core/a.ts:b#1"]);
    assert_eq!(found[0].message, "`parse` from 'pkg' returns `any`. This path requires strict types.");
    assert_eq!(found[0].level, Level::Enforce);
}

proptest! {
    #[test]
    fn every_entry_has_its_own_key(names in prop::collection::vec("[a-c]", 0..6)) {
        let entries: Vec<Entry> = names.iter().map(|n| entry(EntryKind::Parameter, n, None, None)).collect();
        let loose: Vec<Loose> = entries.iter().map(|entry| Loose { entry, returns: false }).collect();
        let found = findings("core/a.ts", &loose, &policy());
        let keys: std::collections::BTreeSet<&String> = found.iter().map(|f| &f.key).collect();
        prop_assert_eq!((found.len(), keys.len()), (names.len(), names.len()));
    }
}
