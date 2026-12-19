//! Connections over a socket pair: every refusal, and what is left when a client goes away.

use std::cell::RefCell;
use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::UnixStream;
use std::sync::atomic::Ordering;
use std::sync::{Arc, mpsc};
use std::thread::JoinHandle;
use std::time::Duration;

use archagent_broker::Headroom;
use proptest::test_runner::{Config, TestRunner};
use serde_json::{Value, json};

use super::{MAX_CONNECTIONS, accept, connection};
use crate::Options;
use crate::board::Board;
use crate::protocol::*;
use crate::rpc::room;
use crate::state::State;
use crate::tests::repo::{LEAK, Repo, git};

struct Wire {
    write: UnixStream,
    read: BufReader<UnixStream>,
    served: JoinHandle<()>,
}

fn pair() -> (UnixStream, UnixStream) {
    let (ours, theirs) = UnixStream::pair().unwrap();
    ours.set_read_timeout(Some(Duration::from_secs(20))).unwrap();
    (ours, theirs)
}

impl Wire {
    fn new(state: &Arc<State>) -> Self {
        let (write, theirs) = pair();
        let state = state.clone();
        let served = std::thread::spawn(move || connection(&state, theirs));
        Self { read: BufReader::new(write.try_clone().unwrap()), write, served }
    }

    fn line(&mut self) -> Value {
        let mut line = String::new();
        self.read.read_line(&mut line).unwrap();
        serde_json::from_str(&line).unwrap()
    }

    fn call(&mut self, method: &str, params: Value) -> Value {
        writeln!(self.write, "{}", json!({ "jsonrpc": "2.0", "id": 7, "method": method, "params": params })).unwrap();
        let answer = self.line();
        assert_eq!(answer["id"], 7, "{method}: {answer}");
        answer
    }

    /// The error code and message of a call that must fail.
    fn refused(&mut self, method: &str, params: Value) -> (i64, String) {
        let answer = self.call(method, params);
        let code = answer["error"]["code"].as_i64().unwrap_or_else(|| panic!("{method}: {answer}"));
        (code, answer["error"]["message"].as_str().unwrap().to_owned())
    }

    /// Hangs up and waits until the daemon's side ended.
    fn close(self) {
        drop((self.write, self.read));
        self.served.join().unwrap();
    }
}

#[test]
fn a_line_that_is_no_request_is_answered_and_the_connection_goes_on() {
    let r = Repo::new();
    let wire = RefCell::new(Wire::new(&r.state));
    wire.borrow_mut().write.write_all(b"\n \t\n").unwrap();
    let mut runner = TestRunner::new(Config { failure_persistence: None, ..Config::with_cases(64) });
    let ran = runner.run(&"[^\\n\\r]{0,40}", |line| {
        let mut w = wire.borrow_mut();
        writeln!(w.write, "{line}").unwrap();
        if !line.trim().is_empty() {
            let answer = w.line();
            assert_eq!((&answer["id"], &answer["error"]["code"]), (&Value::Null, &PARSE_ERROR.into()), "{line:?}");
        }
        assert_eq!(w.call("daemon.status", json!({}))["result"]["pid"], std::process::id());
        Ok(())
    });
    ran.unwrap();
}

#[test]
fn a_notification_is_done_but_not_answered() {
    let r = Repo::new();
    let mut w = Wire::new(&r.state);
    writeln!(w.write, "{}", json!({ "jsonrpc": "2.0", "method": "no.such" })).unwrap();
    assert!(w.call("daemon.status", json!({}))["result"].is_object(), "the first answer is for the request");
    writeln!(w.write, "{}", json!({ "jsonrpc": "2.0", "method": "daemon.stop" })).unwrap();
    w.close();
    assert!(r.state.is_stopping());
    r.state.stop();
    assert!(r.state.is_stopping(), "a second stop changes nothing");
}

#[test]
fn an_unknown_method_of_each_family_is_refused() {
    let r = Repo::new();
    let mut w = Wire::new(&r.state);
    for method in ["", "nope", "session.nope", "view.nope", "findings.nope", "claim.nope", "check.nope"] {
        let expected = (METHOD_NOT_FOUND, format!("unknown method {method}"));
        assert_eq!(w.refused(method, json!({})), expected);
    }
}

#[test]
fn params_of_the_wrong_type_are_refused_by_every_method_that_reads_them() {
    let r = Repo::new();
    let mut w = Wire::new(&r.state);
    let methods = "check.run claim.acquire claim.list claim.release edit.check events.watch findings.ack \
                   findings.defer findings.hidden findings.next hook.claude module.list session.end session.enter \
                   session.list session.register session.show session.watch view.close view.list view.open view.show";
    for method in methods.split_whitespace() {
        for junk in [Value::Null, json!(1), json!("x"), json!(true)] {
            assert_eq!(w.refused(method, junk.clone()).0, INVALID_PARAMS, "{method} {junk}");
        }
    }
    assert_eq!(r.state.subscribers.count() + r.state.board.get(Board::watchers), 0, "a refused watch is none");
}

#[test]
fn a_request_that_names_nothing_to_work_on_says_what_is_missing() {
    let r = Repo::new();
    let mut w = Wire::new(&r.state);
    let cases = [
        ("findings.ack", json!({ "keys": [], "session": "1" }), "no finding keys"),
        ("findings.next", json!({ "dir": r.dir }), "findings go to a view or a session; give one"),
        ("claim.acquire", json!({ "dir": r.dir, "scope": "src/**" }), "a claim belongs to a session; give one"),
        ("session.watch", json!({ "id": "99" }), "99"),
        ("view.close", json!({ "id": "v99" }), "v99"),
        ("session.register", json!({ "dir": r.dir.join("gone") }), "gone: No such file"),
    ];
    for (method, params, why) in cases {
        let (code, message) = w.refused(method, params);
        assert!(code == INVALID_PARAMS && message.contains(why), "{method}: {code} {message}");
    }
    let outside = tempfile::tempdir().unwrap();
    for method in ["check.run", "events.watch", "module.list"] {
        assert_eq!(w.refused(method, json!({ "dir": outside.path() })).0, ENGINE_ERROR, "{method}");
    }
}

#[test]
fn a_watcher_that_hangs_up_is_forgotten() {
    let r = Repo::new();
    let id = r.session();
    let (mut events, mut session) = (Wire::new(&r.state), Wire::new(&r.state));
    assert_eq!(events.call("events.watch", json!({ "dir": r.dir }))["result"], true);
    assert_eq!(session.call("session.watch", json!({ "id": id }))["result"], true);
    let shown = session.line();
    assert_eq!((&shown["method"], &shown["params"]["session"]), (&"session.state".into(), &json!(id)));
    assert_eq!(r.state.observers(), 2);
    events.close();
    assert_eq!(r.state.observers(), 1);
    session.close();
    assert_eq!(r.state.observers(), 0);
}

#[test]
fn a_client_that_left_before_its_answer_ends_only_its_connection() {
    let r = Repo::new();
    let id = r.session();
    for (method, params) in
        [("daemon.status", json!({})), ("events.watch", json!({})), ("session.watch", json!({ "id": id }))]
    {
        let (mut ours, theirs) = pair();
        writeln!(ours, "{}", json!({ "jsonrpc": "2.0", "id": 1, "method": method, "params": params })).unwrap();
        drop(ours);
        connection(&r.state, theirs);
        assert_eq!(r.state.observers(), 0, "{method}");
    }
}

#[test]
fn a_connection_over_the_limit_is_refused_and_one_below_it_is_served() {
    let r = Repo::new();
    let open = |before: usize| {
        r.state.connections.store(before, Ordering::SeqCst);
        let (mut ours, theirs) = pair();
        accept(&r.state, theirs);
        // The refusing side may have closed already.
        let _ = writeln!(ours, "{}", json!({ "jsonrpc": "2.0", "id": 1, "method": "daemon.status" }));
        let mut line = String::new();
        BufReader::new(ours).read_line(&mut line).unwrap();
        serde_json::from_str::<Value>(&line).unwrap()
    };
    let refused = open(MAX_CONNECTIONS);
    assert_eq!(refused["error"], json!({ "code": BUSY, "message": "too many connections" }));
    assert_eq!(r.state.connections.load(Ordering::SeqCst), MAX_CONNECTIONS, "a refused connection is not counted");
    assert_eq!(open(MAX_CONNECTIONS - 1)["result"]["connections"], MAX_CONNECTIONS);
}

#[test]
fn checks_are_refused_while_the_queue_is_full_and_after_it_closed() {
    let r = Repo::with(Options { workers: 1, queue: 1, wait: Duration::ZERO, ..Options::default() });
    let mut w = Wire::new(&r.state);
    let (started, running) = mpsc::channel();
    let (free, held) = mpsc::channel::<()>();
    let job = move || {
        started.send(()).unwrap();
        let _ = held.recv();
    };
    r.state.pool.submit(job).unwrap();
    running.recv().unwrap();
    r.state.pool.submit(|| {}).unwrap();
    let (code, why) = w.refused("check.run", json!({ "dir": r.dir }));
    assert!(code == BUSY && why.ends_with(": 1 checks queued"), "{why}");
    assert!(w.call("daemon.status", json!({}))["result"].is_object(), "control methods still answer");
    r.state.pool.close();
    drop(free);
    assert_eq!(w.refused("check.run", json!({ "dir": r.dir })), (ENGINE_ERROR, "the daemon is stopping".into()));
}

#[test]
fn work_is_refused_only_when_memory_is_known_to_be_low() {
    let at = |mem_free_pct| room(&Headroom { cores: 4, load: 0.0, mem_free_pct }).map_err(|e| (e.code, e.message));
    assert_eq!(at(Some(0)), Err((BUSY, "memory is low (0% free); try again".into())));
    assert_eq!((at(Some(100)), at(None)), (Ok(()), Ok(())));
}

#[test]
fn rules_that_do_not_parse_fail_a_check_and_show_in_the_session() {
    let r = Repo::new();
    let id = r.session();
    r.put("archagent.toml", "[[layer");
    let (mut w, mut s) = (Wire::new(&r.state), Wire::new(&r.state));
    let (code, why) = w.refused("check.run", json!({ "dir": r.dir }));
    assert!(code == ENGINE_ERROR && why.contains("archagent.toml"), "{why}");
    s.call("session.watch", json!({ "id": id }));
    let place = s.line()["params"]["worktrees"][0].clone();
    assert!(place["error"].as_str().unwrap().contains("archagent.toml") && place["rules"].is_null(), "{place}");
}

#[test]
fn a_session_s_findings_start_at_its_commit_unless_a_range_is_given() {
    let r = Repo::new();
    let mut w = Wire::new(&r.state);
    let id = w.call("session.register", json!({ "dir": r.dir }))["result"]["id"].clone();
    r.put("src/domain/leak.ts", LEAK);
    git(&r.dir, &["add", "."]);
    git(&r.dir, &["commit", "-q", "-m", "leak"]);
    let mut fails = |range: &[&str]| {
        let params = json!({ "dir": r.dir, "session": id, "range": range });
        w.call("findings.next", params)["result"]["selection"]["fails"].clone()
    };
    assert_eq!(fails(&["HEAD"]), false, "nothing changed since the last commit");
    assert_eq!(fails(&[]), true, "the session committed the leak");
}

#[test]
fn a_check_names_the_claim_it_touches_and_counts_the_files_past_the_first() {
    let r = Repo::new();
    let mut w = Wire::new(&r.state);
    let (a, b) = (r.session(), r.session());
    w.call("claim.acquire", json!({ "dir": r.dir, "scope": "src/**", "session": a }));
    (0..40).for_each(|i| r.put(&format!("src/domain/f{i}.ts"), "export const x = 1;\n"));
    let mut notices = |session: &str| {
        let out = w.call("check.run", json!({ "dir": r.dir, "session": session }))["result"]["notices"].clone();
        out.as_array().map(|n| n.iter().map(|n| n["message"].to_string()).collect::<Vec<_>>()).unwrap_or_default()
    };
    assert_eq!(notices(&a), Vec::<String>::new(), "its own claim");
    let told = notices(&b);
    assert!(told.len() == 1 && told[0].contains(&format!("session {a} claims src/**")), "{told:?}");
    let named = told[0].matches("src/domain/f").count();
    assert!(told[0].contains(&format!(" and {} more", 40 - named)), "{told:?}");
}
