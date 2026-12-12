use std::collections::BTreeMap;

use archagent_core::inbox::{Mark, Marked};
use proptest::prelude::*;

use crate::Store;

const RECIPIENTS: [&str; 6] = ["view:v1", "view:v10", "view:v1 ", "view:v1!", "session:1", "v"];

fn mark() -> impl Strategy<Value = Mark> {
    prop::sample::select(vec![Mark::Delivered, Mark::Acked, Mark::Deferred])
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(64))]

    #[test]
    fn marks_read_back_per_recipient_and_the_last_write_wins(
        writes in prop::collection::vec((prop::sample::select(RECIPIENTS.to_vec()), prop::collection::vec(("\\PC{0,6}", mark()), 0..4)), 1..8),
    ) {
        let s = Store::in_memory().unwrap();
        let mut model: BTreeMap<(String, String), Marked> = BTreeMap::new();
        for (to, list) in &writes {
            let list: Vec<(String, Marked)> =
                list.iter().map(|(k, m)| (k.clone(), Marked::new(*m, Some(format!("warn:{k}")), None))).collect();
            s.mark(to, &list).unwrap();
            model.extend(list.into_iter().map(|(k, m)| ((to.to_string(), k), m)));
        }
        for to in RECIPIENTS {
            let got = s.marks(to).unwrap();
            prop_assert!(got.values().all(|m| m.at > 0), "the store stamps the time");
            let got: BTreeMap<String, Marked> = got.into_iter().map(|(k, m)| (k, Marked { at: 0, ..m })).collect();
            let want: BTreeMap<String, Marked> =
                model.iter().filter(|((r, _), _)| r == to).map(|((_, k), m)| (k.clone(), m.clone())).collect();
            prop_assert_eq!(got, want, "{}", to);
        }
    }

    #[test]
    fn a_mark_round_trips_through_json(m in mark(), print in prop::option::of("[a-z:0-9]{0,6}"), reason in prop::option::of("\\PC{0,8}"), at in any::<i64>()) {
        let marked = Marked { at, ..Marked::new(m, print, reason) };
        prop_assert_eq!(serde_json::from_slice::<Marked>(&serde_json::to_vec(&marked).unwrap()).unwrap(), marked);
    }
}
