//! The session machine: open, ended, unknown.

use std::path::Path;

use super::{session, shown};
use crate::{EndReason, NewClaim, NewView, Store};

#[derive(Debug, Clone, Copy)]
enum SessionState {
    Open,
    Ended,
    Unknown,
}

#[derive(Debug, Clone, Copy)]
enum SessionOp {
    Register,
    End,
    Seen,
    Title,
    TitleAgain,
    Enter,
    EnterAgain,
    TurnEnded,
    TurnEndedAgain,
    Child,
    Claim,
    OpenView,
}

fn session_op(s: &Store, id: &str, op: SessionOp) -> String {
    let wt = Path::new("/repo/wt");
    let view = NewView { worktree: "/repo".into(), session: Some(id.into()), ..NewView::default() };
    let claim =
        NewClaim { session: id.into(), worktree: "/repo".into(), scope: "src/**".into(), reason: None, blob: None };
    match op {
        SessionOp::Register => shown(s.register(&session(Some("c"), None)), |n| (n.id == id).to_string()),
        SessionOp::End => shown(s.end(id, EndReason::ProcessExited), |ids| format!("ended {}", ids.len())),
        SessionOp::Seen => shown(s.seen(id), |()| "ok".into()),
        SessionOp::Title => shown(s.title(id, "t"), |b| b.to_string()),
        SessionOp::TitleAgain => shown(s.title(id, "t").and_then(|_| s.title(id, "t")), |b| b.to_string()),
        SessionOp::Enter => shown(s.enter(id, wt), |b| b.to_string()),
        SessionOp::EnterAgain => shown(s.enter(id, wt).and_then(|_| s.enter(id, wt)), |b| b.to_string()),
        SessionOp::TurnEnded => shown(s.turn_ended(id, wt, "h"), |b| b.to_string()),
        SessionOp::TurnEndedAgain => {
            shown(s.turn_ended(id, wt, "h").and_then(|_| s.turn_ended(id, wt, "h")), |b| b.to_string())
        }
        SessionOp::Child => shown(s.register(&session(None, Some(id))), |n| n.id),
        SessionOp::Claim => shown(s.claim(&claim), |_| "ok".into()),
        SessionOp::OpenView => shown(s.open_view(&view), |_| "ok".into()),
    }
}

#[test]
fn session_state_machine_walks_every_state_and_operation() {
    use SessionOp::*;
    let ops =
        [Register, End, Seen, Title, TitleAgain, Enter, EnterAgain, TurnEnded, TurnEndedAgain, Child, Claim, OpenView];
    let u = "unknown/none";
    let table: [(SessionState, [&str; 12]); 3] = [
        (
            SessionState::Open,
            [
                "true/open",
                "ended 1/ended",
                "ok/open",
                "true/open",
                "false/open",
                "true/open",
                "false/open",
                "true/open",
                "false/open",
                "1.1/open",
                "ok/open",
                "ok/open",
            ],
        ),
        (
            SessionState::Ended,
            [
                "true/open",
                "ended 0/ended",
                "ok/ended",
                "true/ended",
                "false/ended",
                "true/ended",
                "false/ended",
                "true/ended",
                "false/ended",
                "ended/ended",
                "ended/ended",
                "ended/ended",
            ],
        ),
        (SessionState::Unknown, ["false/none", u, u, u, u, u, u, u, u, u, u, u]),
    ];
    for (state, want) in table {
        for (op, want) in ops.into_iter().zip(want) {
            let s = Store::in_memory().unwrap();
            let id = s.register(&session(Some("c"), None)).unwrap().id;
            let id = match state {
                SessionState::Open => id,
                SessionState::Ended => s.end(&id, EndReason::Request).map(|_| id).unwrap(),
                SessionState::Unknown => "9".into(),
            };
            let got = session_op(&s, &id, op);
            let after = s.session(&id).map_or("none", |x| if x.ended.is_some() { "ended" } else { "open" });
            assert_eq!(format!("{got}/{after}"), want, "{state:?} x {op:?}");
        }
    }
}
