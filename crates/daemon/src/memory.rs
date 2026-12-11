//! Returns freed heap to the OS once the pool is idle. glibc gives it back with `malloc_trim`; macOS
//! malloc accepts the call but freed nothing on Darwin 27 (dev notes, 2026-12-09).

#[cfg(target_os = "macos")]
pub fn relieve() {
    unsafe extern "C" {
        fn malloc_zone_pressure_relief(zone: *mut libc::c_void, goal: libc::size_t) -> libc::size_t;
    }
    // SAFETY: a null zone means all zones; a goal of 0 asks for as much as possible.
    unsafe { malloc_zone_pressure_relief(std::ptr::null_mut(), 0) };
}

#[cfg(all(target_os = "linux", target_env = "gnu"))]
pub fn relieve() {
    // SAFETY: malloc_trim only releases free memory at the top of the heap and in free pages.
    unsafe { libc::malloc_trim(0) };
}

#[cfg(not(any(target_os = "macos", all(target_os = "linux", target_env = "gnu"))))]
pub fn relieve() {}
