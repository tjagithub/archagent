//! The claim machine: live, released, of an ended session, shared, shared and told, unknown.

use super::{kind, session, shown};
use crate::{Claim, EndReason, NewClaim, Store};

#[derive(Debug, Clone, Copy)]
enum ClaimState {
    Live,
    Released,
    SessionEnded,
    Shared,
    Told,
    Unknown,
}

#[derive(Debug, Clone, Copy)]
enum ClaimOp {
    Release,
    ShareSame,
    ShareOther,
    ToldSame,
    ToldOther,
    Live,
    All,
}

fn find(s: &Store, id: &str) -> Option<Claim> {
    s.claims(true).unwrap().into_iter().find(|c| c.id == id)
}

/// Whether the operation wrote the claim, so a refusal and a no-op read apart.
fn changed(s: &Store, id: &str, r: Result<(), crate::StoreError>, before: Option<Claim>) -> String {
    r.map_or_else(|e| kind(&e).into(), |()| if find(s, id) == before { "same" } else { "changed" }.into())
}

fn claim_op(s: &Store, id: &str, op: ClaimOp) -> String {
    let before = find(s, id);
    let listed = |all| if s.claims(all).unwrap().iter().any(|c| c.id == id) { "listed" } else { "absent" };
    match op {
        ClaimOp::Release => changed(s, id, s.release(id).map(drop), before),
        ClaimOp::ShareSame => shown(s.share(id, "2", None), |b| b.to_string()),
        ClaimOp::ShareOther => shown(s.share(id, "3", None), |b| b.to_string()),
        ClaimOp::ToldSame => changed(s, id, s.told(id, "2"), before),
        ClaimOp::ToldOther => changed(s, id, s.told(id, "3"), before),
        ClaimOp::Live => listed(false).into(),
        ClaimOp::All => listed(true).into(),
    }
}

fn claim_in(state: ClaimState) -> (Store, String) {
    let s = Store::in_memory().unwrap();
    for _ in 0..3 {
        s.register(&session(None, None)).unwrap();
    }
    let new =
        NewClaim { session: "1".into(), worktree: "/repo".into(), scope: "src/**".into(), reason: None, blob: None };
    let id = s.claim(&new).unwrap().id;
    match state {
        ClaimState::Live => {}
        ClaimState::Released => drop(s.release(&id).unwrap()),
        ClaimState::SessionEnded => drop(s.end("1", EndReason::ProcessExited).unwrap()),
        ClaimState::Shared => assert!(s.share(&id, "2", None).unwrap()),
        ClaimState::Told => {
            assert!(s.share(&id, "2", None).unwrap());
            s.told(&id, "2").unwrap();
        }
        ClaimState::Unknown => return (s, "c9".into()),
    }
    (s, id)
}

#[test]
fn claim_state_machine_walks_every_state_and_operation() {
    use ClaimOp::*;
    let ops = [Release, ShareSame, ShareOther, ToldSame, ToldOther, Live, All];
    let table: [(ClaimState, [&str; 7]); 6] = [
        (ClaimState::Live, ["changed", "true", "true", "same", "same", "listed", "listed"]),
        (ClaimState::Released, ["same", "true", "true", "same", "same", "absent", "listed"]),
        (ClaimState::SessionEnded, ["changed", "true", "true", "same", "same", "absent", "listed"]),
        (ClaimState::Shared, ["changed", "false", "true", "changed", "same", "listed", "listed"]),
        (ClaimState::Told, ["changed", "false", "true", "same", "same", "listed", "listed"]),
        (ClaimState::Unknown, ["unknown", "unknown", "unknown", "unknown", "unknown", "absent", "absent"]),
    ];
    for (state, want) in table {
        for (op, want) in ops.into_iter().zip(want) {
            let (s, id) = claim_in(state);
            assert_eq!(claim_op(&s, &id, op), want, "{state:?} x {op:?}");
        }
    }
}
