//! Socket and lock paths, the machine sample and the default options.

use std::path::PathBuf;
use std::time::Duration;

use proptest::prelude::*;

use crate::{MAX_SOCKET_PATH, Options, headroom, lock_path, socket_path, start_lock_path};

fn dir() -> impl Strategy<Value = PathBuf> {
    "(/[a-zA-Z0-9 ._-]{1,40}){1,6}".prop_map(PathBuf::from)
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(128))]

    #[test]
    fn a_socket_path_is_short_enough_and_the_same_each_time(common in dir()) {
        let socket = socket_path(&common);
        prop_assert!(socket.as_os_str().len() < MAX_SOCKET_PATH.max(std::env::temp_dir().as_os_str().len() + 40));
        prop_assert_eq!(&socket, &socket_path(&common));
        let inside = common.join("archagent").join("daemon.sock");
        if inside.as_os_str().len() < MAX_SOCKET_PATH {
            prop_assert_eq!(socket, inside);
        } else {
            prop_assert!(socket.starts_with(std::env::temp_dir()), "{}", socket.display());
        }
    }

    #[test]
    fn two_long_common_dirs_get_two_sockets(a in dir(), b in dir()) {
        let long = |d: PathBuf| d.join("x".repeat(MAX_SOCKET_PATH));
        let (a, b) = (long(a), long(b));
        prop_assume!(a != b);
        prop_assert_ne!(socket_path(&a), socket_path(&b));
    }

    #[test]
    fn the_locks_lie_beside_each_other_in_the_common_dir(common in dir()) {
        let (lock, start) = (lock_path(&common), start_lock_path(&common));
        prop_assert_eq!(lock.parent(), start.parent());
        prop_assert!(lock.starts_with(&common) && lock != start);
    }
}

#[test]
fn a_machine_sample_stays_in_bounds() {
    let h = headroom::sample();
    assert!(h.cores >= 1);
    assert!(h.load.is_finite() && h.load >= 0.0, "load {}", h.load);
    assert!(h.mem_free_pct.is_none_or(|p| p <= 100));
    if cfg!(any(target_os = "macos", target_os = "linux")) {
        assert!(h.mem_free_pct.is_some(), "this platform reports free memory");
    }
}

#[test]
fn the_default_queue_holds_four_checks_per_worker() {
    let o = Options::default();
    assert!(o.workers >= 1);
    assert_eq!(o.queue, o.workers * 4);
    assert_eq!((o.quiescence, o.wait), (Duration::from_millis(300), Duration::from_secs(30)));
    if std::env::var_os("ARCHAGENT_IDLE_SECS").is_none() && std::env::var_os("ARCHAGENT_LINGER_SECS").is_none() {
        assert_eq!((o.idle, o.linger), (Duration::from_secs(1800), Duration::from_secs(60)));
    }
}
