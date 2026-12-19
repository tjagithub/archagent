use std::path::PathBuf;

use archagent_core::inbox::{Mark, Marked};
use archagent_core::runtime::{Rollup, ViewSettings};

use crate::{EndReason, KEEP_EVENTS, NewClaim, NewSession, NewView, Store, StoreError};

mod machines;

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

fn view(parent: Option<&str>, session: Option<&str>) -> NewView {
    NewView {
        worktree: PathBuf::from("/repo"),
        parent: parent.map(Into::into),
        session: session.map(Into::into),
        settings: ViewSettings::default(),
    }
}

#[test]
fn views_nest_and_a_closed_child_rolls_up_into_its_parent() {
    let s = Store::in_memory().unwrap();
    let session = s.register(&new(None, None)).unwrap().id;
    let ids: Vec<String> = [None, Some("v1"), Some("v1"), Some("v1.2"), None]
        .into_iter()
        .map(|p| s.open_view(&view(p, p.is_none().then_some(session.as_str()))).unwrap().id)
        .collect();
    assert_eq!(ids, ["v1", "v1.1", "v1.2", "v1.2.1", "v2"]);
    assert_eq!(s.view("v1.2.1").unwrap().session.as_deref(), Some(session.as_str()), "inherited");
    let chain: Vec<String> = s.chain("v1.2.1").unwrap().into_iter().map(|v| v.id).collect();
    assert_eq!(chain, ["v1", "v1.2", "v1.2.1"]);
    assert_eq!(s.open_under("v1.2").unwrap(), ["v1.2.1", "v1.2"]);

    let rollup = Rollup { fails: true, ..Rollup::default() };
    s.close_view("v1.1", rollup.clone()).unwrap();
    assert!(matches!(s.close_view("v1.1", Rollup::default()), Err(StoreError::ViewClosed(_))));
    assert!(matches!(s.open_view(&view(Some("v1.1"), None)), Err(StoreError::ViewClosed(_))));
    let parent = s.view("v1").unwrap();
    assert_eq!((parent.children[0].id.as_str(), &parent.children[0].rollup), ("v1.1", &rollup));
    assert_eq!(s.views(false).unwrap().len(), 4);
    assert_eq!(s.session_views(&[session]).unwrap(), ["v2", "v1.2.1", "v1.2", "v1"]);
}

#[test]
fn a_view_needs_an_open_session_and_its_parent_s_worktree() {
    let s = Store::in_memory().unwrap();
    let id = s.register(&new(None, None)).unwrap().id;
    s.end(&id, EndReason::Request).unwrap();
    assert!(matches!(s.open_view(&view(None, Some(&id))), Err(StoreError::Ended(_))));
    assert!(matches!(s.open_view(&view(None, Some("9"))), Err(StoreError::UnknownSession(_))));
    s.open_view(&view(None, None)).unwrap();
    let elsewhere = NewView { worktree: PathBuf::from("/other"), ..view(Some("v1"), None) };
    assert!(matches!(s.open_view(&elsewhere), Err(StoreError::OtherWorktree { .. })));
}

#[test]
fn marks_are_kept_per_recipient() {
    let s = Store::in_memory().unwrap();
    let acked = Marked::new(Mark::Acked, Some("warn:".into()), None);
    s.mark("view:v1", &[("k1".into(), acked.clone()), ("k2".into(), acked.clone())]).unwrap();
    s.mark("view:v10", &[("k1".into(), Marked::new(Mark::Deferred, None, Some("later".into())))]).unwrap();
    let v1 = s.marks("view:v1").unwrap();
    assert_eq!(v1.keys().collect::<Vec<_>>(), ["k1", "k2"]);
    assert!(v1["k1"].at > 0, "the store stamps the time");
    assert_eq!(s.marks("view:v10").unwrap()["k1"].mark, Mark::Deferred);
    assert!(s.marks("session:1").unwrap().is_empty());
}

#[test]
fn events_count_up_survive_a_reopen_and_keep_the_newest() {
    let dir = std::env::temp_dir().join(format!("archagent-store-events-{}", std::process::id()));
    let path = dir.join("store.redb");
    let s = Store::open(&path).unwrap();
    assert_eq!((s.append_event(b"a").unwrap(), s.append_event(b"b").unwrap()), (1, 2));
    s.close();
    let s = Store::open(&path).unwrap();
    assert_eq!(s.events_after(1).unwrap(), [(2, b"b".to_vec())]);
    for _ in 2..KEEP_EVENTS + 3 {
        s.append_event(b"x").unwrap();
    }
    let kept = s.events_after(0).unwrap();
    assert_eq!((kept.len() as u64, kept[0].0), (KEEP_EVENTS, 4));
    s.close();
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn a_claim_is_shared_once_and_its_holder_told_once() {
    let s = Store::in_memory().unwrap();
    let (a, b) = (s.register(&new(None, None)).unwrap().id, s.register(&new(None, None)).unwrap().id);
    assert!(s.title(&b, "ui-tweaks").unwrap() && !s.title(&b, "ui-tweaks").unwrap());
    assert_eq!(s.session(&b).unwrap().title.as_deref(), Some("ui-tweaks"));
    let new = NewClaim {
        session: a,
        worktree: PathBuf::from("/repo"),
        scope: "context:billing".into(),
        reason: None,
        blob: None,
    };
    let id = s.claim(&new).unwrap().id;
    assert!(s.share(&id, &b, Some("ui-tweaks".into())).unwrap() && !s.share(&id, &b, None).unwrap());
    s.told(&id, &b).unwrap();
    let shared = &s.claims(false).unwrap()[0].shared;
    assert_eq!((shared.len(), shared[0].title.as_deref(), shared[0].told), (1, Some("ui-tweaks"), true));
    assert!(s.release(&id).unwrap().released.is_some());
}
