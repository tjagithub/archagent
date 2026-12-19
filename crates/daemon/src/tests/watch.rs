//! What the daemon notices by itself: new worktrees of a bare repository, whose directory lies in none of them, and
//! that nobody needs it any more.

use std::time::{Duration, Instant};

use archagent_broker::Look;

use super::repo::{Repo, git, opts, state};
use crate::{Options, watch};

#[test]
fn the_first_worktree_of_a_bare_repository_is_found() {
    worktree_added(false);
}

#[test]
fn another_worktree_of_a_bare_repository_is_found() {
    worktree_added(true);
}

fn worktree_added(to_others: bool) {
    let r = Repo::new();
    let top = r.dir.parent().unwrap();
    git(top, &["clone", "-q", "--bare", "repo", "bare"]);
    let bare = top.join("bare");
    if to_others {
        git(&bare, &["worktree", "add", "-q", "../one", "main"]);
    }
    let state = state(&bare, opts());
    watch::start(&state).unwrap();
    assert_eq!(state.rediscover().unwrap().contains(&top.join("one")), to_others);
    assert!(state.rediscover().unwrap().is_empty(), "known worktrees are not new");
    let watcher = state.join();
    git(&bare, &["worktree", "add", "-q", "-b", "two", "../two"]);
    let deadline = Instant::now() + Duration::from_secs(20);
    let found = state.board.wait(|_, now| match state.worktree_states().iter().any(|w| w.root == top.join("two")) {
        true => Look::Done(true),
        false if now >= deadline => Look::Done(false),
        false => Look::Until(deadline),
    });
    assert!(found);
    state.leave(watcher);
    state.stop();
}

#[test]
fn a_daemon_without_work_returns_memory_and_then_stops() {
    let r = Repo::with(Options { idle: Duration::from_millis(2500), ..opts() });
    drop(r.state.job());
    let began = Instant::now();
    r.state.live();
    assert!(r.state.is_stopping() && began.elapsed() >= Duration::from_millis(2000));
    r.state.live();
}
