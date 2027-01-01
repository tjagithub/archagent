//! A check seen through a runtime view, the levels `view show` lists, and the range and identity of a piece of work.

mod support;

use archagent_core::delivery::Extent;
use archagent_core::runtime::{Resolved, ViewSettings};
use archagent_core::{Level, Status};
use archagent_engine::{Engine, Request};
use archagent_snapshot::Spec;
use support::{CONFIG, ORDER, git, put, repo};

fn view(settings: &ViewSettings) -> Resolved {
    Resolved::new([("v", settings)]).unwrap()
}

#[test]
fn a_view_gives_the_defaults_and_the_request_wins() {
    let tmp = repo(CONFIG);
    let d = tmp.path();
    put(d, "src/domain/order.ts", ORDER);
    git(d, &["add", "."]);
    git(d, &["commit", "-q", "-m", "break"]);
    let engine = Engine::open(d).unwrap();
    let settings =
        ViewSettings { base: Some("HEAD".into()), extent: Some(Extent::Global), budget: Some(7), ..Default::default() };
    let v = view(&settings);

    let p = engine.prepare(&Request::default(), Some(&v)).unwrap();
    assert_eq!((p.extent, p.budget), (Extent::Global, 7));
    assert!(p.report.touched.is_empty(), "the view's base already holds the break");

    let req =
        Request { range: vec!["main".into()], extent: Some(Extent::Change), budget: Some(3), ..Request::default() };
    let p = engine.prepare(&req, Some(&v)).unwrap();
    assert_eq!((p.extent, p.budget), (Extent::Change, 3));
    assert_eq!(p.report.touched.len(), 1, "the request names its own range");

    let p = engine.prepare(&Request::default(), Some(&view(&ViewSettings::default()))).unwrap();
    assert_eq!((p.extent, p.budget), (Extent::default(), engine.policy.budget()), "an empty view changes nothing");
    assert_eq!(p.report.touched.len(), 1);
}

#[test]
fn a_view_raises_levels_on_its_own_paths_only() {
    let tmp = repo(&CONFIG.replace("\"enforce\"", "\"warn\""));
    let d = tmp.path();
    put(d, "src/domain/order.ts", ORDER);
    let engine = Engine::open(d).unwrap();
    let failing = |paths: &str| {
        let raise = [("layers".to_string(), Level::Enforce)].into();
        let settings = ViewSettings { paths: vec![paths.into()], raise, ..Default::default() };
        engine.run(&Request { page: 1, ..Request::default() }, Some(&view(&settings))).unwrap().failing()
    };
    assert_eq!((failing("src/domain/**"), failing("src/infra/**")), (1, 0));
}

#[test]
fn view_show_lists_every_module_at_its_level_for_the_path() {
    let tmp = repo(&format!("{CONFIG}\n[[view]]\nname = \"tests\"\npaths = [\"tests/**\"]\nlayers = \"off\"\n"));
    let engine = Engine::open(tmp.path()).unwrap();
    let layers = |path: &str| {
        let rows = engine.view_show(path);
        assert_eq!(rows.len(), engine.modules().len());
        let row = rows.into_iter().find(|r| r.module == "layers").unwrap();
        (row.level, row.views)
    };
    assert_eq!(layers("src/domain/a.ts"), (Level::Enforce, vec![]));
    assert_eq!(layers("tests/a.ts"), (Level::Off, vec!["tests".to_string()]));
}

#[test]
fn view_show_has_a_row_for_a_finding_name_with_a_level_of_its_own() {
    let set = CONFIG.replace("[modules]", "[modules]\nskipped-headings = \"off\"\nextra-titles = \"warn\"");
    assert_ne!(set, CONFIG);
    let tmp = repo(&set);
    let rows = Engine::open(tmp.path()).unwrap().view_show("a.md");
    let at = rows.iter().position(|r| r.module == "skipped-headings").unwrap();
    assert_eq!((rows[at].level, rows[at - 1].module.as_str()), (Level::Off, "markdown:structure"));
    assert!(!rows.iter().any(|r| r.module == "extra-titles"), "its level is that of its rule");
}

#[test]
fn work_is_known_by_its_files_and_their_text() {
    let tmp = repo(CONFIG);
    let d = tmp.path();
    let engine = Engine::open(d).unwrap();
    let work = || engine.check(&Spec::Base, &Spec::Worktree, &[]).unwrap().work();
    let clean = work();
    put(d, "src/a.ts", "export const a = 1;\n");
    let added = work();
    put(d, "src/a.ts", "export const a = 2;\n");
    let edited = work();
    std::fs::rename(d.join("src/a.ts"), d.join("src/b.ts")).unwrap();
    let renamed = work();
    std::fs::remove_file(d.join("src/b.ts")).unwrap();
    assert_eq!(work(), clean, "undone work is no work");
    std::fs::remove_file(d.join("src/infra/db.ts")).unwrap();
    let all = [clean, added, edited, renamed, work()];
    assert_eq!(all.iter().collect::<std::collections::BTreeSet<_>>().len(), all.len(), "{all:?}");
}

#[test]
fn work_committed_to_the_target_is_checked_from_its_start() {
    let tmp = repo(CONFIG);
    let d = tmp.path();
    git(d, &["checkout", "-q", "main"]);
    let start = git(d, &["rev-parse", "HEAD"]);
    put(d, "src/domain/order.ts", ORDER);
    git(d, &["add", "."]);
    git(d, &["commit", "-q", "-m", "break on main"]);
    let engine = Engine::open(d).unwrap();
    let range = engine.since(&start).unwrap();
    assert_eq!(range, [start]);
    let failing = |range| engine.run(&Request { range, page: 1, ..Request::default() }, None).unwrap().failing();
    assert_eq!((failing(range), failing(vec![])), (1, 0));
}

#[test]
fn a_repository_without_commits_is_checked_against_nothing() {
    let tmp = tempfile::tempdir().unwrap();
    let d = tmp.path();
    git(d, &["init", "-q", "-b", "main"]);
    put(d, "archagent.toml", CONFIG);
    put(d, "src/domain/order.ts", ORDER);
    put(d, "src/infra/db.ts", "export const db = 1;\n");
    let engine = Engine::open(d).unwrap();
    let key = "layers:src/domain/order.ts:src/infra/db.ts".to_string();
    let report = engine.check(&Spec::Base, &Spec::Worktree, std::slice::from_ref(&key)).unwrap();
    let c = report.compared.iter().find(|c| c.finding.key == key).unwrap();
    assert_eq!((c.status, c.accepted.as_slice()), (Status::New, ["--accept".to_string()].as_slice()));
    assert!(engine.since("HEAD").unwrap().is_empty());
    assert!(engine.record("HEAD").is_err() && engine.recorded("HEAD").is_err(), "there is no commit to write on");
}
