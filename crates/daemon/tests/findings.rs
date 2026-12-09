//! Findings delivery end to end: once per recipient, a budget at a time; ack, defer, and the roll-up.

use std::path::Path;
use std::process::Command;
use std::thread;
use std::time::{Duration, Instant};

use archagent_core::delivery::Extent;
use archagent_core::runtime::ViewSettings;
use archagent_daemon::protocol::{
    FindingsParams, MarkParams, RegisterParams, Session, View, ViewIdParams, ViewOpenParams,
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

fn next(client: &mut Client, d: &Path, view: Option<&str>, session: Option<&str>) -> Vec<String> {
    let params = FindingsParams {
        dir: d.into(),
        extent: Some(Extent::Global),
        budget: Some(1),
        view: view.map(Into::into),
        session: session.map(Into::into),
        ..FindingsParams::default()
    };
    let out: CheckOutput = client.call("findings.next", &params).unwrap();
    out.selection.groups.iter().flat_map(|g| &g.findings).map(|c| c.finding.key.clone()).collect()
}

#[test]
fn findings_go_out_once_per_recipient_and_deferred_ones_roll_up() {
    let tmp = tempfile::tempdir().unwrap();
    let d = tmp.path();
    git(d, &["init", "-q", "-b", "main"]);
    put(d, "archagent.toml", CONFIG);
    put(d, "src/infra/db.ts", "export const db = 1;\n");
    put(d, "src/app/old.ts", "import { db } from '../infra/db';\n");
    git(d, &["add", "archagent.toml", "src"]);
    git(d, &["commit", "-q", "-m", "base"]);
    put(d, "src/domain/leak.ts", "import { db } from '../infra/db';\n");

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
    let (new, old) = ("layers:src/domain/leak.ts:src/infra/db.ts", "layers:src/app/old.ts:src/infra/db.ts");

    let s: Session =
        client.call("session.register", &RegisterParams { dir: d.into(), ..RegisterParams::default() }).unwrap();
    assert_eq!(next(&mut client, d, None, Some(&s.id)), [new], "new findings first, one group per call");
    assert_eq!(next(&mut client, d, None, Some(&s.id)), [old]);
    assert!(next(&mut client, d, None, Some(&s.id)).is_empty(), "nothing is sent twice");

    let open = ViewOpenParams {
        dir: d.into(),
        session: Some(s.id.clone()),
        settings: ViewSettings::default(),
        ..ViewOpenParams::default()
    };
    let v: View = client.call("view.open", &open).unwrap();
    let defer = MarkParams {
        keys: vec![old.into()],
        view: Some(v.id.clone()),
        reason: Some("pre-existing".into()),
        ..MarkParams::default()
    };
    let n: usize = client.call("findings.defer", &defer).unwrap();
    assert_eq!(n, 1);
    assert_eq!(next(&mut client, d, Some(&v.id), None), [new], "a view is its own recipient; deferred stays back");
    assert!(next(&mut client, d, Some(&v.id), None).is_empty());

    let closed: Vec<View> = client.call("view.close", &ViewIdParams { id: v.id.clone() }).unwrap();
    assert_eq!(closed[0].rollup.as_ref().unwrap().deferred, [old]);
    let none = MarkParams { keys: vec![new.into()], ..MarkParams::default() };
    assert!(client.call::<_, usize>("findings.ack", &none).is_err(), "a mark needs a recipient");

    let _: Value = client.call("daemon.stop", &json!({})).unwrap();
    server.join().unwrap().unwrap();
}
