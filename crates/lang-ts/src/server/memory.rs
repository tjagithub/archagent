//! The resident size of a child, where the system tells it.

#[cfg(target_os = "macos")]
pub(super) fn resident(pid: u32) -> Option<u64> {
    // SAFETY: the struct is plain integers, so all zeroes is a value of it.
    let mut info: libc::proc_taskinfo = unsafe { std::mem::zeroed() };
    let size = size_of::<libc::proc_taskinfo>() as libc::c_int;
    let at = (&raw mut info).cast();
    // SAFETY: `at` points to `size` writable bytes.
    let read = unsafe { libc::proc_pidinfo(pid as libc::c_int, libc::PROC_PIDTASKINFO, 0, at, size) };
    (read == size).then_some(info.pti_resident_size)
}

#[cfg(target_os = "linux")]
pub(super) fn resident(pid: u32) -> Option<u64> {
    let statm = std::fs::read_to_string(format!("/proc/{pid}/statm")).ok()?;
    let pages: u64 = statm.split_whitespace().nth(1)?.parse().ok()?;
    // SAFETY: sysconf only reads a system value.
    let page = unsafe { libc::sysconf(libc::_SC_PAGESIZE) };
    Some(pages * u64::try_from(page).ok()?)
}

#[cfg(not(any(target_os = "macos", target_os = "linux")))]
pub(super) fn resident(_: u32) -> Option<u64> {
    None
}
