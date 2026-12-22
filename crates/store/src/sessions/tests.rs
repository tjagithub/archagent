use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;

use proptest::prelude::*;
use proptest::sample::Index;

use super::{EndReason, NewSession, Session};
use crate::Store;

mod register;

fn new(parent: Option<&str>) -> NewSession {
    NewSession { worktree: PathBuf::from("/repo"), parent: parent.map(Into::into), ..NewSession::default() }
}

/// Registers sessions in order; each picks its parent among those before it, or none.
fn tree(s: &Store, parents: &[Option<Index>]) -> Vec<String> {
    let mut ids: Vec<String> = Vec::new();
    for p in parents {
        let parent = p.as_ref().filter(|_| !ids.is_empty()).map(|i| ids[i.index(ids.len())].clone());
        ids.push(s.register(&new(parent.as_deref())).unwrap().id);
    }
    ids
}

fn parents() -> impl Strategy<Value = Vec<Option<Index>>> {
    prop::collection::vec(prop::option::of(any::<Index>()), 1..14)
}

fn is_under(id: &str, root: &str) -> bool {
    id == root || id.starts_with(&format!("{root}."))
}

fn depth(id: &str) -> usize {
    id.matches('.').count()
}

fn session() -> impl Strategy<Value = Session> {
    let text = || prop::option::of("[a-z0-9 ]{0,6}");
    let ids = ("[1-9][0-9]?(\\.[1-9]){0,2}", text(), "/[a-z]{1,5}", text(), text(), text(), text());
    let process = (prop::option::of(any::<u32>()), text(), text());
    let worktrees = prop::collection::btree_map("/[a-z]{1,5}".prop_map(PathBuf::from), "[0-9a-f]{0,8}", 0..3);
    let elsewhere = prop::option::of(worktrees.clone());
    let reasons = prop::option::of(prop::sample::select(vec![EndReason::Request, EndReason::ProcessExited]));
    let times = (any::<i64>(), any::<i64>(), prop::option::of(any::<i64>()), reasons);
    (ids, process, worktrees, elsewhere, times).prop_map(|(ids, process, worktrees, elsewhere, times)| {
        let (id, parent, worktree, client, label, title, harness) = ids;
        let ((pid, pid_start, start_commit), (started, last_seen, ended, end_reason)) = (process, times);
        let worktree = PathBuf::from(worktree);
        Session {
            id,
            parent,
            worktree,
            client,
            label,
            title,
            harness,
            pid,
            pid_start,
            start_commit,
            worktrees,
            elsewhere,
            started,
            last_seen,
            ended,
            end_reason,
        }
    })
}

#[test]
fn a_session_written_before_newer_fields_still_reads() {
    let old = r#"{"id":"3","parent":null,"worktree":"/r","client":null,"label":null,"harness":null,"pid":null,
        "pid_start":null,"started":1,"last_seen":2,"ended":null,"end_reason":null}"#;
    let s: Session = serde_json::from_str(old).unwrap();
    assert_eq!((s.title, s.start_commit, s.worktrees.len()), (None, None, 0));
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(64))]

    #[test]
    fn a_session_round_trips_through_json(s in session()) {
        let back: Session = serde_json::from_slice(&serde_json::to_vec(&s).unwrap()).unwrap();
        prop_assert_eq!(back, s);
    }

    #[test]
    fn ids_extend_their_parent_and_list_parents_first(parents in parents()) {
        let s = Store::in_memory().unwrap();
        let ids = tree(&s, &parents);
        prop_assert_eq!(ids.iter().collect::<BTreeSet<_>>().len(), ids.len());
        let listed = s.sessions(true).unwrap();
        prop_assert_eq!(listed.len(), ids.len());
        for (i, x) in listed.iter().enumerate() {
            let siblings = ids.iter().take_while(|id| **id != x.id).filter(|id| {
                listed.iter().any(|y| y.id == **id && y.parent == x.parent)
            });
            let n = (siblings.count() + 1).to_string();
            let want = x.parent.as_ref().map_or(n.clone(), |p| format!("{p}.{n}"));
            prop_assert_eq!(&x.id, &want, "children count from 1 under each parent");
            if let Some(p) = &x.parent {
                prop_assert!(listed[..i].iter().any(|y| &y.id == p), "{} is listed before its parent", x.id);
            }
        }
    }

    #[test]
    fn ending_closes_exactly_the_open_subtree_innermost_first(parents in parents(), first in any::<Index>(), then in any::<Index>()) {
        let s = Store::in_memory().unwrap();
        let ids = tree(&s, &parents);
        let first = ids[first.index(ids.len())].clone();
        let first_ended = s.end(&first, EndReason::ProcessExited).unwrap();
        let root = ids[then.index(ids.len())].clone();
        let open: Vec<String> = s.sessions(false).unwrap().into_iter().map(|x| x.id).collect();
        let ended = s.end(&root, EndReason::Request).unwrap();
        let want: BTreeSet<&String> = open.iter().filter(|id| is_under(id, &root)).collect();
        prop_assert_eq!(ended.iter().collect::<BTreeSet<_>>(), want);
        prop_assert!(ended.windows(2).all(|w| depth(&w[0]) >= depth(&w[1])), "innermost first: {:?}", ended);
        prop_assert_eq!(s.sessions(false).unwrap().len(), open.len() - ended.len());
        prop_assert!(s.end(&root, EndReason::Request).unwrap().is_empty(), "ending twice ends nothing");
        for x in s.sessions(true).unwrap().into_iter().filter(|x| first_ended.contains(&x.id)) {
            let reason = if x.id == first { EndReason::ProcessExited } else { EndReason::Request };
            prop_assert_eq!(x.end_reason, Some(reason), "{}", x.id);
        }
    }

    #[test]
    fn a_client_key_maps_to_one_session(clients in prop::collection::vec(prop::option::of(0u8..4), 1..12)) {
        let s = Store::in_memory().unwrap();
        let mut by_client: BTreeMap<u8, String> = BTreeMap::new();
        for c in &clients {
            let id = s.register(&NewSession { client: c.map(|c| format!("client-{c}")), ..new(None) }).unwrap().id;
            if let Some(c) = c {
                prop_assert_eq!(by_client.entry(*c).or_insert_with(|| id.clone()).clone(), id);
            }
        }
        let anonymous = clients.iter().filter(|c| c.is_none()).count();
        prop_assert_eq!(s.sessions(true).unwrap().len(), by_client.len() + anonymous);
    }

    #[test]
    fn title_enter_and_turn_ended_report_only_a_change(
        titles in prop::collection::vec("[a-c]{1,2}", 1..6),
        turns in prop::collection::vec(("[xy]", "[01]"), 1..8),
    ) {
        let s = Store::in_memory().unwrap();
        let id = s.register(&new(None)).unwrap().id;
        let mut last: Option<String> = None;
        for t in &titles {
            prop_assert_eq!(s.title(&id, t).unwrap(), last.as_deref() != Some(t.as_str()));
            last = Some(t.clone());
        }
        let mut model: BTreeMap<PathBuf, String> = BTreeMap::new();
        for (tree, work) in &turns {
            let path = PathBuf::from(format!("/w/{tree}"));
            prop_assert_eq!(s.enter(&id, &path).unwrap(), !model.contains_key(&path));
            let before = model.insert(path.clone(), work.clone()).unwrap_or_default();
            prop_assert_eq!(s.turn_ended(&id, &path, work).unwrap(), before != *work);
        }
        let got = s.session(&id).unwrap();
        prop_assert_eq!((got.worktrees, got.title), (model, last));
    }
}
