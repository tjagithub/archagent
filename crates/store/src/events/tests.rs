use proptest::prelude::*;

use crate::Store;

#[test]
fn nothing_follows_the_last_possible_number() {
    let s = Store::in_memory().unwrap();
    s.append_event(b"a").unwrap();
    assert!(s.events_after(u64::MAX).unwrap().is_empty());
    assert_eq!(s.events_after(0).unwrap(), [(1, b"a".to_vec())]);
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(32))]

    #[test]
    fn events_count_from_one_and_replay_after_any_point(
        payloads in prop::collection::vec(prop::collection::vec(any::<u8>(), 0..8), 0..40),
        after in 0u64..45,
    ) {
        let s = Store::in_memory().unwrap();
        for (i, p) in payloads.iter().enumerate() {
            prop_assert_eq!(s.append_event(p).unwrap(), i as u64 + 1);
        }
        let numbered = payloads.iter().enumerate().map(|(i, p)| (i as u64 + 1, p.clone()));
        prop_assert_eq!(s.events_after(after).unwrap(), numbered.filter(|(n, _)| *n > after).collect::<Vec<_>>());
    }
}
