//! The file store through its public API: what survives a reopen, and what a closed store refuses.

use std::path::{Path, PathBuf};

use archagent_core::inbox::{Mark, Marked};
use archagent_core::runtime::Rollup;
use archagent_store::{EndReason, NewClaim, NewSession, NewView, Store, StoreError};

/// A fresh directory under the system temp dir, removed on drop.
struct Dir(PathBuf);

impl Dir {
    fn new(name: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("archagent-store-it-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        Self(dir)
    }

    fn db(&self) -> PathBuf {
        self.0.join("nested/store.redb")
    }
}

impl Drop for Dir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn session(parent: Option<&str>) -> NewSession {
    NewSession { worktree: "/repo".into(), parent: parent.map(Into::into), client: None, ..NewSession::default() }
}

fn fill(s: &Store) -> String {
    let id = s.register(&NewSession { client: Some("k".into()), ..session(None) }).unwrap().id;
    s.register(&session(Some(&id))).unwrap();
    s.title(&id, "work").unwrap();
    s.turn_ended(&id, Path::new("/repo"), "abc").unwrap();
    let other = s.register(&session(None)).unwrap().id;
    s.end(&other, EndReason::ProcessExited).unwrap();
    let claim = NewClaim {
        session: id.clone(),
        worktree: "/repo".into(),
        scope: "src/**".into(),
        reason: Some("r".into()),
        blob: None,
    };
    let c = s.claim(&claim).unwrap().id;
    s.share(&c, &other, Some("t".into())).unwrap();
    let v =
        s.open_view(&NewView { worktree: "/repo".into(), session: Some(id.clone()), ..NewView::default() }).unwrap().id;
    let child = s.open_view(&NewView { worktree: "/repo".into(), parent: Some(v), ..NewView::default() }).unwrap().id;
    s.close_view(&child, Rollup { fails: true, ..Rollup::default() }).unwrap();
    s.mark("view:v1", &[("k1".into(), Marked::new(Mark::Acked, Some("warn:".into()), None))]).unwrap();
    s.append_event(b"e1").unwrap();
    id
}

type Snapshot = (Vec<archagent_store::Session>, Vec<archagent_store::Claim>, Vec<archagent_store::View>, usize, usize);

fn snapshot(s: &Store) -> Snapshot {
    let marks = s.marks("view:v1").unwrap().len();
    (
        s.sessions(true).unwrap(),
        s.claims(true).unwrap(),
        s.views(true).unwrap(),
        marks,
        s.events_after(0).unwrap().len(),
    )
}

#[test]
fn everything_survives_a_reopen_and_numbering_goes_on() {
    let dir = Dir::new("reopen");
    let s = Store::open(&dir.db()).unwrap();
    let id = fill(&s);
    let before = snapshot(&s);
    s.close();
    drop(s);
    let s = Store::open(&dir.db()).unwrap();
    assert_eq!(snapshot(&s), before);
    assert_eq!(s.register(&NewSession { client: Some("k".into()), ..session(None) }).unwrap().id, id);
    assert_eq!(s.register(&session(None)).unwrap().id, "3");
    let claim = NewClaim { session: id.clone(), worktree: "/repo".into(), scope: "x".into(), reason: None, blob: None };
    assert_eq!(s.claim(&claim).unwrap().id, "c2");
    assert_eq!(s.open_view(&NewView { worktree: "/repo".into(), ..NewView::default() }).unwrap().id, "v2");
    assert_eq!(s.append_event(b"e2").unwrap(), 2);
    s.close();
}

#[test]
fn the_file_stays_locked_until_the_store_closes() {
    let dir = Dir::new("lock");
    let s = Store::open(&dir.db()).unwrap();
    assert!(Store::open(&dir.db()).is_err(), "redb holds the file");
    s.close();
    let again = Store::open(&dir.db()).unwrap();
    again.close();
}

#[test]
fn a_closed_store_refuses_every_call() {
    let s = Store::in_memory().unwrap();
    let id = fill(&s);
    s.close();
    s.close();
    let closed = |r: Result<(), StoreError>| matches!(r, Err(StoreError::Closed));
    assert!(closed(s.register(&session(None)).map(drop)) && closed(s.session(&id).map(drop)));
    assert!(closed(s.seen(&id)) && closed(s.end(&id, EndReason::Request).map(drop)));
    assert!(closed(s.sessions(true).map(drop)) && closed(s.claims(true).map(drop)));
    assert!(closed(s.release("c1").map(drop)) && closed(s.views(true).map(drop)));
    assert!(
        closed(s.open_view(&NewView::default()).map(drop)) && closed(s.close_view("v1", Rollup::default()).map(drop))
    );
    assert!(closed(s.marks("view:v1").map(drop)) && closed(s.mark("view:v1", &[])));
    assert!(closed(s.append_event(b"x").map(drop)) && closed(s.events_after(0).map(drop)));
}

#[test]
fn opening_fails_where_no_database_file_can_be() {
    let dir = Dir::new("open-errors");
    std::fs::create_dir_all(&dir.0).unwrap();
    let file = dir.0.join("plain");
    std::fs::write(&file, b"not a directory").unwrap();
    // The parent is a file, the path is a directory, and an empty path has no parent at all.
    assert!(matches!(Store::open(&file.join("store.redb")), Err(StoreError::Io(_))));
    assert!(matches!(Store::open(&dir.0), Err(StoreError::Io(_) | StoreError::Db(_))));
    assert!(Store::open(Path::new("")).is_err());
}
