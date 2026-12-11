//! The daemon over a temporary git repository: requests, pushed events, worktrees, stop.

use std::path::Path;
use std::process::Command;
use std::sync::mpsc;
use std::thread;
use std::time::{Duration, Instant};

use archagent_core::delivery::Extent;
use archagent_daemon::protocol::{CheckParams, Event, Notice, WatchParams, WorktreeState};
use archagent_daemon::{Client, DaemonError, Options, build_id, serve, socket_path};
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

fn wait_for<T>(what: &str, mut f: impl FnMut() -> Option<T>) -> T {
    let start = Instant::now();
    while start.elapsed() < Duration::from_secs(15) {
        if let Some(v) = f() {
            return v;
        }
        thread::sleep(Duration::from_millis(50));
    }
    panic!("timed out waiting for {what}");
}

fn findings(n: Notice) -> Option<Event> {
    match n {
        Notice::FindingsChanged(e) => Some(e),
        Notice::ViewClosed(_) => None,
    }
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

#[test]
fn serves_checks_pushes_events_and_tracks_worktrees() {
    let tmp = tempfile::tempdir().unwrap();
    let d = tmp.path();
    git(d, &["init", "-q", "-b", "main"]);
    put(d, "archagent.toml", CONFIG);
    put(d, "src/domain/order.ts", "export const order = 1;\n");
    put(d, "src/infra/db.ts", "import { order } from '../domain/order';\nexport const db = order;\n");
    git(d, &["add", "archagent.toml", "src"]);
    git(d, &["commit", "-q", "-m", "base"]);

    let dir = d.to_path_buf();
    let opts = Options { idle: Duration::from_secs(120), quiescence: Duration::from_millis(150), ..Options::default() };
    let server = thread::spawn(move || serve(&dir, opts));
    let mut client = wait_for("the socket", || Client::for_dir(d).ok());

    let status = client.status().unwrap();
    assert_eq!((status.build.as_str(), status.worktrees.len()), (build_id(), 1));
    assert!(status.workers > 0 && status.queue_capacity >= status.workers);
    assert!((1..=status.workers).contains(&status.limit), "limit {} of {}", status.limit, status.workers);
    let params = CheckParams {
        dir: d.into(),
        range: vec![],
        extent: Some(Extent::Change),
        budget: None,
        page: 1,
        accept: vec![],
        view: None,
        session: None,
    };
    let out: CheckOutput = client.call("check.run", &params).unwrap();
    assert!(!out.selection.fails);

    for _ in 0..5 {
        put(d, "archagent.toml", "[[layer");
        assert!(client.call::<_, CheckOutput>("check.run", &params).is_err(), "the rules before this change are used");
        put(d, "archagent.toml", CONFIG);
        client.call::<_, CheckOutput>("check.run", &params).unwrap();
    }

    let (tx, rx) = mpsc::channel::<Event>();
    let watcher = Client::for_dir(d).unwrap();
    thread::spawn(move || watcher.watch(&WatchParams::default(), |n| findings(n).is_none_or(|e| tx.send(e).is_ok())));
    wait_for("the first check", || client.status().ok()?.worktrees[0].summary.clone());
    wait_for("the subscriber", || (client.status().ok()?.subscribers == 1).then_some(()));

    put(d, "src/domain/leak.ts", "import { db } from '../infra/db';\n");
    let event = rx.recv_timeout(Duration::from_secs(15)).expect("an event for the violation");
    assert!(event.fails);
    assert_eq!(event.appeared[0].finding.key, "layers:src/domain/leak.ts:src/infra/db.ts");

    std::fs::remove_file(d.join("src/domain/leak.ts")).unwrap();
    let event = rx.recv_timeout(Duration::from_secs(15)).expect("an event for the fix");
    assert_eq!((event.appeared.len(), event.cleared.len(), event.fails), (0, 1, false));

    let (tx, rx) = mpsc::channel::<Event>();
    let late = Client::for_dir(d).unwrap();
    let since = WatchParams { since: Some(event.seq - 2), ..WatchParams::default() };
    thread::spawn(move || late.watch(&since, |n| findings(n).is_none_or(|e| tx.send(e).is_ok())));
    let replayed: Vec<_> =
        (0..2).map(|_| rx.recv_timeout(Duration::from_secs(15)).expect("a replayed event")).collect();
    let seqs: Vec<_> = replayed.iter().map(|e| (e.seq, e.fails, e.missed)).collect();
    assert_eq!(seqs, [(event.seq - 1, true, 0), (event.seq, false, 0)]);

    let other = tempfile::tempdir().unwrap();
    let wt = other.path().join("wt");
    git(d, &["worktree", "add", "-q", wt.to_str().unwrap(), "-b", "other"]);
    let list: Vec<WorktreeState> = client.call("worktree.list", &json!({})).unwrap();
    assert_eq!(list.len(), 2);
    assert!(list.iter().any(|w| w.branch.as_deref() == Some("other")));

    let socket = socket_path(&std::fs::canonicalize(d.join(".git")).unwrap());
    let _: Value = client.call("daemon.stop", &json!({})).unwrap();
    server.join().unwrap().unwrap();
    assert!(!socket.exists());
}

#[test]
fn one_daemon_per_repository_and_a_stale_socket_is_replaced() {
    let tmp = tempfile::tempdir().unwrap();
    let d = tmp.path();
    git(d, &["init", "-q", "-b", "main"]);
    put(d, "archagent.toml", CONFIG);
    git(d, &["add", "archagent.toml"]);
    git(d, &["commit", "-q", "-m", "base"]);
    let socket = socket_path(&std::fs::canonicalize(d.join(".git")).unwrap());
    std::fs::create_dir_all(socket.parent().unwrap()).unwrap();
    drop(std::os::unix::net::UnixListener::bind(&socket).unwrap());

    let (dir, opts) = (d.to_path_buf(), Options { idle: Duration::from_secs(120), ..Options::default() });
    let server = thread::spawn(move || serve(&dir, opts));
    let mut client = wait_for("the socket", || Client::for_dir(d).ok());
    let second = serve(d, Options::default());
    assert!(matches!(second, Err(DaemonError::AlreadyRunning(_))), "{second:?}");
    assert!(client.status().is_ok(), "the second daemon left the first one's socket alone");

    let _: Value = client.call("daemon.stop", &json!({})).unwrap();
    server.join().unwrap().unwrap();
    assert!(!socket.exists());
}

#[test]
fn long_socket_paths_move_to_the_temp_dir() {
    let deep = Path::new("/x").join("y".repeat(120));
    let p = socket_path(&deep);
    assert!(p.starts_with(std::env::temp_dir()), "{}", p.display());
    assert_eq!(socket_path(Path::new("/r/.git")), Path::new("/r/.git/archagent/daemon.sock"));
}
