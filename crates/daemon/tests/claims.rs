//! Claims end to end: overlap on files, subagents share their parent's claims, lapses on release or end.

use std::path::Path;
use std::process::Command;
use std::thread;
use std::time::{Duration, Instant};

use archagent_daemon::protocol::{
    Claim, ClaimParams, Claimed, IdsParams, ListParams, RegisterParams, Session, SessionParams,
};
use archagent_daemon::{Client, Options, serve};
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

#[test]
fn claims_conflict_on_shared_files_across_sessions_only() {
    let tmp = tempfile::tempdir().unwrap();
    let d = tmp.path();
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
    let mut client = loop {
        match Client::for_dir(d) {
            Ok(c) => break c,
            Err(_) if start.elapsed() < Duration::from_secs(15) => thread::sleep(Duration::from_millis(50)),
            Err(e) => panic!("no daemon: {e}"),
        }
    };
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
