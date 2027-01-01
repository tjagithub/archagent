//! Proptest strategies for the types that cross the wire, shared by the module tests.

use std::path::PathBuf;

use archagent_core::delivery::{Extent, Summary};
use archagent_core::finding::{Location, Metric};
use archagent_core::runtime::{Rollup, ViewSettings};
use archagent_core::{Compared, Finding, Level, Status};
use archagent_store::{Claim, Closed, Share, View};
use proptest::collection::{btree_map, vec};
use proptest::option::of;
use proptest::prelude::*;

use crate::protocol::{Event, Notice, ViewClosed};

pub(crate) fn text() -> impl Strategy<Value = String> {
    prop_oneof!["[a-z0-9_./:-]{0,12}", any::<String>()]
}

pub(crate) fn path() -> impl Strategy<Value = PathBuf> {
    "(/[a-z0-9._-]{1,8}){0,4}".prop_map(PathBuf::from)
}

/// Quarters parse back exactly from JSON text.
pub(crate) fn number() -> impl Strategy<Value = f64> {
    (0u32..40_000).prop_map(|n| f64::from(n) / 4.0)
}

pub(crate) fn level() -> impl Strategy<Value = Level> {
    prop_oneof![Just(Level::Off), Just(Level::Observe), Just(Level::Warn), Just(Level::Enforce)]
}

pub(crate) fn status() -> impl Strategy<Value = Status> {
    prop_oneof![
        Just(Status::New),
        Just(Status::Worsened),
        Just(Status::Unchanged),
        Just(Status::Improved),
        Just(Status::Resolved)
    ]
}

pub(crate) fn extent() -> impl Strategy<Value = Extent> {
    prop_oneof![Just(Extent::Change), Just(Extent::Touched), Just(Extent::Global)]
}

pub(crate) fn summary() -> impl Strategy<Value = Summary> {
    vec(0usize..1000, 6).prop_map(|n| Summary {
        new: n[0],
        worsened: n[1],
        unchanged: n[2],
        improved: n[3],
        resolved: n[4],
        accepted: n[5],
    })
}

fn location() -> impl Strategy<Value = Location> {
    (text(), any::<u32>(), of(text())).prop_map(|(path, line, note)| Location { path, line, note })
}

fn metric() -> impl Strategy<Value = Metric> {
    (text(), number(), number()).prop_map(|(name, value, budget)| Metric { name, value, budget })
}

pub(crate) fn finding() -> impl Strategy<Value = Finding> {
    let head = ((text(), text()), text(), text(), any::<u32>(), of(text()), text());
    let tail = (of(text()), of(metric()), vec(location(), 0..3), level(), vec(text(), 0..3));
    (head, tail).prop_map(
        |(((module, name), key, path, line, symbol, message), (fix, metric, related, level, views))| Finding {
            module,
            name,
            key,
            path,
            line,
            symbol,
            message,
            fix,
            metric,
            related,
            level,
            views,
        },
    )
}

pub(crate) fn compared() -> impl Strategy<Value = Compared> {
    (status(), finding(), of(number()), vec(text(), 0..2)).prop_map(|(status, finding, before, accepted)| Compared {
        status,
        finding,
        before,
        accepted,
    })
}

pub(crate) fn rollup() -> impl Strategy<Value = Rollup> {
    let modules = btree_map(text(), 0usize..100, 0..3);
    (summary(), any::<bool>(), modules, vec(text(), 0..3), of(text()))
        .prop_map(|(summary, fails, modules, deferred, error)| Rollup { summary, fails, modules, deferred, error })
}

pub(crate) fn settings() -> impl Strategy<Value = ViewSettings> {
    let raise = btree_map(text(), level(), 0..3);
    (of(text()), vec(text(), 0..3), of(text()), of(extent()), of(0usize..100), raise).prop_map(
        |(name, paths, base, extent, budget, raise)| ViewSettings { name, paths, base, extent, budget, raise },
    )
}

pub(crate) fn view() -> impl Strategy<Value = View> {
    let ids = (text(), of(text()), of(text()), path());
    let rest = (settings(), any::<i64>(), of(any::<i64>()), of(rollup()), vec((text(), rollup()), 0..2));
    (ids, rest).prop_map(|((id, parent, session, worktree), (settings, opened, closed, rollup, children))| View {
        id,
        parent,
        session,
        worktree,
        settings,
        opened,
        closed,
        rollup,
        children: children.into_iter().map(|(id, rollup)| Closed { id, rollup }).collect(),
    })
}

fn share() -> impl Strategy<Value = Share> {
    (text(), of(text()), any::<i64>(), any::<bool>()).prop_map(|(session, title, at, told)| Share {
        session,
        title,
        at,
        told,
    })
}

pub(crate) fn claim() -> impl Strategy<Value = Claim> {
    let ids = (text(), text(), path(), text());
    let rest = (of(text()), any::<i64>(), of(any::<i64>()), any::<bool>(), vec(share(), 0..2));
    (ids, rest).prop_map(|((id, session, worktree, scope), (reason, at, released, ended, shared))| Claim {
        id,
        session,
        worktree,
        scope,
        blob: None,
        reason,
        at,
        released,
        ended,
        shared,
    })
}

prop_compose! {
    pub(crate) fn event()(
        seq in any::<u32>(), worktree in path(), branch in of(text()), appeared in vec(compared(), 0..4),
        cleared in vec(compared(), 0..3), more in 0usize..50, missed in any::<u32>(), summary in summary(),
        fails in any::<bool>(),
    ) -> Event {
        let (seq, missed) = (u64::from(seq), u64::from(missed));
        Event { seq, worktree, branch, appeared, cleared, more, missed, summary, fails }
    }
}

pub(crate) fn notice() -> impl Strategy<Value = Notice> {
    let closed = (any::<u32>(), any::<u32>(), view()).prop_map(|(seq, missed, view)| {
        Notice::ViewClosed(Box::new(ViewClosed { seq: seq.into(), missed: missed.into(), view }))
    });
    prop_oneof![event().prop_map(Notice::FindingsChanged), closed]
}
