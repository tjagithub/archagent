use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;

use archagent_core::delivery::{Extent, Summary};
use archagent_core::level::Level;
use archagent_core::runtime::{Rollup, ViewSettings};
use proptest::prelude::*;
use proptest::sample::Index;

use super::{Closed, NewView, View};
use crate::{Store, StoreError};

#[derive(Debug, Clone)]
enum Op {
    Open(Option<Index>),
    Close(Index),
}

fn new(parent: Option<&str>) -> NewView {
    NewView { worktree: PathBuf::from("/repo"), parent: parent.map(Into::into), ..NewView::default() }
}

fn parent_of(id: &str) -> Option<&str> {
    id.rsplit_once('.').map(|(p, _)| p)
}

fn is_under(id: &str, root: &str) -> bool {
    id == root || id.starts_with(&format!("{root}."))
}

fn settings() -> impl Strategy<Value = ViewSettings> {
    let extent = prop::option::of(prop::sample::select(vec![Extent::Change, Extent::Touched, Extent::Global]));
    let level = prop::sample::select(vec![Level::Off, Level::Observe, Level::Warn, Level::Enforce]);
    let raise = prop::collection::btree_map("[a-z:]{1,8}", level, 0..3);
    let fields =
        (prop::option::of("[a-z]{1,4}"), prop::collection::vec("[a-z/*]{1,6}", 0..3), prop::option::of("[a-z]{1,6}"));
    (fields, extent, prop::option::of(0usize..9), raise).prop_map(|((name, paths, base), extent, budget, raise)| {
        ViewSettings { name, paths, base, extent, budget, raise }
    })
}

fn rollup() -> impl Strategy<Value = Rollup> {
    let counts = prop::collection::vec(0usize..5, 6);
    let modules = prop::collection::btree_map("[a-z]{1,6}", 0usize..9, 0..3);
    let rest = (any::<bool>(), modules, prop::collection::vec("[a-z:]{1,6}", 0..3), prop::option::of("[a-z ]{1,8}"));
    (counts, rest).prop_map(|(c, (fails, modules, deferred, error))| {
        let summary =
            Summary { new: c[0], worsened: c[1], unchanged: c[2], improved: c[3], resolved: c[4], accepted: c[5] };
        Rollup { summary, fails, modules, deferred, error }
    })
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(64))]

    #[test]
    fn a_view_round_trips_through_json(settings in settings(), rollup in prop::option::of(rollup()), closed in prop::option::of(any::<i64>())) {
        let children = rollup.iter().map(|r| Closed { id: "v1.1".into(), rollup: r.clone() }).collect();
        let (parent, session, worktree) = (Some("v1".to_string()), Some("2".to_string()), PathBuf::from("/r"));
        let view = View { id: "v1.2".into(), parent, session, worktree, settings, opened: 5, closed, rollup, children };
        let back: View = serde_json::from_slice(&serde_json::to_vec(&view).unwrap()).unwrap();
        prop_assert_eq!(back, view);
    }

    #[test]
    fn views_nest_list_and_close_like_a_model(ops in prop::collection::vec(prop_oneof![
        3 => prop::option::of(any::<Index>()).prop_map(Op::Open),
        1 => any::<Index>().prop_map(Op::Close),
    ], 1..30)) {
        let s = Store::in_memory().unwrap();
        let (mut ids, mut closed) = (Vec::<String>::new(), BTreeSet::<String>::new());
        let mut children: BTreeMap<String, Vec<String>> = BTreeMap::new();
        for op in ops {
            match op {
                Op::Open(p) => {
                    let parent = p.filter(|_| !ids.is_empty()).map(|i| ids[i.index(ids.len())].clone());
                    let opened = s.open_view(&new(parent.as_deref()));
                    if parent.as_ref().is_some_and(|p| closed.contains(p)) {
                        prop_assert!(matches!(opened, Err(StoreError::ViewClosed(_))));
                        continue;
                    }
                    let n = ids.iter().filter(|x| parent_of(x) == parent.as_deref()).count() + 1;
                    let want = parent.map_or(format!("v{n}"), |p| format!("{p}.{n}"));
                    prop_assert_eq!(&opened.unwrap().id, &want);
                    ids.push(want);
                }
                Op::Close(i) if !ids.is_empty() => {
                    let id = ids[i.index(ids.len())].clone();
                    let result = s.close_view(&id, Rollup::default());
                    if closed.insert(id.clone()) {
                        prop_assert!(result.unwrap().closed.is_some());
                        if let Some(p) = parent_of(&id) {
                            children.entry(p.to_string()).or_default().push(id);
                        }
                    } else {
                        prop_assert!(matches!(result, Err(StoreError::ViewClosed(_))));
                    }
                }
                Op::Close(_) => {}
            }
        }
        let all = s.views(true).unwrap();
        prop_assert_eq!(all.len(), ids.len());
        let open: Vec<&String> = all.iter().map(|v| &v.id).filter(|id| !closed.contains(*id)).collect();
        let listed: Vec<String> = s.views(false).unwrap().into_iter().map(|v| v.id).collect();
        prop_assert_eq!(listed.iter().collect::<Vec<_>>(), open.clone());
        for (i, v) in all.iter().enumerate() {
            prop_assert!(v.parent.as_ref().is_none_or(|p| all[..i].iter().any(|x| &x.id == p)), "parents first");
            let chain: Vec<String> = s.chain(&v.id).unwrap().into_iter().map(|x| x.id).collect();
            prop_assert!(chain.last() == Some(&v.id) && chain.iter().all(|a| is_under(&v.id, a)));
            prop_assert_eq!(chain.len(), v.id.matches('.').count() + 1);
            let got: Vec<&String> = v.children.iter().map(|c| &c.id).collect();
            prop_assert_eq!(got, children.get(&v.id).map_or(vec![], |c| c.iter().collect()));
            let under = s.open_under(&v.id).unwrap();
            let want: BTreeSet<&String> = open.iter().copied().filter(|x| is_under(x, &v.id)).collect();
            prop_assert_eq!(under.iter().collect::<BTreeSet<_>>(), want);
            for (a, b) in under.iter().enumerate().flat_map(|(i, a)| under[i + 1..].iter().map(move |b| (a, b))) {
                prop_assert!(!is_under(b, a) || a == b, "{} closes before its descendant {}", a, b);
            }
        }
    }
}
