//! Claims end to end: overlap on files, subagents share their parent's claims, lapses on release or end,
//! and checks that touch another session's files.

use std::path::Path;
use std::process::Command;
use std::thread;
use std::time::{Duration, Instant};

use archagent_core::runtime::ViewSettings;
use archagent_daemon::protocol::{
    CheckParams, Claim, ClaimParams, Claimed, FindingsParams, IdsParams, ListParams, RegisterParams, Session,
    SessionParams, View, ViewOpenParams,
};
use archagent_daemon::{Client, DaemonError, Options, serve};
use archagent_engine::CheckOutput;
use serde_json::{Value, json};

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
[[layer]]
name = "domain"
paths = ["src/domain/**"]

[[context]]
name = "shop"
paths = ["src/**"]

[[context]]
name = "shipping"
paths = ["src/shipping/**"]
"#;

fn session(client: &mut Client, d: &Path, parent: Option<&str>) -> String {
    let p = RegisterParams { dir: d.into(), parent: parent.map(Into::into), ..RegisterParams::default() };
    client.call::<_, Session>("session.register", &p).unwrap().id
}

fn acquire(client: &mut Client, d: &Path, session: &str, scope: &str, force: bool) -> Claimed {
    let p = ClaimParams {
        dir: d.into(),
        session: Some(session.into()),
        scope: scope.into(),
        force,
        ..ClaimParams::default()
    };
    client.call("claim.acquire", &p).unwrap()
}

fn live(client: &mut Client) -> Vec<String> {
    client.call::<_, Vec<Claim>>("claim.list", &ListParams { all: false }).unwrap().into_iter().map(|c| c.id).collect()
}

type Server = thread::JoinHandle<Result<(), DaemonError>>;

/// Commits the sample files on `main` and serves the repository.
fn start(d: &Path) -> (Server, Client) {
    git(d, &["init", "-q", "-b", "main"]);
    put(d, "archagent.toml", CONFIG);
    put(d, "src/domain/order.ts", "export const order = 1;\n");
    put(d, "src/infra/db.ts", "export const db = 1;\n");
    put(d, "src/shipping/box.ts", "export const box = 1;\n");
    put(d, "packages/ui/package.json", "{\"name\": \"ui\"}");
    put(d, "packages/ui/button.ts", "export const button = 1;\n");
    git(d, &["add", "archagent.toml", "src", "packages"]);
    git(d, &["commit", "-q", "-m", "base"]);

    let dir = d.to_path_buf();
    let server = thread::spawn(move || serve(&dir, Options { idle: Duration::from_secs(120), ..Options::default() }));
    let start = Instant::now();
    loop {
        match Client::for_dir(d) {
            Ok(c) => break (server, c),
            Err(_) if start.elapsed() < Duration::from_secs(15) => thread::sleep(Duration::from_millis(50)),
            Err(e) => panic!("no daemon: {e}"),
        }
    }
}

/// The claim notices of a check by `session` in `dir`.
fn noted(client: &mut Client, dir: &Path, session: Option<&str>, range: &[&str], view: Option<&str>) -> Vec<String> {
    let params = CheckParams {
        dir: dir.into(),
        range: range.iter().map(|r| r.to_string()).collect(),
        extent: None,
        budget: None,
        page: 1,
        accept: vec![],
        view: view.map(Into::into),
        session: session.map(Into::into),
    };
    let out: CheckOutput = client.call("check.run", &params).unwrap();
    assert!(!out.selection.fails, "a claim never fails a check");
    out.notices.into_iter().filter(|n| n.module == "claim").map(|n| n.message).collect()
}

#[test]
fn a_check_names_touched_files_that_another_session_claims() {
    let (tmp, other) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let (d, w) = (tmp.path(), other.path().join("feat"));
    let (server, mut client) = start(d);
    git(d, &["worktree", "add", "-q", "-b", "feat", w.to_str().unwrap()]);
    let (a, b) = (session(&mut client, d, None), session(&mut client, &w, None));
    let sub = session(&mut client, d, Some(&a));
    assert!(acquire(&mut client, d, &a, "context:shipping", false).claim.is_some());
    assert!(noted(&mut client, &w, Some(&b), &[], None).is_empty(), "nothing is touched yet");

    put(&w, "src/shipping/box.ts", "export const box = 2;\n");
    put(&w, "src/shipping/label.ts", "export const label = 1;\n");
    put(&w, "src/domain/order.ts", "export const order = 2;\n");
    let expected =
        "session 1 claims context:shipping (c1), and this change touches src/shipping/box.ts, src/shipping/label.ts";
    assert_eq!(noted(&mut client, &w, Some(&b), &[], None), [expected]);
    assert_eq!(noted(&mut client, &w, None, &[], None), [expected], "a caller without a session");
    assert_eq!(noted(&mut client, &w, Some("99"), &[], None), [expected], "a stale session ID");
    for own in [&a, &sub] {
        assert!(noted(&mut client, &w, Some(own), &[], None).is_empty());
    }
    let next = FindingsParams { dir: w.clone(), session: Some(b.clone()), ..FindingsParams::default() };
    let next: CheckOutput = client.call("findings.next", &next).unwrap();
    assert_eq!(next.notices[0].message, expected);

    let open = ViewOpenParams {
        dir: w.clone(),
        session: Some(b.clone()),
        settings: ViewSettings { paths: vec!["src/domain/**".into()], ..ViewSettings::default() },
        ..ViewOpenParams::default()
    };
    let view: View = client.call("view.open", &open).unwrap();
    assert!(noted(&mut client, &w, None, &[], Some(&view.id)).is_empty(), "outside the view");

    std::fs::remove_file(w.join("src/shipping/box.ts")).unwrap();
    git(&w, &["add", "src"]);
    git(&w, &["commit", "-q", "-m", "feat"]);
    assert_eq!(noted(&mut client, &w, Some(&b), &["main...HEAD"], None), [expected], "a deleted file counts");
    assert!(noted(&mut client, &w, Some(&b), &["main..feat"], None).is_empty(), "a named revision is not this work");

    put(d, "src/shipping/box.ts", "export const box = 3;\n");
    assert!(noted(&mut client, d, None, &[], None).is_empty(), "the claim was made in this worktree");
    let c = session(&mut client, d, None);
    let shared = noted(&mut client, d, Some(&c), &[], None);
    assert!(shared[0].ends_with("src/shipping/box.ts; it uses this worktree too, so the edit may be its own"));

    let _: Value = client.call("daemon.stop", &json!({})).unwrap();
    server.join().unwrap().unwrap();
}

#[test]
fn a_check_names_a_symbol_it_uses_that_a_session_elsewhere_claims() {
    let (tmp, other) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let (d, w) = (tmp.path(), other.path().join("feat"));
    let (server, mut client) = start(d);
    git(d, &["worktree", "add", "-q", "-b", "feat", w.to_str().unwrap()]);
    let (a, b) = (session(&mut client, d, None), session(&mut client, &w, None));
    let own = session(&mut client, &w, None);
    assert!(acquire(&mut client, d, &a, "symbol:src/shipping/box.ts#box", false).claim.is_some());
    assert!(acquire(&mut client, &w, &own, "symbol:src/infra/db.ts#db", false).claim.is_some());

    put(&w, "src/shipping/box.ts", "export const box = 1;\nexport const lid = 1;\n");
    assert!(noted(&mut client, &w, Some(&b), &[], None).is_empty(), "another symbol of the file");
    put(&w, "src/domain/order.ts", "import { box } from '../shipping/box';\nexport const order = box;\n");
    put(&w, "src/domain/row.ts", "import { db } from '../infra/db';\nexport const row = db;\n");
    let uses = "session 1 claims symbol:src/shipping/box.ts#box (c1), and this change uses it in src/domain/order.ts";
    assert_eq!(noted(&mut client, &w, Some(&b), &[], None), [uses], "a claim in this worktree is no news");
    assert!(noted(&mut client, &w, Some(&a), &[], None).iter().all(|n| !n.contains("(c1)")), "its own claim");

    let settings = ViewSettings { paths: vec!["src/infra/**".into()], ..ViewSettings::default() };
    let open = ViewOpenParams { dir: w.clone(), session: Some(b.clone()), settings, ..ViewOpenParams::default() };
    let view: View = client.call("view.open", &open).unwrap();
    assert!(noted(&mut client, &w, None, &[], Some(&view.id)).is_empty(), "outside the view");

    put(&w, "src/shipping/box.ts", "export const box = 2;\n");
    let edits = "session 1 claims symbol:src/shipping/box.ts#box (c1), and this change touches src/shipping/box.ts";
    assert_eq!(noted(&mut client, &w, Some(&b), &[], None), [edits]);

    let _: Value = client.call("daemon.stop", &json!({})).unwrap();
    server.join().unwrap().unwrap();
}

#[test]
fn claims_conflict_on_shared_files_across_sessions_only() {
    let tmp = tempfile::tempdir().unwrap();
    let d = tmp.path();
    let (server, mut client) = start(d);
    let (a, b) = (session(&mut client, d, None), session(&mut client, d, None));
    let sub = session(&mut client, d, Some(&a));

    let first = acquire(&mut client, d, &a, "layer:domain", false);
    assert_eq!((first.claim.as_ref().unwrap().id.as_str(), first.files), ("c1", 1));
    let blocked = acquire(&mut client, d, &b, "src/**/*.ts", false);
    assert!(blocked.claim.is_none());
    assert_eq!(blocked.conflicts[0].files, ["src/domain/order.ts"]);
    assert!(
        acquire(&mut client, d, &sub, "src/domain/order.ts", false).claim.is_some(),
        "a subagent shares its parent's scope"
    );
    assert!(acquire(&mut client, d, &b, "src/infra/**", false).conflicts.is_empty());
    let forced = acquire(&mut client, d, &b, "src/domain/**", true);
    assert!(forced.claim.is_some() && forced.conflicts.len() == 2);
    assert_eq!(live(&mut client), ["c1", "c2", "c3", "c4"]);

    let _: Vec<Claim> = client.call("claim.release", &IdsParams { ids: vec!["c1".into()] }).unwrap();
    let _: Value = client.call("session.end", &SessionParams { id: b }).unwrap();
    assert_eq!(live(&mut client), ["c2"], "released and ended-session claims lapse");
    let unknown =
        ClaimParams { dir: d.into(), session: Some(a.clone()), scope: "layer:app".into(), ..ClaimParams::default() };
    assert!(client.call::<_, Claimed>("claim.acquire", &unknown).is_err());

    let c = session(&mut client, d, None);
    assert_eq!(acquire(&mut client, d, &a, "context:shipping", false).files, 1);
    let shop = acquire(&mut client, d, &c, "context:shop", false);
    assert!(shop.claim.is_none() && shop.conflicts.iter().all(|c| c.claim.id == "c2"), "{:?}", shop.conflicts);
    assert!(acquire(&mut client, d, &c, "src/shipping/**", false).claim.is_none());
    assert_eq!(acquire(&mut client, d, &c, "context:packages/ui", false).files, 2);
    assert!(acquire(&mut client, d, &a, "packages/ui/button.ts", false).claim.is_none());

    let _: Value = client.call("daemon.stop", &json!({})).unwrap();
    server.join().unwrap().unwrap();
}
