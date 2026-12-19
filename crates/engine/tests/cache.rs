//! Facts from the shared cache are those a fresh parse gives.

mod support;

use std::sync::Arc;

use archagent_core::facts::FileFacts;
use archagent_engine::{Cache, Engine, facts};
use archagent_snapshot::Spec;
use proptest::prelude::*;
use support::{CONFIG, put, repo};

const PATHS: [&str; 9] = [
    "a.ts",
    "a.tsx",
    "a.js",
    "a.rs",
    "package.json",
    "w/package.json",
    "tsconfig.json",
    "w/jsconfig.json",
    "Cargo.toml",
];

const TEXTS: [&str; 6] = [
    "{}",
    "",
    "// a comment\n{\"compilerOptions\": {\"baseUrl\": \".\"}}",
    "{\"name\": \"w\", \"compilerOptions\": {\"paths\": {\"@/*\": [\"src/*\"]}}}",
    "export const a = <b>c</b>;\n",
    "[package]\nname = \"w\"\n",
];

fn json(facts: &FileFacts) -> serde_json::Value {
    serde_json::to_value(facts).unwrap()
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(24))]

    #[test]
    fn files_with_one_text_keep_their_own_facts(texts in proptest::collection::vec(0..TEXTS.len(), PATHS.len())) {
        let tmp = repo(CONFIG);
        for (path, text) in PATHS.iter().zip(&texts) {
            put(tmp.path(), path, TEXTS[*text]);
        }
        let cache = Cache::default();
        for _ in 0..2 {
            let engine = Engine::open_with(tmp.path(), cache.clone()).unwrap();
            let seen = engine.analyze(&engine.snapshot(&Spec::Worktree).unwrap()).unwrap();
            for (path, text) in PATHS.iter().zip(&texts) {
                prop_assert_eq!(json(&seen.files[*path]), json(&facts(path, TEXTS[*text])), "{} with {:?}", path, TEXTS[*text]);
            }
        }
    }
}

#[test]
fn a_second_engine_parses_nothing_again() {
    let tmp = repo(CONFIG);
    let cache = Cache::default();
    let file = || {
        let engine = Engine::open_with(tmp.path(), cache.clone()).unwrap();
        engine.analyze(&engine.snapshot(&Spec::Head).unwrap()).unwrap().files["src/infra/db.ts"].clone()
    };
    assert!(Arc::ptr_eq(&file(), &file()));
}
