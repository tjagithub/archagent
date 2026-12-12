use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

use archagent_core::claims::{Holder, Joined};
use archagent_core::config::OnConflict;
use proptest::prelude::*;

use super::*;

fn now() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_secs() as i64
}

fn holder() -> impl Strategy<Value = Holder> {
    let who = ("c[0-9]{1,3}", "[a-z]{1,8}(/[a-z]{1,8})?", "[0-9a-f]{8}", prop::option::of("[A-Za-z ]{1,12}"));
    (who, 0i64..100_000, prop::option::of("[a-z ]{1,16}")).prop_map(|((claim, scope, session, title), age, reason)| {
        Holder { claim, scope, session, title, worktree: PathBuf::from("/w/tree"), since: now() - age, reason }
    })
}

fn joined_entry() -> impl Strategy<Value = Joined> {
    ("c[0-9]{1,3}", "[a-z]{1,8}", "[0-9a-f]{8}", prop::option::of("[A-Za-z ]{1,12}"))
        .prop_map(|(claim, scope, session, title)| Joined { claim, scope, session, title })
}

fn on() -> impl Strategy<Value = OnConflict> {
    prop_oneof![Just(OnConflict::Ask), Just(OnConflict::Deny)]
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(128))]

    #[test]
    fn a_conflict_names_every_holder_once_in_order(holders in prop::collection::vec(holder(), 0..4), path in "[a-z]{1,8}\\.rs", on in on()) {
        let (decision, text) = conflict(&holders, &path, on);
        prop_assert_eq!(decision, if on == OnConflict::Ask { "ask" } else { "deny" });
        prop_assert!(text.contains(&format!("{path} is in another session's claim")), "{}", text);
        prop_assert_eq!(text.contains("Nothing was written"), on == OnConflict::Deny);
        let lines: Vec<&str> = text.lines().filter(|l| l.starts_with("session ")).collect();
        prop_assert_eq!(lines.len(), holders.len());
        for (h, line) in holders.iter().zip(&lines) {
            let start = format!("{} claims {} ({}", who(&h.session, h.title.as_deref()), h.scope, h.claim);
            prop_assert!(line.starts_with(&start), "{line}");
            prop_assert!(line.ends_with(" in /w/tree."), "{line}");
            prop_assert_eq!(h.reason.as_ref().is_some_and(|r| line.contains(&format!(", {r}, for "))), h.reason.is_some());
        }
    }

    #[test]
    fn joined_writes_one_line_per_session(list in prop::collection::vec(joined_entry(), 0..5)) {
        let text = joined(&list);
        prop_assert_eq!(text.lines().count(), list.len());
        for (j, line) in list.iter().zip(text.lines()) {
            prop_assert!(line.starts_with("archagent: the user let session "));
            prop_assert!(line.contains(&format!("your claim {} ({})", j.scope, j.claim)), "{}", line);
        }
    }

    #[test]
    fn ago_never_panics_and_always_names_a_unit(since in any::<i64>()) {
        let text = ago(since);
        prop_assert!(text == "under a minute" || text.ends_with(" min") || text.ends_with(" h"), "{text}");
    }

    #[test]
    fn ago_counts_minutes_below_two_hours_then_hours(minutes in 0i64..10_000) {
        // Half a minute of margin keeps the clock tick between the two reads out of the result.
        let text = ago(now() - minutes * 60 - 30);
        let want = match minutes {
            0 => "under a minute".to_string(),
            m if m < 120 => format!("{m} min"),
            m => format!("{} h", m / 60),
        };
        prop_assert_eq!(text, want);
    }
}

#[test]
fn a_claim_from_the_future_reads_as_under_a_minute() {
    assert_eq!(ago(now() + 3600), "under a minute");
}

#[test]
fn who_quotes_the_title_when_there_is_one() {
    assert_eq!(who("ab12", None), "session ab12");
    assert_eq!(who("ab12", Some("fix login")), "session ab12 (\"fix login\")");
}
