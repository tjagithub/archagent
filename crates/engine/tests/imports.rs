//! Imports of files that are missing, not parsed or generated, over a temporary git repository.

use std::path::Path;
use std::process::Command;

use archagent_core::Status;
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

#[test]
fn only_files_that_neither_exist_nor_are_generated_are_unresolved() {
    let tmp = tempfile::tempdir().unwrap();
    let d = tmp.path();
    git(d, &["init", "-q", "-b", "main"]);
    put(d, ".gitignore", "generated/\n*.gen.ts\n/dist\n");
    put(d, "src/b.ts", "export const b = 1;\n");
    put(d, "src/style.css", "");
    let generated = ["./generated/client", "./generated", "./routes.gen", "./table.gen.js", "../dist/x.js"];
    let generated = generated.map(|g| format!("import '{g}';\n")).concat();
    put(d, "src/a.ts", &format!("import './b';\nimport './style.css';\n{generated}"));
    git(d, &["add", "."]);
    git(d, &["commit", "-q", "-m", "base"]);

    let engine = Engine::open(d).unwrap();
    let unresolved = |changed: &Spec| -> Vec<(String, Status)> {
        let report = engine.check(&Spec::Head, changed, &[]).unwrap();
        report.compared.into_iter().map(|c| (c.finding.key, c.status)).collect()
    };
    assert!(unresolved(&Spec::Head).is_empty() && unresolved(&Spec::Staged).is_empty());
    assert!(unresolved(&Spec::Worktree).is_empty());

    std::fs::remove_file(d.join("src/b.ts")).unwrap();
    std::fs::remove_file(d.join("src/style.css")).unwrap();
    let want = ["b", "style.css"].map(|f| (format!("unresolved:src/a.ts:src/{f}"), Status::New));
    assert_eq!(unresolved(&Spec::Worktree), want);
    git(d, &["add", "src"]);
    assert_eq!(unresolved(&Spec::Staged), want);
}

#[test]
fn a_recorded_base_knows_generated_files_too() {
    let tmp = tempfile::tempdir().unwrap();
    let d = tmp.path();
    git(d, &["init", "-q", "-b", "main"]);
    put(d, ".gitignore", "*.gen.ts\n");
    put(d, "src/a.ts", "import './routes.gen';\nimport './gone';\n");
    git(d, &["add", "."]);
    git(d, &["commit", "-q", "-m", "base"]);
    let engine = Engine::open(d).unwrap();
    let compared = || -> Vec<(String, Status)> {
        let report = engine.check(&Spec::Head, &Spec::Worktree, &[]).unwrap();
        report.compared.into_iter().map(|c| (c.finding.key, c.status)).collect()
    };
    let gone = ("unresolved:src/a.ts:src/gone".to_string(), Status::Unchanged);
    assert_eq!(compared(), std::slice::from_ref(&gone));
    let recorded = engine.record("HEAD").unwrap();
    assert_eq!(compared(), std::slice::from_ref(&gone), "a recorded base changes no result");
    for set in engine.recorded("HEAD").unwrap().into_iter().chain([recorded]) {
        assert_eq!(set.findings.iter().map(|f| &f.key).collect::<Vec<_>>(), [&gone.0]);
    }

    put(d, ".gitignore", "");
    let both = [gone, ("unresolved:src/a.ts:src/routes.gen".to_string(), Status::Unchanged)];
    assert_eq!(compared(), both, "the ignore rules of now count for both sides");
}
