//! The daemon's message broker: bounded mailboxes with backpressure, a fixed worker pool
//! per-key actors, and machine-wide permits (ADR 15). No message waits in an unbounded queue.

mod capacity;
mod mailbox;
mod permits;
mod pool;
mod serial;
mod signal;

pub use capacity::{CRITICAL_FREE_PCT, Headroom, allowed};
pub use mailbox::{Full, Mailbox, SendError};
pub use permits::{Permit, Permits};
pub use pool::{Pool, PoolError};
pub use serial::Serial;
pub use signal::{Look, Signal};

#[cfg(test)]
mod tests;
