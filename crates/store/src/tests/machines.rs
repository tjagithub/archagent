//! One table per store state machine: every (state, operation) pair, allowed or refused.

mod claims;
mod sessions;
mod views;

use archagent_core::inbox::{Mark, Marked};
use archagent_core::runtime::Rollup;

use crate::{EndReason, NewSession, NewView, Store, StoreError};

pub(super) fn kind(e: &StoreError) -> &'static str {
    match e {
        StoreError::Db(_) | StoreError::Json(_) | StoreError::Io(_) => "fault",
        StoreError::UnknownSession(_) | StoreError::UnknownView(_) | StoreError::UnknownClaim(_) => "unknown",
        StoreError::Ended(_) => "ended",
        StoreError::ViewClosed(_) => "closed",
        StoreError::OtherWorktree { .. } => "other-worktree",
        StoreError::Closed => "store-closed",
    }
}

pub(super) fn shown<T>(r: Result<T, StoreError>, ok: impl FnOnce(T) -> String) -> String {
    r.map_or_else(|e| kind(&e).to_string(), ok)
}

pub(super) fn session(client: Option<&str>, parent: Option<&str>) -> NewSession {
    let (client, parent) = (client.map(Into::into), parent.map(Into::into));
    NewSession { worktree: "/repo".into(), client, parent, ..NewSession::default() }
}

#[test]
fn store_state_machine_refuses_everything_once_closed_and_closes_twice() {
    type Row = (&'static str, fn(&Store) -> String);
    let ops: [Row; 9] = [
        ("register", |s| shown(s.register(&session(None, None)), |x| x.id)),
        ("end", |s| shown(s.end("1", EndReason::Request), |ids| ids.join(","))),
        ("sessions", |s| shown(s.sessions(true), |l| l.len().to_string())),
        ("claims", |s| shown(s.claims(true), |l| l.len().to_string())),
        ("views", |s| shown(s.open_view(&NewView::default()).and_then(|_| s.views(true)), |l| l.len().to_string())),
        ("close_view", |s| shown(s.close_view("v1", Rollup::default()), |v| v.id)),
        ("mark", |s| shown(s.mark("r", &[("k".into(), Marked::new(Mark::Acked, None, None))]), |()| "ok".into())),
        ("marks", |s| shown(s.marks("r"), |m| m.len().to_string())),
        ("events", |s| shown(s.append_event(b"e").and_then(|_| s.events_after(0)), |l| l.len().to_string())),
    ];
    let open = ["2", "1", "1", "0", "1", "unknown", "ok", "0", "1"];
    for ((name, op), want) in ops.iter().zip(open) {
        let s = Store::in_memory().unwrap();
        s.register(&session(None, None)).unwrap();
        assert_eq!(op(&s), want, "open x {name}");
        s.close();
        assert_eq!(op(&s), "store-closed", "closed x {name}");
        s.close();
        assert_eq!(op(&s), "store-closed", "closed twice x {name}");
    }
}
