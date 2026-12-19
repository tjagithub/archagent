//! Recorded findings in git notes and accepted findings, over temporary git repositories (ADR 16).

use std::path::Path;
use std::process::Command;

use archagent_core::delivery::Extent;
use archagent_engine::{Engine, Report, TRAILER};
use archagent_snapshot::{NOTES_REF, Spec};

fn git(dir: &Path, args: &[&str]) -> String {
    let out = Command::new("git")
        .current_dir(dir)
        .args(["-c", "user.name=t", "-c", "user.email=t@example.invalid", "-c", "commit.gpgsign=false"])
        .args(args)
        .output()
        .unwrap();
    assert!(out.status.success(), "git {args:?}: {}", String::from_utf8_lossy(&out.stderr));
    String::from_utf8_lossy(&out.stdout).trim().to_string()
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
const ALLOW_TRAILERS: &str = "\n[check]\naccept_trailers = true\n";

fn repo(extra: &str) -> tempfile::TempDir {
    let tmp = tempfile::tempdir().unwrap();
    let d = tmp.path();
    git(d, &["init", "-q", "-b", "main"]);
    put(d, "archagent.toml", &format!("{CONFIG}{extra}"));
    put(d, "src/domain/file1.ts", "export const FOOBAR = 0;\n");
    put(d, "src/infra/db.ts", "import { FOOBAR } from '../domain/file1';\nexport const db = FOOBAR;\n");
    git(d, &["add", "."]);
    git(d, &["commit", "-q", "-m", "base"]);
    git(d, &["checkout", "-q", "-b", "feature"]);
    tmp
}

/// Domain imports infra: one new enforced finding. Returns its key.
fn violate(d: &Path) -> String {
    put(d, "src/domain/order.ts", "import { db } from '../infra/db';\nexport const order = db;\n");
    let report = check(&Engine::open(d).unwrap(), &[]);
    report.compared.iter().find(|c| c.fails()).expect("a failing finding").finding.key.clone()
}

fn check(engine: &Engine, accept: &[String]) -> Report {
    engine.check(&Spec::Base, &Spec::Worktree, accept).unwrap()
}

#[test]
fn a_recorded_base_is_reused_only_by_the_same_build_and_policy() {
    let tmp = repo("");
    let d = tmp.path();
    let engine = Engine::open(d).unwrap();
    engine.record("HEAD").unwrap();
    violate(d);
    let report = check(&engine, &[]);
    assert!(report.original.ends_with("(recorded)"), "{}", report.original);
    let sel = report.select(Extent::Change, 0, 1);
    assert!(sel.fails && sel.summary.new == 1, "{:?}", sel.summary);
    assert!(engine.recorded("HEAD").unwrap().iter().any(|r| r.current));

    put(d, "archagent.toml", &format!("{CONFIG}\n# another policy\n"));
    let other = Engine::open(d).unwrap();
    assert!(!check(&other, &[]).original.contains("recorded"));
    assert!(other.recorded("HEAD").unwrap().iter().all(|r| !r.current));
}

#[test]
fn an_accepted_key_passes_and_names_its_source() {
    let tmp = repo("");
    let d = tmp.path();
    let key = violate(d);
    let report = check(&Engine::open(d).unwrap(), &[key.clone(), "layers:no-such-key".into()]);
    let sel = report.select(Extent::Change, 0, 1);
    assert!(!sel.fails);
    assert_eq!(sel.summary.accepted, 1);
    let accepted = report.compared.iter().find(|c| c.finding.key == key).unwrap();
    assert_eq!(accepted.accepted, vec!["--accept".to_string()]);
    assert!(report.notices.iter().any(|n| n.message.starts_with("layers:no-such-key")), "{:?}", report.notices);
}

#[test]
fn trailers_accept_only_when_the_base_allows_them() {
    // (config at the base, config the change commits, whether the check fails)
    let cases = [("", None, true), (ALLOW_TRAILERS, None, false), ("", Some(ALLOW_TRAILERS), true)];
    for (base, changed, fails) in cases {
        let tmp = repo(base);
        let d = tmp.path();
        let key = violate(d);
        if let Some(extra) = changed {
            put(d, "archagent.toml", &format!("{CONFIG}{extra}"));
        }
        git(d, &["add", "."]);
        git(d, &["commit", "-q", "-m", &format!("order\n\n{TRAILER}: {key}")]);
        let report = check(&Engine::open(d).unwrap(), &[]);
        assert_eq!(report.select(Extent::Change, 0, 1).fails, fails, "base {base:?}, changed {changed:?}");
        let c = report.compared.iter().find(|c| c.finding.key == key).unwrap();
        assert_eq!(c.accepted.iter().any(|s| s.starts_with(TRAILER)), !fails);
    }
}

#[test]
fn notes_push_without_losing_a_concurrent_writer() {
    let remote = tempfile::tempdir().unwrap();
    git(remote.path(), &["init", "-q", "--bare"]);
    let url = remote.path().to_str().unwrap();
    let a = repo("");
    git(a.path(), &["remote", "add", "origin", url]);
    git(a.path(), &["push", "-q", "origin", "main"]);
    let clone = |name: &str| {
        let parent = tempfile::tempdir().unwrap();
        git(parent.path(), &["clone", "-q", url, name]);
        parent
    };
    let b = clone("b");
    let bd = b.path().join("b");
    let ea = Engine::open(a.path()).unwrap();
    assert!(!ea.repo.fetch_notes("origin").unwrap(), "the remote has no notes yet");

    put(&bd, "src/domain/more.ts", "export const MORE = 1;\n");
    git(&bd, &["add", "."]);
    git(&bd, &["commit", "-q", "-m", "more"]);
    let eb = Engine::open(&bd).unwrap();
    let (ra, rb) = (ea.record("main").unwrap(), eb.record("HEAD").unwrap());
    ea.repo.push_notes("origin").unwrap();
    eb.repo.push_notes("origin").unwrap();

    let c = clone("c");
    let ec = Engine::open(&c.path().join("c")).unwrap();
    assert!(ec.repo.fetch_notes("origin").unwrap());
    assert!(ec.recorded(&ra.commit).unwrap().iter().any(|r| r.current), "a's record survived b's push");
    assert!(ec.repo.note(&rb.commit).is_some(), "b's record arrived in {NOTES_REF}");
}

#[test]
fn a_set_of_another_build_is_listed_but_not_reused() {
    let tmp = repo("");
    let engine = Engine::open(tmp.path()).unwrap();
    let set = engine.record("HEAD").unwrap();
    let note = engine.repo.note(&set.commit).unwrap();
    engine.repo.set_note(&set.commit, &note.replace(&set.tool, "0.0.0-other")).unwrap();
    let listed = engine.recorded("HEAD").unwrap();
    assert_eq!(listed.iter().map(|r| (r.tool.as_str(), r.current)).collect::<Vec<_>>(), [("0.0.0-other", false)]);
    assert!(!check(&engine, &[]).original.contains("recorded"));
}
