//! End to end over a temporary git repository.

use std::path::Path;
use std::process::Command;

use archagent_core::delivery::Extent;
use archagent_core::{Level, Status};
use archagent_engine::Engine;
use archagent_snapshot::{Spec, parse_range};

fn git(dir: &Path, args: &[&str]) {
    let out = Command::new("git")
        .current_dir(dir)
        .args(["-c", "user.name=t", "-c", "user.email=t@example.invalid", "-c", "commit.gpgsign=false"])
        .args(args)
        .output()
        .unwrap();
    assert!(out.status.success(), "git {args:?}: {}", String::from_utf8_lossy(&out.stderr));
}

fn put(dir: &Path, path: &str, text: &str) {
    let p = dir.join(path);
    std::fs::create_dir_all(p.parent().unwrap()).unwrap();
    std::fs::write(p, text).unwrap();
}

const CONFIG: &str = r#"
[modules]
layers = "enforce"

[[layer]]
name = "domain"
paths = ["src/domain/**"]

[[layer]]
name = "infra"
paths = ["src/infra/**"]
may_import = ["domain"]
"#;

fn repo() -> tempfile::TempDir {
    let tmp = tempfile::tempdir().unwrap();
    let d = tmp.path();
    git(d, &["init", "-q", "-b", "main"]);
    put(d, "archagent.toml", CONFIG);
    put(d, "src/domain/file1.ts", "export const FOOBAR = 0;\n");
    put(d, "src/infra/db.ts", "import { FOOBAR } from '../domain/file1';\nexport const db = FOOBAR;\n");
    git(d, &["add", "."]);
    git(d, &["commit", "-q", "-m", "base"]);
    git(d, &["checkout", "-q", "-b", "feature"]);
    tmp
}

#[test]
fn foobar_overlap_and_layer_violation_in_the_worktree() {
    let tmp = repo();
    let d = tmp.path();
    put(d, "src/domain/file2.ts", "import { FOOBAR as X } from './file1';\nexport const FOOBAR = 1;\n");
    put(d, "src/domain/order.ts", "import { db } from '../infra/db';\nexport const order = db;\n");

    let engine = Engine::open(d).unwrap();
    let report = engine.check(&Spec::Base, &Spec::Worktree, &[]).unwrap();
    let sel = report.select(Extent::Change, 3, 1);
    assert!(sel.fails, "the layer rule is at enforce");
    assert_eq!(sel.summary.new, 2, "{:#?}", sel.groups);

    let first = &sel.groups[0];
    assert_eq!((first.module.as_str(), first.level), ("layers", Level::Enforce));
    assert_eq!(first.findings[0].finding.path, "src/domain/order.ts");

    let overlap = &sel.groups[1];
    assert_eq!(overlap.module, "signature:conflicting-truth");
    assert_eq!(overlap.findings[0].finding.path, "src/domain/file2.ts");
    assert!(report.touched.contains("src/domain/file2.ts"));
}

#[test]
fn staged_and_commit_ranges() {
    let tmp = repo();
    let d = tmp.path();
    put(d, "src/domain/order.ts", "import { db } from '../infra/db';\n");
    let engine = Engine::open(d).unwrap();

    let (a, b) = parse_range(&["staged".into()]).unwrap();
    let staged = engine.check(&a, &b, &[]).unwrap();
    assert!(staged.compared.is_empty(), "nothing staged yet");

    git(d, &["add", "src/domain/order.ts"]);
    let staged = engine.check(&a, &b, &[]).unwrap();
    assert_eq!(staged.compared.len(), 1);

    git(d, &["commit", "-q", "-m", "violation"]);
    let (a, b) = parse_range(&["HEAD^!".into()]).unwrap();
    let commit = engine.check(&a, &b, &[]).unwrap();
    assert_eq!(commit.compared[0].status, Status::New);

    let (a, b) = parse_range(&["HEAD".into(), "HEAD^".into()]).unwrap();
    let reverse = engine.check(&a, &b, &[]).unwrap();
    assert_eq!(reverse.compared[0].status, Status::Resolved);
}
