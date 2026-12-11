//! Samples the load and free memory of the machine (ADR 15).

use archagent_broker::Headroom;

pub fn sample() -> Headroom {
    let cores = std::thread::available_parallelism().map_or(1, |n| n.get());
    Headroom { cores, load: load1(), mem_free_pct: mem_free_pct() }
}

fn load1() -> f64 {
    let mut avg = [0f64; 3];
    // SAFETY: getloadavg writes at most 3 doubles into a buffer of 3.
    let n = unsafe { libc::getloadavg(avg.as_mut_ptr(), 3) };
    if n >= 1 { avg[0] } else { 0.0 }
}

#[cfg(target_os = "macos")]
fn mem_free_pct() -> Option<u8> {
    let mut level: libc::c_int = 0;
    let mut size = std::mem::size_of::<libc::c_int>();
    let name = c"kern.memorystatus_level";
    // SAFETY: the name is NUL-terminated and `size` is the size of the output buffer.
    let rc = unsafe { libc::sysctlbyname(name.as_ptr(), (&raw mut level).cast(), &mut size, std::ptr::null_mut(), 0) };
    (rc == 0).then(|| level.clamp(0, 100) as u8)
}

#[cfg(target_os = "linux")]
fn mem_free_pct() -> Option<u8> {
    let info = std::fs::read_to_string("/proc/meminfo").ok()?;
    let field =
        |name: &str| info.lines().find_map(|l| l.strip_prefix(name)?.split_whitespace().next()?.parse::<u64>().ok());
    let (available, total) = (field("MemAvailable:")?, field("MemTotal:")?);
    (total > 0).then(|| (available * 100 / total).min(100) as u8)
}

#[cfg(not(any(target_os = "macos", target_os = "linux")))]
fn mem_free_pct() -> Option<u8> {
    None
}
