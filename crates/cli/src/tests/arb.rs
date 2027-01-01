//! Proptest strategies for what the CLI prints. Text has no line breaks, so lines can be counted.

use std::path::PathBuf;

use archagent_core::delivery::Summary;
use archagent_core::runtime::Rollup;
use archagent_core::{Compared, Finding, Level, Status};
use archagent_daemon::protocol::{EndReason, Session};
use proptest::collection::{btree_map, vec};
use proptest::option::of;
use proptest::prelude::*;

pub(crate) fn word() -> impl Strategy<Value = String> {
    "[a-z0-9_./:-]{1,10}"
}

pub(crate) fn level() -> impl Strategy<Value = Level> {
    prop_oneof![Just(Level::Off), Just(Level::Observe), Just(Level::Warn), Just(Level::Enforce)]
}

pub(crate) fn summary() -> impl Strategy<Value = Summary> {
    vec(0usize..100, 6).prop_map(|n| Summary {
        new: n[0],
        worsened: n[1],
        unchanged: n[2],
        improved: n[3],
        resolved: n[4],
        accepted: n[5],
    })
}

pub(crate) fn rollup() -> impl Strategy<Value = Rollup> {
    let modules = btree_map(word(), 0usize..9, 0..3);
    (summary(), any::<bool>(), modules, of(word())).prop_map(|(summary, fails, modules, error)| Rollup {
        summary,
        fails,
        modules,
        deferred: vec![],
        error,
    })
}

pub(crate) fn compared() -> impl Strategy<Value = Compared> {
    let status = prop_oneof![Just(Status::New), Just(Status::Worsened), Just(Status::Resolved)];
    (status, word(), word(), 0u32..500, word(), of(word()), level(), vec(word(), 0..2)).prop_map(
        |(status, module, path, line, message, fix, level, accepted)| {
            let key = format!("{module}:{path}");
            let (symbol, metric, related, views) = (None, None, vec![], vec![]);
            let name = module.clone();
            let finding =
                Finding { module, name, key, path, line, symbol, message, fix, metric, related, level, views };
            Compared { status, finding, before: None, accepted }
        },
    )
}

type Pick = (usize, u8, Option<u32>, Option<String>, u8);

/// Sessions `s0`.. whose parent is an earlier one, none, or one not listed.
pub(crate) fn forest(most: usize) -> impl Strategy<Value = Vec<Session>> {
    vec((0usize..most, 0u8..3, of(0u32..9), of(word()), 0u8..3), 0..most).prop_map(|picks| {
        let parent = |i: usize, p: usize, kind: u8| match kind {
            0 if i > 0 => Some(format!("s{}", p % i)),
            1 => Some("gone".to_owned()),
            _ => None,
        };
        let session = |(i, (p, kind, pid, label, end)): (usize, Pick)| Session {
            id: format!("s{i}"),
            parent: parent(i, p, kind),
            worktree: PathBuf::from(format!("/w{i}")),
            client: None,
            label,
            title: None,
            harness: (i % 2 == 0).then(|| "claude".to_owned()),
            pid,
            pid_start: None,
            start_commit: None,
            worktrees: Default::default(),
            elsewhere: None,
            started: 0,
            last_seen: 0,
            ended: (end > 0).then_some(1),
            end_reason: [None, Some(EndReason::Request), Some(EndReason::ProcessExited)][usize::from(end)],
        };
        picks.into_iter().enumerate().map(session).collect()
    })
}

/// How deep each item sits under the listed parents.
pub(crate) fn depths(parents: &[(String, Option<String>)]) -> Vec<usize> {
    let depth = |mut at: usize| {
        let mut d = 0;
        while let Some(p) = &parents[at].1
            && let Some(up) = parents.iter().position(|(id, _)| id == p)
        {
            (d, at) = (d + 1, up);
        }
        d
    };
    (0..parents.len()).map(depth).collect()
}
