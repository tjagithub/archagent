//! The engine over a temporary git repository: baselines, recorded sets and the policy it was opened with.

mod support;

use archagent_core::Status;
use archagent_engine::{Engine, EngineError, Request};
use archagent_snapshot::Spec;
use proptest::prelude::*;
use support::{CONFIG, ORDER, git, put, repo};

fn statuses(engine: &Engine, original: &Spec) -> Vec<(String, Status)> {
    let report = engine.check(original, &Spec::Worktree, &[]).unwrap();
    report.compared.into_iter().map(|c| (c.finding.key, c.status)).collect()
}

/// A domain file that imports infra: one layer break per file.
fn violation(n: usize) -> (String, String) {
    (format!("src/domain/v{n}.ts"), format!("layers:src/domain/v{n}.ts:src/infra/db.ts"))
}

/// Text of break `n`, unlike the others: two breaks with one text would count as a move.
fn unique(n: usize) -> String {
    let own: String = (0..12).map(|i| format!("export const v{n}_{i} = {i};\n")).collect();
    format!("{ORDER}{own}")
}

#[test]
fn only_new_or_worse_findings_fail() {
    let breaks = proptest::collection::btree_set(0..5usize, 0..4);
    proptest!(ProptestConfig::with_cases(12), |(base in breaks.clone(), now in breaks)| {
        let tmp = repo(CONFIG);
        let d = tmp.path();
        for n in &base {
            put(d, &violation(*n).0, &unique(*n));
        }
        git(d, &["add", "."]);
        git(d, &["commit", "-q", "--allow-empty", "-m", "base breaks"]);
        for n in base.difference(&now) {
            std::fs::remove_file(d.join(violation(*n).0)).unwrap();
        }
        for n in now.difference(&base) {
            put(d, &violation(*n).0, &unique(*n));
        }
        let engine = Engine::open(d).unwrap();
        let report = engine.check(&Spec::Head, &Spec::Worktree, &[]).unwrap();
        let of = |s: Status| -> Vec<String> {
            report.compared.iter().filter(|c| c.status == s).map(|c| c.finding.key.clone()).collect()
        };
        let keys = |ns: Vec<&usize>| ns.into_iter().map(|n| violation(*n).1).collect::<Vec<_>>();
        prop_assert_eq!(of(Status::New), keys(now.difference(&base).collect()));
        prop_assert_eq!(of(Status::Unchanged), keys(now.intersection(&base).collect()));
        prop_assert_eq!(of(Status::Resolved), keys(base.difference(&now).collect()));
        let failing: Vec<_> = report.compared.iter().filter(|c| c.fails()).map(|c| c.finding.key.clone()).collect();
        prop_assert_eq!(failing, of(Status::New));
    });
}

const COMPLEX: &str = "[modules]\ncomplexity = { level = \"enforce\", max_cognitive = 1 }\n";

fn nested(depth: usize) -> String {
    let open: String = (0..depth).map(|i| format!("if (n > {i}) {{ ")).collect();
    format!("export function f(n: number) {{ {open}return n;{} }}\n", " }".repeat(depth))
}

#[test]
fn a_worse_metric_fails_and_a_better_one_passes() {
    let tmp = repo(COMPLEX);
    let d = tmp.path();
    put(d, "src/a.ts", &nested(3));
    git(d, &["add", "."]);
    git(d, &["commit", "-q", "-m", "complex"]);
    let engine = Engine::open(d).unwrap();
    let check = |depth| {
        put(d, "src/a.ts", &nested(depth));
        let r = engine.check(&Spec::Head, &Spec::Worktree, &[]).unwrap();
        r.compared.into_iter().map(|c| (c.status, c.fails())).collect::<Vec<_>>()
    };
    assert_eq!(check(4), [(Status::Worsened, true)]);
    assert_eq!(check(3), [(Status::Unchanged, false)]);
    assert_eq!(check(2), [(Status::Improved, false)]);
}

#[test]
fn a_recorded_set_with_a_line_missing_is_not_reused() {
    let tmp = repo(CONFIG);
    let d = tmp.path();
    put(d, &violation(0).0, ORDER);
    put(d, &violation(1).0, ORDER);
    git(d, &["add", "."]);
    git(d, &["commit", "-q", "-m", "breaks"]);
    let engine = Engine::open(d).unwrap();
    let recorded = engine.record("HEAD").unwrap();
    assert_eq!(recorded.findings.len(), 2);
    assert!(engine.check(&Spec::Head, &Spec::Worktree, &[]).unwrap().original.ends_with("(recorded)"));

    let note = engine.repo.note(&recorded.commit).unwrap();
    let cut: Vec<&str> = note.lines().filter(|l| !l.contains("v1.ts")).collect();
    engine.repo.set_note(&recorded.commit, &cut.join("\n")).unwrap();
    assert!(engine.recorded("HEAD").unwrap().is_empty(), "an incomplete set is no set");
    let report = engine.check(&Spec::Head, &Spec::Worktree, &[]).unwrap();
    assert!(!report.original.contains("recorded"), "{}", report.original);
    assert!(report.compared.iter().all(|c| c.status == Status::Unchanged));
}

#[test]
fn recording_twice_keeps_one_set() {
    let tmp = repo(CONFIG);
    let d = tmp.path();
    let engine = Engine::open(d).unwrap();
    assert!(engine.recorded("HEAD").unwrap().is_empty());
    let first = engine.record("HEAD").unwrap();
    let note = engine.repo.note(&first.commit).unwrap();
    engine.record("HEAD").unwrap();
    assert_eq!(engine.repo.note(&first.commit).unwrap(), note, "recording is idempotent");
    assert_eq!(engine.recorded("main").unwrap().len(), 1);
    assert!(matches!(engine.record("no-such-rev"), Err(EngineError::Snapshot(_))));
}

#[test]
fn an_engine_is_current_while_its_policy_text_stays() {
    let tmp = repo(CONFIG);
    let d = tmp.path();
    let engine = Engine::open(d).unwrap();
    assert!(engine.is_current());
    put(d, "archagent.toml", &format!("{CONFIG}# more\n"));
    assert!(!engine.is_current());
    put(d, "archagent.toml", CONFIG);
    assert!(engine.is_current(), "the same text again");
}

#[test]
fn bad_ranges_and_places_are_errors() {
    let tmp = repo(CONFIG);
    let engine = Engine::open(tmp.path()).unwrap();
    let req = Request { range: vec!["a".into(), "b".into(), "c".into()], page: 1, ..Request::default() };
    assert!(matches!(engine.run(&req, None), Err(EngineError::Range(_))));
    let outside = tempfile::tempdir().unwrap();
    assert!(matches!(Engine::open(outside.path()), Err(EngineError::Snapshot(_))));
}

#[test]
fn run_counts_the_changed_files_the_rules_read() {
    let tmp = repo(CONFIG);
    let d = tmp.path();
    put(d, "src/domain/order.ts", ORDER);
    put(d, "notes.md", "a document\n");
    put(d, "notes.txt", "read by no rule\n");
    let engine = Engine::open(d).unwrap();
    let out = engine.run(&Request { page: 1, ..Request::default() }, None).unwrap();
    assert_eq!((out.files, out.failing()), (2, 1));
    assert_eq!(statuses(&engine, &Spec::Base), [("layers:src/domain/order.ts:src/infra/db.ts".into(), Status::New)]);
    assert!(engine.since("HEAD").unwrap().is_empty(), "the default range");
}
