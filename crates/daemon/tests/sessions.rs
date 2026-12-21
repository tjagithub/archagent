//! Sessions over the daemon: IDs, subagents, client keys, and a store that outlives the daemon.

use std::path::Path;
use std::process::Command;
use std::thread;
use std::time::{Duration, Instant};

use archagent_daemon::protocol::{ListParams, RegisterParams, Session, SessionParams};
use archagent_daemon::{Client, ClientError, Options, serve};
use archagent_store::EndReason;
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

type Server = thread::JoinHandle<Result<(), archagent_daemon::DaemonError>>;

fn start(d: &Path) -> (Server, Client) {
    start_with(d, Options { idle: Duration::from_secs(120), ..Options::default() })
}

fn start_with(d: &Path, opts: Options) -> (Server, Client) {
    let dir = d.to_path_buf();
    let server = thread::spawn(move || serve(&dir, opts));
    let started = Instant::now();
    loop {
        if let Ok(c) = Client::for_dir(d) {
            return (server, c);
        }
        assert!(started.elapsed() < Duration::from_secs(15), "the daemon did not start");
        thread::sleep(Duration::from_millis(50));
    }
}

fn register(c: &mut Client, dir: &Path, parent: Option<&str>, client: Option<&str>) -> Result<Session, ClientError> {
    let p = RegisterParams {
        dir: dir.into(),
        parent: parent.map(Into::into),
        client: client.map(Into::into),
        ..RegisterParams::default()
    };
    c.call("session.register", &p)
}

fn open_ids(c: &mut Client) -> Vec<String> {
    let list: Vec<Session> = c.call("session.list", &ListParams::default()).unwrap();
    list.into_iter().map(|s| s.id).collect()
}

fn repo() -> tempfile::TempDir {
    let tmp = tempfile::tempdir().unwrap();
    let d = tmp.path();
    git(d, &["init", "-q", "-b", "main"]);
    std::fs::create_dir_all(d.join("src")).unwrap();
    std::fs::write(d.join("src/a.ts"), "export const a = 1;\n").unwrap();
    git(d, &["add", "src"]);
    git(d, &["commit", "-q", "-m", "base"]);
    tmp
}

#[test]
fn sessions_form_a_tree_and_outlive_the_daemon() {
    let tmp = repo();
    let d = tmp.path();
    let (server, mut c) = start(d);
    let top = register(&mut c, d, None, None).unwrap();
    let sub = register(&mut c, &d.join("src"), Some(&top.id), None).unwrap();
    assert_eq!((top.id.as_str(), sub.id.as_str()), ("1", "1.1"));
    assert_eq!(sub.worktree, std::fs::canonicalize(d).unwrap());
    let keyed = register(&mut c, d, None, Some("agent-x")).unwrap();
    assert_eq!(register(&mut c, d, None, Some("agent-x")).unwrap().id, keyed.id);
    assert!(register(&mut c, d, Some("9"), None).is_err(), "an unknown parent is refused");
    let _: Value = c.call("daemon.stop", &json!({})).unwrap();
    server.join().unwrap().unwrap();

    let (server, mut c) = start(d);
    assert_eq!(open_ids(&mut c), ["1", "1.1", "2"]);
    let ended: Vec<String> = c.call("session.end", &SessionParams { id: "1".into() }).unwrap();
    assert_eq!(ended, ["1.1", "1"]);
    assert_eq!(open_ids(&mut c), ["2"]);
    let _: Value = c.call("daemon.stop", &json!({})).unwrap();
    server.join().unwrap().unwrap();
}

#[test]
fn a_new_session_of_a_process_ends_the_older_one() {
    let tmp = repo();
    let d = tmp.path();
    let mut agent = Command::new("sleep").arg("60").spawn().unwrap();
    let (server, mut c) = start(d);
    let on = |client: &str, parent: Option<&str>| RegisterParams {
        dir: d.into(),
        pid: Some(agent.id()),
        client: Some(client.into()),
        parent: parent.map(Into::into),
        ..RegisterParams::default()
    };
    let old: Session = c.call("session.register", &on("one", None)).unwrap();
    let sub: Session = c.call("session.register", &on("sub", Some(&old.id))).unwrap();
    assert_eq!(open_ids(&mut c), ["1", "1.1"], "a subagent shares its parent's process");
    assert_eq!(sub.parent.as_deref(), Some("1"));
    let new: Session = c.call("session.register", &on("two", None)).unwrap();
    assert_eq!(open_ids(&mut c), [new.id.as_str()]);
    let _: Value = c.call("daemon.stop", &json!({})).unwrap();
    server.join().unwrap().unwrap();
    agent.kill().unwrap();
    agent.wait().unwrap();
}

#[test]
fn an_agent_keeps_the_daemon_until_its_process_exits() {
    let tmp = repo();
    let d = tmp.path();
    let mut agent = Command::new("sleep").arg("60").spawn().unwrap();
    let opts = Options { idle: Duration::from_secs(120), linger: Duration::from_millis(300), ..Options::default() };
    let (server, mut c) = start_with(d, opts);
    let p = RegisterParams { dir: d.into(), pid: Some(agent.id()), ..RegisterParams::default() };
    let s: Session = c.call("session.register", &p).unwrap();
    assert!(s.pid_start.is_some(), "the daemon finds the start time");
    drop(c);
    thread::sleep(Duration::from_secs(1));
    assert!(!server.is_finished(), "a live agent keeps the daemon past the linger time");

    agent.kill().unwrap();
    agent.wait().unwrap();
    let exited = Instant::now();
    while !server.is_finished() {
        assert!(exited.elapsed() < Duration::from_secs(10), "the daemon did not stop after the agent exited");
        thread::sleep(Duration::from_millis(50));
    }
    server.join().unwrap().unwrap();

    let (server, mut c) = start(d);
    let all: Vec<Session> = c.call("session.list", &ListParams { all: true }).unwrap();
    assert_eq!(all[0].end_reason, Some(EndReason::ProcessExited));
    let _: Value = c.call("daemon.stop", &json!({})).unwrap();
    server.join().unwrap().unwrap();
}
