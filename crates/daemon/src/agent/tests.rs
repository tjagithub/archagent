//! The process lookups behind an agent's identity.

use std::os::unix::process::parent_id;
use std::path::Path;

use super::{ancestor, ps, start_time, start_times};

#[test]
fn the_nearest_ancestor_is_found_by_its_command_name() {
    let parent = parent_id();
    let comm = ps(&["-o", "comm=", "-p", &parent.to_string()]).unwrap();
    let name = Path::new(comm.trim()).file_name().unwrap().to_str().unwrap();
    assert_eq!(ancestor(name), Some(parent));
    assert_eq!(ancestor("archagent-no-such-program"), None, "the search ends at the first process");
}

#[test]
fn only_processes_that_run_have_a_start_time() {
    let me = std::process::id();
    assert!(start_times(&[]).is_empty());
    let times = start_times(&[me, 100_000, u32::MAX]);
    assert_eq!(times.keys().collect::<Vec<_>>(), [&me]);
    assert_eq!(times.get(&me), start_time(me).as_ref());
}
