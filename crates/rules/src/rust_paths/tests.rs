use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use archagent_core::facts::FileFacts;
use proptest::prelude::*;

use super::*;

/// Module paths closed under their prefixes, each with a file layout: `a.rs` when false, `a/mod.rs` when true.
fn tree() -> impl Strategy<Value = BTreeMap<Vec<String>, bool>> {
    prop::collection::vec((prop::collection::vec("[ab]", 1..4), any::<bool>()), 0..8).prop_map(|mods| {
        let mut out = BTreeMap::new();
        for (segs, nested) in mods {
            for k in 1..=segs.len() {
                out.entry(segs[..k].to_vec()).or_insert(nested);
            }
        }
        out
    })
}

fn file_of(segs: &[String], nested: bool) -> String {
    let path = segs.join("/");
    if nested { format!("src/{path}/mod.rs") } else { format!("src/{path}.rs") }
}

fn crates() -> Crates {
    let manifest = FileFacts { package: Some("app".into()), ..FileFacts::default() };
    Crates::new(&Analysis { files: [("Cargo.toml".to_string(), Arc::new(manifest))].into(), ..Analysis::default() })
}

proptest! {
    #[test]
    fn a_module_path_leads_back_to_its_file(tree in tree()) {
        let mut files: Vec<String> = tree.iter().map(|(s, n)| file_of(s, *n)).collect();
        files.push("src/lib.rs".into());
        let set: BTreeSet<&str> = files.iter().map(String::as_str).collect();
        let crates = crates();
        for (segs, nested) in &tree {
            let file = file_of(segs, *nested);
            prop_assert_eq!(module_of(&file, "src/lib.rs"), Some(segs.clone()));
            let item = [segs.clone(), vec!["Item".into()]].concat();
            prop_assert_eq!(locate("src/lib.rs", &item, &set), file.clone());
            let target = Target::File(file.clone());
            prop_assert_eq!(resolve("src/lib.rs", &format!("crate::{}::Item", segs.join("::")), &set, &crates), target.clone());
            prop_assert_eq!(resolve("tests/it.rs", &format!("app::{}::Item", segs.join("::")), &set, &crates), target.clone());
            prop_assert_eq!(resolve(&file, "self::Item", &set, &crates), target);
            let up = tree.get(&segs[..segs.len() - 1]).map_or("src/lib.rs".into(), |n| file_of(&segs[..segs.len() - 1], *n));
            prop_assert_eq!(resolve(&file, "super::Item", &set, &crates), Target::File(up));
        }
        prop_assert_eq!(resolve("src/lib.rs", "super::Item", &set, &crates), Target::Unresolved);
    }

    #[test]
    fn a_resolved_rust_path_is_always_a_snapshot_file(tree in tree(), spec in "(crate|self|super|app|std)(::[abc]){0,4}") {
        let mut files: Vec<String> = tree.iter().map(|(s, n)| file_of(s, *n)).collect();
        files.push("src/lib.rs".into());
        let set: BTreeSet<&str> = files.iter().map(String::as_str).collect();
        for from in &files {
            if let Target::File(f) = resolve(from, &spec, &set, &crates()) {
                prop_assert!(set.contains(f.as_str()), "{} from {} gave {}", spec, from, f);
            }
        }
    }
}

#[test]
fn test_example_and_binary_files_are_their_own_crate_root() {
    let set: BTreeSet<&str> = ["src/lib.rs", "src/main.rs"].into();
    for own in ["tests/it.rs", "examples/e.rs", "benches/b.rs", "src/bin/x.rs", "src/bin/y/main.rs", "src/main.rs"] {
        assert_eq!(root_file("", own, &set).as_deref(), Some(own));
    }
    assert_eq!(root_file("", "src/a.rs", &set).as_deref(), Some("src/lib.rs"));
    assert_eq!(root_file("", "src/a.rs", &["src/main.rs"].into()).as_deref(), Some("src/main.rs"));
}
