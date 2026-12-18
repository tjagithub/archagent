//! The view machine: open, closed, owned by an ended session, unknown.

use std::path::PathBuf;

use archagent_core::runtime::Rollup;

use super::{session, shown};
use crate::{EndReason, NewView, Store};

#[derive(Debug, Clone, Copy)]
enum ViewState {
    Open,
    Closed,
    SessionEnded,
    Unknown,
}

#[derive(Debug, Clone, Copy)]
enum ViewOp {
    Child,
    ChildElsewhere,
    Close,
    Chain,
    OpenUnder,
    SessionViews,
}

fn view_op(s: &Store, id: &str, op: ViewOp) -> String {
    let child = |wt: &str| NewView { worktree: PathBuf::from(wt), parent: Some(id.into()), ..NewView::default() };
    match op {
        ViewOp::Child => shown(s.open_view(&child("/repo")), |v| v.id),
        ViewOp::ChildElsewhere => shown(s.open_view(&child("/other")), |v| v.id),
        ViewOp::Close => shown(s.close_view(id, Rollup::default()), |_| "ok".into()),
        ViewOp::Chain => shown(s.chain(id), |c| c.len().to_string()),
        ViewOp::OpenUnder => shown(s.open_under(id), |ids| ids.join(",")),
        ViewOp::SessionViews => shown(s.session_views(&["1".into()]), |ids| ids.join(",")),
    }
}

fn view_in(state: ViewState) -> (Store, String) {
    let s = Store::in_memory().unwrap();
    s.register(&session(None, None)).unwrap();
    let new = NewView { worktree: "/repo".into(), session: Some("1".into()), ..NewView::default() };
    let id = s.open_view(&new).unwrap().id;
    match state {
        ViewState::Open => {}
        ViewState::Closed => drop(s.close_view(&id, Rollup::default()).unwrap()),
        ViewState::SessionEnded => drop(s.end("1", EndReason::Request).unwrap()),
        ViewState::Unknown => return (s, "v9".into()),
    }
    (s, id)
}

#[test]
fn view_state_machine_walks_every_state_and_operation() {
    use ViewOp::*;
    let ops = [Child, ChildElsewhere, Close, Chain, OpenUnder, SessionViews];
    let table: [(ViewState, [&str; 6]); 4] = [
        (ViewState::Open, ["v1.1", "other-worktree", "ok", "1", "v1", "v1"]),
        (ViewState::Closed, ["closed", "closed", "closed", "1", "", ""]),
        (ViewState::SessionEnded, ["ended", "other-worktree", "ok", "1", "v1", "v1"]),
        (ViewState::Unknown, ["unknown", "unknown", "unknown", "unknown", "", "v1"]),
    ];
    for (state, want) in table {
        for (op, want) in ops.into_iter().zip(want) {
            let (s, id) = view_in(state);
            assert_eq!(view_op(&s, &id, op), want, "{state:?} x {op:?}");
        }
    }
}
