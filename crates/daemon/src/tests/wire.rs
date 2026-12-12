//! Notices, envelopes, status and overviews on the wire.

use proptest::collection::vec;
use proptest::option::of;
use proptest::prelude::*;
use serde_json::{Value, json};

use super::arb::{claim, notice, number, path, summary, text};
use super::protocol::round_trip;
use crate::protocol::{
    Change, Message, Notice, Open, Overview, Place, Response, RpcError, Rules, Status, WorktreeState,
};

fn open() -> impl Strategy<Value = Open> {
    (text(), any::<bool>(), text(), any::<u32>(), text(), of(text()))
        .prop_map(|(key, enforce, path, line, message, fix)| Open { key, enforce, path, line, message, fix })
}

fn place() -> impl Strategy<Value = Place> {
    let rules = ("[0-9a-f]{8}", 0usize..20, 0usize..20).prop_map(|(sha, enforce, warn)| Rules { sha, enforce, warn });
    let change = (0usize..100, summary(), 0usize..20, 0usize..20, vec(open(), 0..3))
        .prop_map(|(files, summary, enforce, warn, open)| Change { files, summary, enforce, warn, open });
    (path(), of(rules), of(change), of(text())).prop_map(|(root, rules, change, error)| Place {
        root,
        rules,
        change,
        error,
    })
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(64))]

    #[test]
    fn notices_round_trip_as_method_and_params(n in notice()) {
        let json = round_trip(&n)?;
        let method = if matches!(n, Notice::FindingsChanged(_)) { "findings.changed" } else { "view.closed" };
        prop_assert_eq!(&json["method"], method);
        prop_assert_eq!(json.as_object().map(|o| o.len()), Some(2), "only method and params: {}", json);
        let back: Notice = serde_json::from_value(json).unwrap();
        prop_assert_eq!((back.seq(), back.worktree()), (n.seq(), n.worktree()));
    }

    #[test]
    fn numbering_sets_the_seq_and_adds_up_what_was_missed(
        n in notice(), first in any::<u32>(), second in any::<u32>(), a in any::<u32>(), b in any::<u32>(),
    ) {
        let missed = |n: &Notice| match n {
            Notice::FindingsChanged(e) => e.missed,
            Notice::ViewClosed(v) => v.missed,
        };
        let before = missed(&n);
        let worktree = n.worktree().to_path_buf();
        let n = n.numbered(first.into(), a.into()).numbered(second.into(), b.into());
        prop_assert_eq!(n.seq(), u64::from(second));
        prop_assert_eq!(missed(&n), before + u64::from(a) + u64::from(b));
        prop_assert_eq!(n.worktree(), worktree.as_path(), "numbering keeps the worktree");
    }

    #[test]
    fn messages_and_responses_round_trip(
        id in of(any::<i64>()), method in text(), result in of(text()), code in any::<i64>(), message in text(),
        failed in any::<bool>(),
    ) {
        let params = json!({ "dir": "/r" });
        let json = round_trip(&Message { jsonrpc: "2.0".into(), id: id.map(Value::from), method, params })?;
        prop_assert_eq!(json.get("id").is_none(), id.is_none(), "a notification has no id field");
        let error = failed.then_some(RpcError { code, message });
        let reply = Response { jsonrpc: "2.0".into(), id: id.into(), result: result.map(Value::from), error };
        let json = round_trip(&reply)?;
        prop_assert_eq!(json.get("error").is_some(), failed);
    }

    #[test]
    fn status_round_trips(
        pid in any::<u32>(), counts in vec(0usize..1000, 9), secs in (any::<u32>(), any::<u32>()), load in number(),
        mem in of(0u8..=100), worktrees in vec((path(), of(summary()), any::<bool>()), 0..3),
    ) {
        let worktrees = worktrees
            .into_iter()
            .map(|(root, summary, fails)| WorktreeState { root, branch: None, head: None, summary, fails, error: None })
            .collect();
        round_trip(&Status {
            pid,
            build: "0.1.0-1".into(),
            common_dir: "/r/.git".into(),
            socket: "/r/.git/archagent/daemon.sock".into(),
            uptime_secs: secs.0.into(),
            idle_secs: secs.1.into(),
            subscribers: counts[0],
            connections: counts[1],
            workers: counts[2],
            running: counts[3],
            queued: counts[4],
            queue_capacity: counts[5],
            limit: counts[6],
            load,
            mem_free_pct: mem,
            permits: counts[7],
            permits_held: counts[8],
            worktrees,
        })?;
    }

    #[test]
    fn overviews_parse_back_equal(
        session in text(), worktrees in vec(place(), 0..3), claims in vec(claim(), 0..3), version in text(),
        update in of(text()),
    ) {
        let o = Overview { session, worktrees, claims, version, update };
        let text = serde_json::to_string(&o).unwrap();
        prop_assert_eq!(serde_json::from_str::<Overview>(&text).unwrap(), o);
    }
}

#[test]
fn a_status_from_an_older_daemon_reads_the_newer_fields_as_zero() {
    let old = json!({
        "pid": 7, "build": "0.0.9-1", "common_dir": "/r/.git", "socket": "/s", "uptime_secs": 1, "idle_secs": 0,
        "subscribers": 0, "connections": 1, "workers": 4, "running": 0, "queued": 0, "queue_capacity": 16,
        "worktrees": []
    });
    let s: Status = serde_json::from_value(old).unwrap();
    assert_eq!((s.limit, s.load, s.mem_free_pct, s.permits, s.permits_held), (0, 0.0, None, 0, 0));
}

#[test]
fn a_logged_view_closed_without_numbers_reads_as_zero() {
    let v = json!({ "id": "v1", "parent": null, "session": null, "worktree": "/w", "settings": {}, "opened": 1,
        "closed": 2, "rollup": null });
    let n: Notice = serde_json::from_value(json!({ "method": "view.closed", "params": { "view": v } })).unwrap();
    assert_eq!((n.seq(), n.worktree()), (0, std::path::Path::new("/w")));
    let unknown = json!({ "method": "view.opened", "params": { "view": v } });
    assert!(serde_json::from_value::<Notice>(unknown).is_err(), "an unknown method is refused");
}

#[test]
fn a_message_without_params_has_null_params() {
    let m: Message = serde_json::from_value(json!({ "jsonrpc": "2.0", "id": 1, "method": "daemon.status" })).unwrap();
    assert_eq!((m.id, m.params), (Some(json!(1)), Value::Null));
}

/// JSON-RPC 2.0 allows a null id on a request, which must be answered; serde reads it as absent.
#[test]
#[ignore = "bug: a request with \"id\": null parses as a notification, so the server never answers it"]
fn a_request_with_a_null_id_is_still_a_request() {
    let m: Message = serde_json::from_value(json!({ "jsonrpc": "2.0", "id": null, "method": "x" })).unwrap();
    assert_eq!(m.id, Some(Value::Null));
}
