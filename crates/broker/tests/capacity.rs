//! Properties of `allowed`: always in bounds, and monotone in each kind of headroom.

use archagent_broker::{CRITICAL_FREE_PCT, Headroom, allowed};
use proptest::prelude::*;

fn headroom() -> impl Strategy<Value = Headroom> {
    let load = prop_oneof![0.0f64..64.0, any::<f64>()];
    (0usize..128, load, prop::option::of(0u8..=100)).prop_map(|(cores, load, mem_free_pct)| Headroom {
        cores,
        load,
        mem_free_pct,
    })
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(512))]

    #[test]
    fn allowed_is_between_one_and_max_for_any_input(max in 0usize..256, own in any::<usize>(), h in headroom()) {
        let n = allowed(max, own, &h);
        prop_assert!((1..=max.max(1)).contains(&n), "{n} for max {max}");
    }

    #[test]
    fn more_load_never_allows_more(max in 1usize..64, own in 0usize..64, h in headroom(), more in 0.0f64..32.0) {
        prop_assume!(h.load.is_finite());
        let busier = Headroom { load: h.load + more, ..h };
        prop_assert!(allowed(max, own, &busier) <= allowed(max, own, &h));
    }

    #[test]
    fn more_cores_own_checks_or_memory_never_allow_less(
        max in 1usize..64, own in 0usize..32, h in headroom(), extra in 0usize..32, pct in 0u8..=100,
    ) {
        let base = allowed(max, own, &h);
        let wider = Headroom { cores: h.cores + extra, ..h };
        prop_assert!(allowed(max, own, &wider) >= base);
        prop_assert!(allowed(max, own + extra, &h) >= base);
        if let Some(p) = h.mem_free_pct {
            let freer = Headroom { mem_free_pct: Some(p.max(pct)), ..h };
            prop_assert!(allowed(max, own, &freer) >= base);
        }
    }

    #[test]
    fn unknown_memory_counts_as_plenty(max in 1usize..64, own in 0usize..64, h in headroom(), pct in 30u8..=100) {
        let unknown = Headroom { mem_free_pct: None, ..h };
        prop_assert_eq!(allowed(max, own, &unknown), allowed(max, own, &Headroom { mem_free_pct: Some(pct), ..h }));
    }

    #[test]
    fn critical_memory_allows_exactly_one(max in 0usize..64, own in 0usize..64, h in headroom()) {
        prop_assert_eq!(h.critical(), h.mem_free_pct.is_some_and(|p| p < CRITICAL_FREE_PCT));
        if h.critical() {
            prop_assert_eq!(allowed(max, own, &h), 1);
        }
    }
}
