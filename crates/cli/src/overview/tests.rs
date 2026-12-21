//! What `session watch` prints for each state.

use std::path::PathBuf;

use archagent_daemon::protocol::{Change, Claim, Open, Overview, Place, Rules};
use proptest::collection::vec;
use proptest::option::of;
use proptest::prelude::*;

use super::{state, text};
use crate::tests::arb::{summary, word};

fn open() -> impl Strategy<Value = Open> {
    (word(), any::<bool>(), word(), 0u32..99, word()).prop_map(|(key, enforce, path, line, message)| Open {
        key,
        enforce,
        path,
        line,
        message,
        fix: None,
    })
}

fn change() -> impl Strategy<Value = Change> {
    (0usize..4, summary(), 0usize..4, 0usize..4, vec(open(), 0..4))
        .prop_map(|(files, summary, enforce, warn, open)| Change { files, summary, enforce, warn, open })
}

fn place() -> impl Strategy<Value = Place> {
    let rules = (0usize..3, 0usize..3).prop_map(|(enforce, warn)| Rules { sha: "s".into(), enforce, warn });
    (word(), of(rules), of(change()), of(word())).prop_map(|(root, rules, change, error)| Place {
        root: PathBuf::from(format!("/{root}")),
        rules,
        change,
        error,
    })
}

fn claim(k: usize) -> Claim {
    let (id, session, scope) = (format!("c{k}"), "s".to_owned(), "src/**".to_owned());
    Claim {
        id,
        session,
        worktree: "/w".into(),
        scope,
        blob: None,
        reason: None,
        at: 0,
        released: None,
        ended: false,
        shared: vec![],
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(64))]

    #[test]
    fn a_state_is_a_line_per_worktree_open_finding_and_claim_then_a_blank_line(
        worktrees in vec(place(), 0..4), claims in 0usize..3,
    ) {
        let claims: Vec<Claim> = (0..claims).map(claim).collect();
        let open: usize = worktrees.iter().filter_map(|p| p.change.as_ref()).map(|c| c.open.len()).sum();
        let now = Overview { session: "s".into(), worktrees, claims, version: "v".into(), update: None };
        let out = text(&now);
        prop_assert!(out.ends_with('\n'));
        prop_assert_eq!(out.lines().count(), now.worktrees.len() + open + now.claims.len() + 1);
        prop_assert_eq!(out.lines().last(), Some(""));
        prop_assert_eq!(out.lines().filter(|l| l.starts_with("claim ")).count(), now.claims.len());
    }

    #[test]
    fn an_error_comes_before_missing_rules_and_missing_rules_before_the_check(p in place()) {
        let s = state(&p);
        match (&p.error, &p.rules, &p.change) {
            (Some(e), _, _) => prop_assert_eq!(s, format!("not checked: {e}")),
            (None, None, _) => prop_assert_eq!(s, "no archagent.toml"),
            (None, Some(_), None) => prop_assert_eq!(s, "first check runs"),
            (None, Some(_), Some(c)) => {
                let files = if c.files == 1 { "1 file".to_owned() } else { format!("{} files", c.files) };
                let warn = if c.warn == 1 { "1 warning".to_owned() } else { format!("{} warnings", c.warn) };
                let want = format!("{files} changed, {} must be fixed, {warn}, {} from before", c.enforce, c.summary.unchanged);
                prop_assert_eq!(s, want);
            }
        }
    }
}
