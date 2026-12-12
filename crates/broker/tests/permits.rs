//! Permit properties: never more holders than slots, distinct slots, and a drop frees exactly one.

use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};

use archagent_broker::Permits;
use proptest::prelude::*;

static DIRS: AtomicUsize = AtomicUsize::new(0);

/// A fresh directory under the system temp dir, removed on drop.
struct Dir(PathBuf);

impl Dir {
    fn new() -> Self {
        let n = DIRS.fetch_add(1, Ordering::SeqCst);
        let dir = std::env::temp_dir().join(format!("archagent-permit-props-{}-{n}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        Self(dir)
    }
}

impl Drop for Dir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(32))]

    #[test]
    fn holders_never_exceed_the_slots_and_a_drop_frees_one(slots in 0usize..6, freed in any::<prop::sample::Index>()) {
        let dir = Dir::new();
        let permits = Permits::new(&dir.0, slots);
        let n = slots.max(1);
        prop_assert_eq!(permits.slots(), n);
        let mut held: Vec<_> = (0..n).map(|_| permits.try_acquire().unwrap().expect("a free slot")).collect();
        let mut taken: Vec<usize> = held.iter().map(|p| p.slot().unwrap()).collect();
        taken.sort_unstable();
        prop_assert_eq!(taken, (0..n).collect::<Vec<_>>(), "distinct slots, all in range");
        prop_assert!(permits.try_acquire().unwrap().is_none());
        prop_assert_eq!(permits.held(), n);
        let gone = held.remove(freed.index(n)).slot();
        prop_assert_eq!(permits.held(), n - 1);
        let again = permits.try_acquire().unwrap().expect("the freed slot");
        prop_assert_eq!(again.slot(), gone);
    }

    #[test]
    fn a_smaller_pool_on_the_same_directory_uses_only_its_slots(wide in 2usize..6, narrow in 1usize..6) {
        prop_assume!(narrow < wide);
        let dir = Dir::new();
        let (big, small) = (Permits::new(&dir.0, wide), Permits::new(&dir.0, narrow));
        let held: Vec<_> = std::iter::from_fn(|| small.try_acquire().unwrap()).take(wide + 1).collect();
        prop_assert_eq!(held.len(), narrow);
        prop_assert!(held.iter().all(|p| p.slot().is_some_and(|s| s < narrow)));
        prop_assert_eq!(big.held(), narrow);
        let rest: Vec<_> = std::iter::from_fn(|| big.try_acquire().unwrap()).take(wide + 1).collect();
        prop_assert_eq!(rest.len(), wide - narrow);
    }
}

#[test]
fn held_does_not_count_its_own_probe() {
    let dir = Dir::new();
    let permits = Permits::new(&dir.0, 3);
    assert_eq!(permits.held(), 0);
    assert_eq!(permits.held(), 0, "the probe let go of every slot");
    let _one = permits.acquire();
    assert_eq!(permits.held(), 1);
}
