use std::path::PathBuf;

use proptest::prelude::*;

use crate::{EndReason, NewClaim, NewSession, Store, StoreError};

#[derive(Debug, Clone)]
enum Op {
    Claim(usize),
    Release(usize),
    End(usize),
    Share(usize, usize),
    Told(usize, usize),
}

fn op() -> impl Strategy<Value = Op> {
    prop_oneof![
        4 => (0..3usize).prop_map(Op::Claim),
        1 => (0..16usize).prop_map(Op::Release),
        1 => (0..3usize).prop_map(Op::End),
        1 => (0..16usize, 0..3usize).prop_map(|(c, s)| Op::Share(c, s)),
        1 => (0..16usize, 0..3usize).prop_map(|(c, s)| Op::Told(c, s)),
    ]
}

fn id(index: usize) -> String {
    format!("c{}", index + 1)
}

/// A claim as the model sees it: its session, when it was released, and its shares with whether they were told.
type Model = (usize, Option<i64>, Vec<(String, bool)>);

fn check(s: &Store, claims: &[Model], ended: &[bool; 3]) -> Result<(), TestCaseError> {
    let live: Vec<String> =
        claims.iter().enumerate().filter(|(_, (i, rel, _))| rel.is_none() && !ended[*i]).map(|(c, _)| id(c)).collect();
    prop_assert_eq!(s.claims(false).unwrap().into_iter().map(|c| c.id).collect::<Vec<_>>(), live);
    let all = s.claims(true).unwrap();
    prop_assert_eq!(all.len(), claims.len());
    for (c, (got, (i, released, shared))) in all.iter().zip(claims).enumerate() {
        prop_assert_eq!((&got.id, got.released, got.ended), (&id(c), *released, ended[*i]));
        prop_assert_eq!(&got.shared.iter().map(|x| (x.session.clone(), x.told)).collect::<Vec<_>>(), shared);
    }
    Ok(())
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(64))]

    #[test]
    fn claims_follow_a_simple_model(ops in prop::collection::vec(op(), 1..40)) {
        let s = Store::in_memory().unwrap();
        let new = || NewSession { worktree: PathBuf::from("/repo"), ..NewSession::default() };
        let sessions: Vec<String> = (0..3).map(|_| s.register(&new()).unwrap().id).collect();
        let (mut ended, mut claims) = ([false; 3], Vec::<Model>::new());
        for op in ops {
            match op {
                Op::Claim(i) => {
                    let scope = format!("src/{i}/**");
                    match s.claim(&NewClaim { session: sessions[i].clone(), worktree: "/repo".into(), scope, reason: None , blob: None }) {
                        Ok(c) => {
                            prop_assert!(!ended[i] && c.id == id(claims.len()));
                            claims.push((i, None, vec![]));
                        }
                        Err(e) => prop_assert!(ended[i] && matches!(e, StoreError::Ended(_))),
                    }
                }
                Op::Release(c) => match claims.get_mut(c) {
                    Some(m) => {
                        let released = s.release(&id(c)).unwrap().released;
                        prop_assert!(released.is_some() && (m.1.is_none() || m.1 == released), "a second release keeps the first");
                        m.1 = released;
                    }
                    None => prop_assert!(matches!(s.release(&id(c)), Err(StoreError::UnknownClaim(_)))),
                },
                Op::End(i) => {
                    s.end(&sessions[i], EndReason::Request).unwrap();
                    ended[i] = true;
                }
                Op::Share(c, i) => {
                    if let Some(m) = claims.get_mut(c) {
                        let fresh = !m.2.iter().any(|(x, _)| *x == sessions[i]);
                        prop_assert_eq!(s.share(&id(c), &sessions[i], None).unwrap(), fresh);
                        if fresh {
                            m.2.push((sessions[i].clone(), false));
                        }
                    }
                }
                Op::Told(c, i) => {
                    if let Some(m) = claims.get_mut(c) {
                        s.told(&id(c), &sessions[i]).unwrap();
                        m.2.iter_mut().filter(|(x, _)| *x == sessions[i]).for_each(|share| share.1 = true);
                    }
                }
            }
            check(&s, &claims, &ended)?;
        }
    }
}
