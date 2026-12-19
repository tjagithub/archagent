//! The client against a scripted daemon: what it skips, and how each broken answer ends.

use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::UnixListener;

use proptest::collection::vec;
use proptest::prelude::*;
use serde_json::{Value, json};

use super::{Client, ClientError};
use crate::protocol::WatchParams;

/// A client of a daemon that reads one request, sends `lines` and hangs up.
fn client(lines: Vec<Vec<u8>>) -> Client {
    let tmp = tempfile::tempdir().unwrap();
    let socket = tmp.path().join("s");
    let listener = UnixListener::bind(&socket).unwrap();
    std::thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        BufReader::new(stream.try_clone().unwrap()).read_line(&mut String::new()).unwrap();
        for line in lines {
            // The client may have what it wants and be gone.
            let _ = stream.write_all(&[&line[..], b"\n"].concat());
        }
    });
    Client::connect(&socket).unwrap()
}

fn text(v: Value) -> Vec<u8> {
    v.to_string().into_bytes()
}

fn call(lines: Vec<Vec<u8>>) -> Result<u32, ClientError> {
    client(lines).call("x", &json!({}))
}

fn noise() -> impl Strategy<Value = Vec<u8>> {
    prop_oneof![
        "[^\\n\\r]{0,20}".prop_map(String::into_bytes),
        (2u64..9, any::<u32>()).prop_map(|(id, n)| text(json!({ "jsonrpc": "2.0", "id": id, "result": n }))),
    ]
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(32))]

    #[test]
    fn the_answer_is_found_behind_any_noise(noise in vec(noise(), 0..6), answer in any::<u32>()) {
        let mut lines = noise;
        lines.push(text(json!({ "jsonrpc": "2.0", "id": 1, "result": answer })));
        prop_assert_eq!(call(lines).unwrap(), answer);
    }
}

#[test]
fn each_broken_answer_is_its_own_error() {
    let closed = call(vec![]).unwrap_err();
    assert_eq!(closed.to_string(), "daemon protocol: the daemon closed the connection");
    let typed = call(vec![text(json!({ "jsonrpc": "2.0", "id": 1, "result": "x" }))]).unwrap_err();
    assert!(matches!(typed, ClientError::Protocol(_)), "{typed:?}");
    let refused = call(vec![text(json!({ "jsonrpc": "2.0", "id": 1, "error": { "code": -5, "message": "no" } }))]);
    assert!(matches!(refused, Err(ClientError::Rpc { code: -5, message }) if message == "no"));
    let bytes = call(vec![vec![0xff]]).unwrap_err();
    assert!(matches!(bytes, ClientError::Io(_)) && bytes.to_string().starts_with("daemon connection: "), "{bytes:?}");
}

/// Streams after the daemon agreed; the worktrees of the notices that arrived, at most `most`.
fn watched(mut lines: Vec<Vec<u8>>, most: usize) -> (Vec<String>, Result<(), ClientError>) {
    lines.insert(0, text(json!({ "jsonrpc": "2.0", "id": 1, "result": true })));
    let mut got = Vec::new();
    let end = client(lines).watch(&WatchParams::default(), |n| {
        got.push(n.worktree().display().to_string());
        got.len() < most
    });
    (got, end)
}

#[test]
fn a_stream_skips_what_it_does_not_know_and_ends_with_the_daemon_or_the_reader() {
    let notice = |w: &str| {
        let summary = json!({ "new": 0, "worsened": 0, "unchanged": 0, "improved": 0, "resolved": 0 });
        let params = json!({ "worktree": w, "branch": "main", "more": 0, "fails": false, "summary": summary });
        text(json!({ "jsonrpc": "2.0", "method": "findings.changed", "params": params }))
    };
    let unknown = text(json!({ "jsonrpc": "2.0", "method": "later.version", "params": {} }));
    let lines = || vec![b"garbage".to_vec(), unknown.clone(), notice("/a"), notice("/b")];
    let (got, end) = watched(lines(), 9);
    assert!(got == ["/a", "/b"] && end.is_ok(), "{got:?} {end:?}");
    let (got, end) = watched(lines(), 1);
    assert!(got == ["/a"] && end.is_ok(), "{got:?} {end:?}");
    let (got, end) = watched(vec![notice("/a"), vec![0xff]], 9);
    assert!(got == ["/a"] && matches!(end, Err(ClientError::Io(_))), "{got:?} {end:?}");
}
