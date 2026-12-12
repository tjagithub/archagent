//! Signal properties: a change is seen, every observer wakes, and a past deadline returns at once.

use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

use archagent_broker::{Look, Signal};
use proptest::prelude::*;

proptest! {
    #![proptest_config(ProptestConfig::with_cases(128))]

    #[test]
    fn get_returns_the_last_update(values in prop::collection::vec((any::<i32>(), any::<bool>()), 0..20)) {
        let s = Signal::new(0);
        for (v, wake) in &values {
            s.update(|n| {
                *n = *v;
                *wake
            });
        }
        prop_assert_eq!(s.get(|n| *n), values.last().map_or(0, |v| v.0));
    }
}

#[test]
fn a_deadline_in_the_past_ends_the_wait_at_the_next_look() {
    let s = Signal::new(());
    let past = Instant::now();
    let mut looks = 0;
    let at = s.wait(|_, now| {
        looks += 1;
        if now >= past { Look::Done(now) } else { Look::Until(past) }
    });
    assert!(at >= past);
    assert_eq!(looks, 1);
}

#[test]
fn every_observer_wakes_for_one_change() {
    let s = Arc::new(Signal::new(false));
    let observers: Vec<_> = (0..3)
        .map(|_| {
            let s = s.clone();
            thread::spawn(move || s.wait(|ready, _| if *ready { Look::Done(()) } else { Look::Wait }))
        })
        .collect();
    s.update(|ready| {
        *ready = true;
        true
    });
    observers.into_iter().for_each(|o| o.join().unwrap());
}

#[test]
fn a_waiter_may_change_the_value_it_looks_at() {
    let s = Signal::new(3);
    let end = Instant::now() + Duration::from_secs(10);
    let steps = s.wait(|n, _| {
        *n -= 1;
        if *n == 0 { Look::Done("done") } else { Look::Until(Instant::now().min(end)) }
    });
    assert_eq!((steps, s.get(|n| *n)), ("done", 0));
}

#[test]
fn a_default_signal_holds_the_default_value() {
    let s: Signal<Vec<u8>> = Signal::default();
    assert!(s.get(Vec::is_empty));
}
