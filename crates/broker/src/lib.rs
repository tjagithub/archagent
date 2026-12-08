//! The daemon's message broker: bounded mailboxes with backpressure, a fixed worker pool
//! per-key actors, and machine-wide permits (ADR 15). No message waits in an unbounded queue.

mod capacity;
mod gate;
mod mailbox;
mod permits;
mod pool;
mod serial;

pub use capacity::{CRITICAL_FREE_PCT, Headroom, allowed};
pub use gate::Gate;
pub use mailbox::{Full, Mailbox, Recv, SendError};
pub use permits::{Permit, Permits};
pub use pool::{Pool, PoolError};
pub use serial::Serial;

#[cfg(test)]
mod tests;
