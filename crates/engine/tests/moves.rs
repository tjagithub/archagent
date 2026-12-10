//! Findings of moved files, over a temporary git repository.

use std::path::Path;
use std::process::Command;

use archagent_core::{Compared, Status};
use archagent_engine::Engine;
use archagent_snapshot::Spec;

fn git(dir: &Path, args: &[&str]) {
    let user = ["-c", "user.name=t", "-c", "user.email=t@example.invalid", "-c", "commit.gpgsign=false"];
    let out = Command::new("git").current_dir(dir).args(user).args(args).output().unwrap();
    assert!(out.status.success(), "git {args:?}: {}", String::from_utf8_lossy(&out.stderr));
}

fn put(dir: &Path, path: &str, text: &str) {
    let p = dir.join(path);
    std::fs::create_dir_all(p.parent().unwrap()).unwrap();
    std::fs::write(p, text).unwrap();
}

const CONFIG: &str = r#"
[modules]
complexity = { level = "enforce", max_cognitive = 2 }
layers = "enforce"
cycles = "enforce"

[[layer]]
name = "app"
paths = ["src/app/**"]

[[layer]]
name = "domain"
paths = ["src/domain/**"]

[[layer]]
name = "infra"
paths = ["src/infra/**"]
"#;

/// Breaks `layers`, `complexity` and, with its twin, `cycles`.
fn source(infra: &str) -> String {
    let body = "  if (n > 1) {\n    for (const i of [n]) {\n      if (i) return i;\n    }\n  }\n  return twin(n);\n";
    format!(
        "import {{ db }} from '{infra}';\nimport {{ twin }} from './twin';\nexport function f(n: number) {{\n{body}}}\nexport const d = db;\n"
    )
}

const TWIN: &str = "import { f } from './a';\nexport const twin = (n: number) => (n ? f(0) : 0);\n";

/// Commits `src/app/a.ts` and its twin, moves both to `to`, and compares the worktree with that commit.
fn after_move_to(to: &str, infra: &str) -> Vec<Compared> {
    let tmp = tempfile::tempdir().unwrap();
    let d = tmp.path();
    git(d, &["init", "-q", "-b", "main"]);
    put(d, "archagent.toml", CONFIG);
    put(d, "src/infra/db.ts", "export const db = 0;\n");
    put(d, "src/app/a.ts", &source("../infra/db"));
    put(d, "src/app/twin.ts", TWIN);
    git(d, &["add", "."]);
    git(d, &["commit", "-q", "-m", "base"]);
    std::fs::remove_dir_all(d.join("src/app")).unwrap();
    put(d, &format!("{to}/a.ts"), &source(infra));
    put(d, &format!("{to}/twin.ts"), TWIN);
    Engine::open(d).unwrap().check(&Spec::Head, &Spec::Worktree, &[]).unwrap().compared
}

fn statuses(compared: &[Compared]) -> Vec<(&str, Status)> {
    compared.iter().map(|c| (c.finding.module.as_str(), c.status)).collect()
}

#[test]
fn a_move_inside_a_layer_adds_no_findings() {
    let got = after_move_to("src/app/deep", "../../infra/db");
    let same = Status::Unchanged;
    assert_eq!(statuses(&got), [("complexity", same), ("cycles", same), ("layers", same)], "{got:#?}");
    assert!(got.iter().all(|c| c.finding.path.starts_with("src/app/deep/")));
}

#[test]
fn a_move_to_another_layer_is_a_new_layer_break() {
    let got = after_move_to("src/domain", "../infra/db");
    let new: Vec<_> = got.iter().filter(|c| c.fails()).map(|c| c.finding.key.as_str()).collect();
    assert_eq!(new, ["layers:src/domain/a.ts:src/infra/db.ts"], "{got:#?}");
}
