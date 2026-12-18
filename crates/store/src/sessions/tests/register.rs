//! MC/DC of the fast path in `register`: client given, client known, nothing to renew, seen lately.

use std::path::PathBuf;

use super::super::put;
use crate::{NewSession, SESSIONS, Store, now};

fn new(client: Option<&str>, pid: Option<u32>) -> NewSession {
    NewSession { worktree: PathBuf::from("/repo"), client: client.map(Into::into), pid, ..NewSession::default() }
}

/// A store whose client `k` owns session 1, last seen `ago` seconds back.
fn seen_ago(ago: i64) -> Store {
    let s = Store::in_memory().unwrap();
    let mut session = s.register(&new(Some("k"), Some(7))).unwrap();
    session.last_seen = now() - ago;
    s.with(|db| {
        let tx = db.begin_write()?;
        put(&mut tx.open_table(SESSIONS)?, &session)?;
        Ok(tx.commit()?)
    })
    .unwrap();
    s
}

#[test]
fn register_takes_the_fast_path_only_when_every_condition_holds() {
    // (client, pid, last seen ago) -> (id, read only: the stored last_seen comes back)
    let cases = [
        ("all hold", Some("k"), Some(7), 30, "1", true),
        ("no client", None, Some(7), 30, "2", false),
        ("unknown client", Some("other"), Some(7), 30, "2", false),
        ("new process", Some("k"), Some(8), 30, "1", false),
        ("seen long ago", Some("k"), Some(7), 90, "1", false),
    ];
    for (name, client, pid, ago, id, kept) in cases {
        let s = seen_ago(ago);
        let before = s.session("1").unwrap().last_seen;
        let got = s.register(&new(client, pid)).unwrap();
        assert_eq!(got.id, id, "{name}");
        assert_eq!(got.last_seen == before, kept, "{name}: last_seen {}", got.last_seen);
        assert_eq!(s.session("1").unwrap().pid, pid.filter(|_| client == Some("k")).or(Some(7)), "{name}");
    }
}
