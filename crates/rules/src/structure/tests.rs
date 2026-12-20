use std::sync::Arc;

use archagent_core::facts::FileFacts;
use archagent_core::{Config, Policy};

use super::*;

fn found(path: &str, text: &str) -> Vec<(String, u32)> {
    let doc = Some(Box::new(archagent_lang_md::analyze(text)));
    let docs = [(path.to_string(), Arc::new(FileFacts { doc, ..FileFacts::default() }))].into();
    let policy = Policy::new(Config::default()).unwrap();
    let findings = check(&Analysis { docs, ..Analysis::default() }, &policy);
    findings.into_iter().map(|f| (f.key.replace(&format!("{MODULE}:{path}:"), ""), f.line)).collect()
}

fn keys(path: &str, text: &str) -> Vec<String> {
    found(path, text).into_iter().map(|(k, _)| k).collect()
}

#[test]
fn a_sound_document_has_no_finding() {
    for text in ["# A\n## B\n### C\n## D\n", "@AGENTS.md\n", "---\ntitle: T\n---\n## B\n", ""] {
        assert_eq!(keys("a.md", text), Vec::<String>::new(), "{text:?}");
    }
}

#[test]
fn each_problem_is_named_at_its_line() {
    assert_eq!(found("a.md", "---\na: b: c\n---\n# A\n"), [("frontmatter#1".into(), 1)]);
    assert_eq!(found("a.md", "## B\n"), [("no-h1#1".into(), 1)]);
    assert_eq!(found("a.md", "# A\n# B\n# B\n"), [("h1:b#1".into(), 2), ("h1:b-1#1".into(), 3)]);
    assert_eq!(found("a.md", "# A\n### C\n"), [("skip:c#1".into(), 2)]);
}

#[test]
fn the_full_text_of_a_site_may_hold_many_titles() {
    assert_eq!(keys("llms-full.txt", "# A\n# B\n"), Vec::<String>::new());
}

proptest::proptest! {
    /// Levels that only step down by one, under one title, are sound; keys never repeat.
    #[test]
    fn steps_of_one_are_sound_and_keys_are_unique(levels in proptest::collection::vec(1usize..7, 0..12)) {
        let text: String = levels.iter().map(|l| format!("{} h\n\n", "#".repeat(*l))).collect();
        let keys = keys("a.md", &text);
        let unique: std::collections::BTreeSet<_> = keys.iter().collect();
        proptest::prop_assert_eq!(unique.len(), keys.len());
        let mut at = 1;
        let tree: String = levels.iter().map(|l| {
            at = (*l).clamp(2, at + 1);
            format!("{} h\n\n", "#".repeat(at))
        }).collect();
        proptest::prop_assert_eq!(found("a.md", &format!("# T\n\n{tree}")), vec![]);
    }
}
