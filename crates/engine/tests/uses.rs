//! Where a change meets a symbol: in its own lines, or in new lines that use it through an import.

mod support;

use std::path::Path;

use archagent_engine::{Changes, Engine};
use archagent_snapshot::Spec;
use support::{git, put, repo};

const PLAN: &str = "export class Plan {\n  start() {\n    return 1;\n  }\n  stop() {\n    return 2;\n  }\n}\n";

fn changes(d: &Path) -> Changes {
    let engine = Engine::open(d).unwrap();
    engine.changes(&engine.check(&Spec::Head, &Spec::Worktree, &[]).unwrap()).unwrap()
}

fn commit(d: &Path) {
    git(d, &["add", "."]);
    git(d, &["commit", "-q", "-m", "more"]);
}

#[test]
fn new_lines_use_a_symbol_through_an_import_or_a_reexport() {
    let tmp = repo("");
    let d = tmp.path();
    put(d, "src/plan.ts", PLAN);
    put(d, "src/index.ts", "export * from './plan';\n");
    put(d, "src/old.ts", "import { Plan } from './plan';\nnew Plan().stop();\n");
    put(d, "src/far.ts", "import { Plan } from './index';\nexport const p = new Plan();\n");
    commit(d);
    put(d, "src/old.ts", "import { Plan } from './plan';\nnew Plan().stop();\nexport const more = 1;\n");
    put(d, "src/far.ts", "import { Plan } from './index';\nexport const p = new Plan();\np.stop();\n");
    put(d, "src/new.ts", "import { Plan } from './plan';\nnew Plan().stop();\n");
    put(d, "src/other.ts", "export const q = { stop() {} };\nq.stop();\n");

    let c = changes(d);
    assert_eq!(c.uses("src/plan.ts", "Plan.stop"), ["src/far.ts", "src/new.ts"], "old.ts called it before");
    assert_eq!(c.uses("src/plan.ts", "Plan"), ["src/new.ts"]);
    assert!(c.uses("src/plan.ts", "Plan.start").is_empty());
    assert!(c.uses("src/gone.ts", "Plan").is_empty());
}

#[test]
fn a_rust_use_comes_through_the_crate_root() {
    let tmp = repo("");
    let d = tmp.path();
    put(d, "a/Cargo.toml", "[package]\nname = \"a\"\n");
    put(d, "a/src/lib.rs", "mod plan;\npub use plan::Plan;\n");
    put(d, "a/src/plan.rs", "pub struct Plan;\nimpl Plan {\n    pub fn stop(&self) {}\n}\n");
    put(d, "b/Cargo.toml", "[package]\nname = \"b\"\n");
    put(d, "b/src/lib.rs", "use a::Plan;\n");
    commit(d);
    put(d, "b/src/lib.rs", "use a::Plan;\npub fn end(p: &Plan) {\n    p.stop();\n}\n");
    assert_eq!(changes(d).uses("a/src/plan.rs", "Plan.stop"), ["b/src/lib.rs"]);
}

#[test]
fn an_edit_is_of_the_symbol_whose_lines_change() {
    let tmp = repo("");
    let d = tmp.path();
    put(d, "src/plan.ts", PLAN);
    put(d, "src/gone.ts", PLAN);
    commit(d);
    put(d, "src/plan.ts", &PLAN.replace("return 1", "return 3"));
    std::fs::remove_file(d.join("src/gone.ts")).unwrap();
    let c = changes(d);
    assert!(c.edits("src/plan.ts", "Plan.start") && c.edits("src/plan.ts", "Plan"));
    assert!(!c.edits("src/plan.ts", "Plan.stop"));
    assert!(c.edits("src/gone.ts", "Plan.stop"), "a deleted file changes whole");
    assert!(!c.edits("src/domain/file1.ts", "FOOBAR"), "not touched");
}

#[test]
fn a_symbol_between_two_changes_is_not_edited() {
    let tmp = repo("");
    let d = tmp.path();
    let text = "export const a = 1;\nexport const b = 1;\nexport const c = 1;\n";
    put(d, "src/plan.ts", text);
    commit(d);
    put(d, "src/plan.ts", &text.replace("a = 1", "a = 2").replace("c = 1", "c = 2"));
    let c = changes(d);
    assert!(c.edits("src/plan.ts", "a") && c.edits("src/plan.ts", "c"));
    assert!(!c.edits("src/plan.ts", "b"));
}
