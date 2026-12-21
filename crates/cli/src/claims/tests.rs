//! What `claim acquire` and `claim list` print.

use std::path::PathBuf;

use archagent_daemon::protocol::{Claim, Claimed, Conflict};
use proptest::collection::vec;
use proptest::option::of;
use proptest::prelude::*;

use super::{SHOWN, claimed, line};
use crate::tests::arb::word;

fn claim() -> impl Strategy<Value = Claim> {
    (word(), word(), word(), of(word()), of(0i64..9), any::<bool>()).prop_map(
        |(id, session, scope, reason, released, ended)| Claim {
            id,
            session,
            worktree: PathBuf::from("/w"),
            scope,
            blob: None,
            reason,
            at: 0,
            released,
            ended,
            shared: vec![],
        },
    )
}

fn conflict() -> impl Strategy<Value = Conflict> {
    (claim(), 0usize..12).prop_map(|(claim, n)| Conflict { claim, files: (0..n).map(|k| format!("f{k}")).collect() })
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(64))]

    #[test]
    fn an_answer_says_what_was_claimed_and_shows_at_most_five_files_per_conflict(
        claim in of(claim()), files in 0usize..4, conflicts in vec(conflict(), 0..4),
    ) {
        let o = Claimed { claim: claim.clone(), files, conflicts: conflicts.clone() };
        let text = claimed(&o, "src/**");
        let mut lines = text.lines();
        let head = lines.next().unwrap();
        let want = match (&claim, files) {
            (Some(c), 0) => format!("claimed {} src/**: no files yet, so no overlap is found", c.id),
            (Some(c), 1) => format!("claimed {} src/**: 1 file", c.id),
            (Some(c), n) => format!("claimed {} src/**: {n} files", c.id),
            (None, _) => "not claimed: src/** overlaps another session's claim".to_owned(),
        };
        prop_assert_eq!(head, want);
        let rest: Vec<&str> = lines.collect();
        prop_assert_eq!(rest.len(), conflicts.len());
        for (l, c) in rest.iter().zip(&conflicts) {
            let shown = c.files.len().min(SHOWN);
            prop_assert_eq!(l.matches(", f").count() + usize::from(shown > 0), shown);
            let more = c.files.len().saturating_sub(SHOWN);
            prop_assert_eq!(l.ends_with(&format!(" and {more} more")), more > 0);
            prop_assert!(l.starts_with(&format!("  {} {} (session {}): ", c.claim.id, c.claim.scope, c.claim.session)), "{l}");
        }
    }

    #[test]
    fn a_listed_claim_shows_its_reason_and_why_it_lapsed(c in claim()) {
        let l = line(&c);
        prop_assert!(l.starts_with(&format!("{}  {}  session {}", c.id, c.scope, c.session)) && l.ends_with('\n'), "{l}");
        prop_assert_eq!(l.contains("  ("), c.reason.is_some());
        let rest = l.trim_end().strip_suffix("  session ended");
        prop_assert_eq!(rest.is_some(), c.ended);
        prop_assert_eq!(rest.unwrap_or(l.trim_end()).ends_with("  released"), c.released.is_some());
    }
}
