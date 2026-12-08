use std::path::PathBuf;

use crate::{EndReason, NewSession, Store, StoreError};

fn new(parent: Option<&str>, client: Option<&str>) -> NewSession {
    NewSession {
        worktree: PathBuf::from("/repo"),
        parent: parent.map(Into::into),
        client: client.map(Into::into),
        ..NewSession::default()
    }
}

#[test]
fn ids_count_up_and_children_extend_their_parent() {
    let s = Store::in_memory().unwrap();
    let ids: Vec<String> = [None, None, Some("1"), Some("1"), Some("1.2")]
        .into_iter()
        .map(|p| s.register(&new(p, None)).unwrap().id)
        .collect();
    assert_eq!(ids, ["1", "2", "1.1", "1.2", "1.2.1"]);
    assert!(matches!(s.register(&new(Some("9"), None)), Err(StoreError::UnknownSession(_))));
}

#[test]
fn a_client_key_returns_the_same_session_and_reopens_it() {
    let s = Store::in_memory().unwrap();
    let first = s.register(&new(None, Some("claude-abc"))).unwrap();
    s.end(&first.id, EndReason::Request).unwrap();
    let again = s.register(&new(None, Some("claude-abc"))).unwrap();
    assert_eq!(again.id, first.id);
    assert_eq!(again.ended, None);
    assert_eq!(s.sessions(true).unwrap().len(), 1);
}

#[test]
fn ending_a_session_ends_its_subagents_first() {
    let s = Store::in_memory().unwrap();
    for p in [None, Some("1"), Some("1.1"), None] {
        s.register(&new(p, None)).unwrap();
    }
    assert_eq!(s.end("1", EndReason::Request).unwrap(), ["1.1.1", "1.1", "1"]);
    assert_eq!(s.end("1", EndReason::Request).unwrap(), Vec::<String>::new());
    let open: Vec<String> = s.sessions(false).unwrap().into_iter().map(|x| x.id).collect();
    assert_eq!(open, ["2"]);
    assert!(matches!(s.register(&new(Some("1"), None)), Err(StoreError::Ended(_))));
}

#[test]
fn the_file_store_survives_a_reopen() {
    let dir = std::env::temp_dir().join(format!("archagent-store-{}", std::process::id()));
    let path = dir.join("store.redb");
    let id = Store::open(&path).unwrap().register(&new(None, None)).unwrap().id;
    let again = Store::open(&path).unwrap();
    assert_eq!(again.session(&id).unwrap().worktree, PathBuf::from("/repo"));
    again.seen(&id).unwrap();
    again.close();
    assert!(matches!(again.session(&id), Err(StoreError::Closed)));
    drop(again);
    assert!(Store::open(&path).is_ok(), "close released the file");
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn a_known_client_is_bound_to_its_new_process_and_ends_with_a_reason() {
    let s = Store::in_memory().unwrap();
    let first = NewSession { pid: Some(10), pid_start: Some("a".into()), ..new(None, Some("k")) };
    let id = s.register(&first).unwrap().id;
    assert_eq!(s.register(&first).unwrap(), s.session(&id).unwrap(), "an unchanged register is a read");
    s.register(&new(Some(&id), None)).unwrap();
    assert_eq!(s.end(&id, EndReason::ProcessExited).unwrap(), [format!("{id}.1"), id.clone()]);
    let reasons: Vec<_> = s.sessions(true).unwrap().into_iter().map(|x| x.end_reason).collect();
    assert_eq!(reasons, [Some(EndReason::ProcessExited), Some(EndReason::Request)]);
    let again = s.register(&NewSession { pid: Some(11), pid_start: Some("b".into()), ..new(None, Some("k")) }).unwrap();
    assert_eq!((again.id, again.pid, again.ended, again.end_reason), (id, Some(11), None, None));
}
