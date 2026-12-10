//! Runtime views end to end: open, check through, nest, close with a roll-up, and close with the session.

use std::path::Path;
use std::process::Command;
use std::thread;
use std::time::{Duration, Instant};

use archagent_core::Level;
use archagent_core::runtime::ViewSettings;
use archagent_daemon::protocol::{
    CheckParams, Notice, RegisterParams, Session, View, ViewIdParams, ViewOpenParams, WatchParams,
};
use archagent_daemon::{Client, Options, serve};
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
[modules]
layers = "warn"

[[layer]]
name = "domain"
paths = ["src/domain/**"]

[[layer]]
name = "app"
paths = ["src/app/**"]

[[layer]]
name = "infra"
paths = ["src/infra/**"]
"#;

fn check(client: &mut Client, d: &Path, view: Option<&str>) -> Result<CheckOutput, archagent_daemon::ClientError> {
    let params = CheckParams {
        dir: d.into(),
        range: vec![],
        extent: None,
        budget: Some(0),
        page: 1,
        accept: vec![],
        view: view.map(Into::into),
        session: None,
    };
    client.call("check.run", &params)
}

fn open(client: &mut Client, d: &Path, parent: Option<&str>, session: Option<&str>, settings: ViewSettings) -> View {
    let params =
        ViewOpenParams { dir: d.into(), parent: parent.map(Into::into), session: session.map(Into::into), settings };
    client.call("view.open", &params).unwrap()
}

#[test]
fn views_narrow_raise_nest_and_roll_up() {
    let tmp = tempfile::tempdir().unwrap();
    let d = tmp.path();
    git(d, &["init", "-q", "-b", "main"]);
    put(d, "archagent.toml", CONFIG);
    put(d, "src/infra/db.ts", "export const db = 1;\n");
    git(d, &["add", "archagent.toml", "src"]);
    git(d, &["commit", "-q", "-m", "base"]);
    put(d, "src/domain/leak.ts", "import { db } from '../infra/db';\n");
    put(d, "src/app/leak.ts", "import { db } from '../infra/db';\n");

    let dir = d.to_path_buf();
    let server = thread::spawn(move || serve(&dir, Options { idle: Duration::from_secs(120), ..Options::default() }));
    let start = Instant::now();
    let mut client = loop {
        match Client::for_dir(d) {
            Ok(c) => break c,
            Err(_) if start.elapsed() < Duration::from_secs(15) => thread::sleep(Duration::from_millis(50)),
            Err(e) => panic!("no daemon: {e}"),
        }
    };

    let plain = check(&mut client, d, None).unwrap();
    assert_eq!((plain.selection.summary.new, plain.selection.fails), (2, false), "warn does not fail");

    let session: Session =
        client.call("session.register", &RegisterParams { dir: d.into(), ..RegisterParams::default() }).unwrap();
    let raise = [("layers".to_string(), Level::Enforce)].into();
    let domain = ViewSettings { paths: vec!["src/domain/**".into()], raise, ..ViewSettings::default() };
    let v1 = open(&mut client, d, None, Some(&session.id), domain);
    let seen = check(&mut client, d, Some(&v1.id)).unwrap();
    assert_eq!((seen.selection.summary.new, seen.selection.fails), (1, true), "narrowed and raised");
    let f = &seen.selection.groups[0].findings[0].finding;
    assert_eq!(
        (f.path.as_str(), f.level, f.views.as_slice()),
        ("src/domain/leak.ts", Level::Enforce, &["v1".to_string()][..])
    );

    let app = ViewSettings { paths: vec!["src/app/**".into()], ..ViewSettings::default() };
    let child = open(&mut client, d, Some(&v1.id), None, app);
    assert_eq!((child.id.as_str(), child.session.as_ref()), ("v1.1", Some(&session.id)));
    assert_eq!(check(&mut client, d, Some("v1.1")).unwrap().selection.summary.new, 0, "a child narrows its parent");

    let closed: Vec<View> = client.call("view.close", &ViewIdParams { id: v1.id.clone() }).unwrap();
    let ids: Vec<&str> = closed.iter().map(|v| v.id.as_str()).collect();
    assert_eq!(ids, ["v1.1", "v1"], "children close first");
    let rollup = closed[1].rollup.as_ref().unwrap();
    assert_eq!((rollup.fails, rollup.modules.get("layers")), (true, Some(&1)));
    assert_eq!(closed[1].children[0].id, "v1.1");
    assert!(check(&mut client, d, Some("v1")).is_err(), "a closed view cannot be checked");

    let v2 = open(&mut client, d, None, Some(&session.id), ViewSettings::default());
    let _: Value = client.call("session.end", &json!({ "id": session.id })).unwrap();
    let v2: View = client
        .call::<_, Vec<View>>("view.list", &json!({ "all": true }))
        .unwrap()
        .into_iter()
        .find(|v| v.id == v2.id)
        .unwrap();
    assert_eq!(v2.rollup.unwrap().error.as_deref(), Some("its session ended"));

    let (tx, rx) = std::sync::mpsc::channel();
    let watcher = Client::for_dir(d).unwrap();
    let all = WatchParams { since: Some(0), ..WatchParams::default() };
    thread::spawn(move || {
        watcher.watch(&all, |n| match n {
            Notice::ViewClosed(v) => tx.send(v.view.id).is_ok(),
            Notice::FindingsChanged(_) => true,
        })
    });
    let ids: Vec<String> = (0..3).map(|_| rx.recv_timeout(Duration::from_secs(15)).unwrap()).collect();
    assert_eq!(ids, ["v1.1", "v1", "v2"], "view.closed for each close, replayed from the log");

    let _: Value = client.call("daemon.stop", &json!({})).unwrap();
    server.join().unwrap().unwrap();
}
