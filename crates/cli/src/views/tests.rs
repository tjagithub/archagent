//! The view tree: open views under their parents, with the roll-ups of closed children.

use std::path::PathBuf;

use archagent_core::runtime::{Rollup, ViewSettings};
use archagent_daemon::protocol::{Closed, View};
use proptest::collection::{btree_map, vec};
use proptest::option::of;
use proptest::prelude::*;

use super::{line, tree};
use crate::tests::arb::{depths, level, rollup, word};

fn settings() -> impl Strategy<Value = ViewSettings> {
    (of(word()), vec(word(), 0..3), btree_map(word(), level(), 0..3)).prop_map(|(name, paths, raise)| ViewSettings {
        name,
        paths,
        raise,
        ..Default::default()
    })
}

type Pick = (usize, u8, ViewSettings, Option<String>, Option<Rollup>, Vec<(usize, bool, Rollup)>);

/// Views `v0`.. under an earlier one, none or one not listed; closed children `cN` are never listed.
fn views() -> impl Strategy<Value = Vec<View>> {
    let one =
        (0usize..9, 0u8..3, settings(), of(word()), of(rollup()), vec((0usize..9, any::<bool>(), rollup()), 0..3));
    vec(one, 0..9).prop_map(|picks| {
        let mut n = 0;
        let view = |(i, (p, kind, settings, session, rollup, children)): (usize, Pick)| {
            let parent = match kind {
                0 if i > 0 => Some(format!("v{}", p % i)),
                1 => Some("gone".to_owned()),
                _ => None,
            };
            let mut child = |(k, listed, rollup): (usize, bool, Rollup)| {
                n += 1;
                Closed { id: if listed { format!("v{k}") } else { format!("c{n}") }, rollup }
            };
            let children = children.into_iter().map(&mut child).collect();
            let worktree = PathBuf::from("/w");
            View { id: format!("v{i}"), parent, session, worktree, settings, opened: 0, closed: None, rollup, children }
        };
        let mut list: Vec<View> = picks.into_iter().enumerate().map(view).collect();
        let ids: Vec<String> = list.iter().map(|v| v.id.clone()).collect();
        list.iter_mut().for_each(|v| v.children.retain(|c| c.id.starts_with('c') || ids.contains(&c.id)));
        list
    })
}

fn indent(l: &str) -> usize {
    l.len() - l.trim_start().len()
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(64))]

    #[test]
    fn a_view_tree_lists_each_view_by_depth_and_each_unlisted_closed_child_below_it(list in views()) {
        let text = tree(&list);
        if list.is_empty() {
            prop_assert_eq!(text, "no views\n");
            return Ok(());
        }
        let lines: Vec<&str> = text.lines().collect();
        let unlisted = list.iter().flat_map(|v| &v.children).filter(|c| c.id.starts_with('c')).count();
        prop_assert_eq!(lines.len(), list.len() + unlisted);
        let at = |id: &str| lines.iter().position(|l| l.trim_start() == id || l.trim_start().starts_with(&format!("{id} "))).unwrap();
        let parents: Vec<_> = list.iter().map(|v| (v.id.clone(), v.parent.clone())).collect();
        for (v, depth) in list.iter().zip(depths(&parents)) {
            prop_assert_eq!(indent(lines[at(&v.id)]), 2 * depth);
            for c in v.children.iter().filter(|c| c.id.starts_with('c')) {
                let l = lines[at(&c.id)];
                prop_assert_eq!(indent(l), 2 * depth + 2);
                prop_assert!(l.contains(" closed: ") && at(&c.id) > at(&v.id));
            }
        }
    }

    #[test]
    fn a_view_line_names_only_what_is_set(list in views()) {
        for v in &list {
            let l = line(v);
            let s = &v.settings;
            prop_assert!(l.starts_with(&v.id));
            prop_assert_eq!(l.contains(&format!(" [{}]", s.paths.join(", "))), !s.paths.is_empty());
            prop_assert_eq!(l.contains(" raise "), !s.raise.is_empty());
            prop_assert_eq!(l.contains(" session "), v.session.is_some());
            prop_assert_eq!(l.contains(" closed: "), v.rollup.is_some());
        }
    }
}
