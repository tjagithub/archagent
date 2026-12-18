//! Process exits as events from the kernel: kqueue on macOS and BSD, pidfds in an epoll set on Linux.

use std::collections::BTreeSet;
use std::io;
use std::os::fd::OwnedFd;
use std::sync::Mutex;

use crate::lock;

pub(crate) struct Exits {
    queue: OwnedFd,
    watched: Mutex<BTreeSet<u32>>,
}

impl Exits {
    pub fn new() -> io::Result<Self> {
        Ok(Self { queue: sys::queue()?, watched: Mutex::default() })
    }

    /// Reports this process's exit once from `next`. The error is `ESRCH` when it has already exited.
    pub fn watch(&self, pid: u32) -> io::Result<()> {
        let mut watched = lock(&self.watched);
        if !watched.contains(&pid) {
            sys::add(&self.queue, pid)?;
            watched.insert(pid);
        }
        Ok(())
    }

    pub fn watches(&self, pid: u32) -> bool {
        lock(&self.watched).contains(&pid)
    }

    /// Blocks until a watched process exits.
    pub fn next(&self) -> io::Result<u32> {
        loop {
            match sys::wait(&self.queue) {
                Ok(pid) => {
                    lock(&self.watched).remove(&pid);
                    return Ok(pid);
                }
                Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
                Err(e) => return Err(e),
            }
        }
    }
}

fn check(rc: libc::c_int) -> io::Result<libc::c_int> {
    if rc < 0 { Err(io::Error::last_os_error()) } else { Ok(rc) }
}

#[cfg(not(target_os = "linux"))]
mod sys {
    use std::io;
    use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};
    use std::ptr::{null, null_mut};

    use super::check;

    pub fn queue() -> io::Result<OwnedFd> {
        // SAFETY: kqueue takes no arguments; the new descriptor has no other owner.
        let fd = unsafe { OwnedFd::from_raw_fd(check(libc::kqueue())?) };
        // SAFETY: fcntl with F_SETFD only changes the flags of our own descriptor.
        check(unsafe { libc::fcntl(fd.as_raw_fd(), libc::F_SETFD, libc::FD_CLOEXEC) })?;
        Ok(fd)
    }

    fn empty() -> libc::kevent {
        // SAFETY: kevent is plain integers and a pointer, for which zero is valid.
        unsafe { std::mem::zeroed() }
    }

    pub fn add(queue: &OwnedFd, pid: u32) -> io::Result<()> {
        let mut e = empty();
        e.ident = pid as _;
        e.filter = libc::EVFILT_PROC;
        e.flags = libc::EV_ADD | libc::EV_ONESHOT;
        e.fflags = libc::NOTE_EXIT;
        // SAFETY: one change is read from `e`; no events are written.
        check(unsafe { libc::kevent(queue.as_raw_fd(), &raw const e, 1, null_mut(), 0, null()) }).map(drop)
    }

    pub fn wait(queue: &OwnedFd) -> io::Result<u32> {
        let mut e = empty();
        // SAFETY: room for one event in `e`; a null timeout blocks.
        check(unsafe { libc::kevent(queue.as_raw_fd(), null(), 0, &raw mut e, 1, null()) })?;
        Ok(e.ident as u32)
    }
}

#[cfg(target_os = "linux")]
mod sys {
    use std::io;
    use std::os::fd::{AsRawFd, FromRawFd, IntoRawFd, OwnedFd, RawFd};

    use super::check;

    pub fn queue() -> io::Result<OwnedFd> {
        // SAFETY: the new descriptor has no other owner.
        unsafe { Ok(OwnedFd::from_raw_fd(check(libc::epoll_create1(libc::EPOLL_CLOEXEC))?)) }
    }

    /// The event carries the PID and its pidfd; `wait` closes the pidfd.
    pub fn add(queue: &OwnedFd, pid: u32) -> io::Result<()> {
        // SAFETY: pidfd_open takes a PID and flags, and returns a new descriptor with no other owner.
        let fd = unsafe { OwnedFd::from_raw_fd(check(libc::syscall(libc::SYS_pidfd_open, pid, 0) as RawFd)?) };
        let data = (fd.as_raw_fd() as u64) << 32 | u64::from(pid);
        let mut e = libc::epoll_event { events: (libc::EPOLLIN | libc::EPOLLONESHOT) as u32, u64: data };
        // SAFETY: both descriptors are open and `e` outlives the call.
        check(unsafe { libc::epoll_ctl(queue.as_raw_fd(), libc::EPOLL_CTL_ADD, fd.as_raw_fd(), &raw mut e) })?;
        let _ = fd.into_raw_fd();
        Ok(())
    }

    pub fn wait(queue: &OwnedFd) -> io::Result<u32> {
        let mut e = libc::epoll_event { events: 0, u64: 0 };
        // SAFETY: room for one event in `e`; a timeout of -1 blocks.
        check(unsafe { libc::epoll_wait(queue.as_raw_fd(), &raw mut e, 1, -1) })?;
        let data = e.u64;
        // SAFETY: `add` gave up this pidfd, and EPOLLONESHOT reports each one once.
        drop(unsafe { OwnedFd::from_raw_fd((data >> 32) as RawFd) });
        Ok(data as u32)
    }
}

#[cfg(test)]
mod tests {
    use std::process::Command;

    use super::*;

    #[test]
    fn an_exit_is_reported_once_and_a_gone_process_is_an_error() {
        let exits = Exits::new().unwrap();
        let spawn = || Command::new("sleep").arg("60").spawn().unwrap();
        let (mut a, mut b) = (spawn(), spawn());
        for pid in [a.id(), a.id(), b.id()] {
            exits.watch(pid).unwrap();
        }
        assert!(exits.watches(a.id()));
        a.kill().unwrap();
        a.wait().unwrap();
        assert_eq!(exits.next().unwrap(), a.id());
        assert!(!exits.watches(a.id()));
        b.kill().unwrap();
        b.wait().unwrap();
        assert_eq!(exits.next().unwrap(), b.id(), "the first exit came once, though it was watched twice");
        assert_eq!(exits.watch(a.id()).unwrap_err().raw_os_error(), Some(libc::ESRCH));
    }

    #[test]
    fn exits_machine_table_walks_watch_twice_exit_and_gone() {
        let exits = Exits::new().unwrap();
        let mut child = Command::new("sleep").arg("60").spawn().unwrap();
        let pid = child.id();
        assert!(!exits.watches(pid), "unwatched");
        exits.watch(pid).unwrap();
        exits.watch(pid).unwrap();
        assert!(exits.watches(pid), "watched once, though asked twice");
        child.kill().unwrap();
        child.wait().unwrap();
        assert_eq!(exits.next().unwrap(), pid);
        assert!(!exits.watches(pid), "reported, then forgotten");
        let err = exits.watch(pid).unwrap_err();
        assert_eq!((err.raw_os_error(), exits.watches(pid)), (Some(libc::ESRCH), false), "gone: refused");
        assert!(check(-1).is_err() && check(0).is_ok());
    }
}
