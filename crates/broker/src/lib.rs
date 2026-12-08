//! The daemon's message broker: bounded mailboxes with backpressure, a fixed worker pool
//! and per-key actors (ADR 15). No message waits in an unbounded queue.

mod capacity;
mod gate;
mod mailbox;
mod pool;
mod serial;

pub use capacity::{CRITICAL_FREE_PCT, Headroom, allowed};
pub use gate::Gate;
pub use mailbox::{Full, Mailbox, Recv, SendError};
pub use pool::{Pool, PoolError};
pub use serial::Serial;

#[cfg(test)]
mod tests;
