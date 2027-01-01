//! Config, module levels, views, findings and delivery shared by every archagent crate.

pub mod claims;
pub mod clash;
pub mod config;
pub mod contexts;
pub mod delivery;
pub mod dialect;
pub mod doc;
pub mod facts;
pub mod finding;
pub mod folder;
pub mod glob;
pub mod inbox;
pub mod init;
pub mod level;
pub mod lines;
pub mod markdown;
pub mod moves;
pub mod names;
pub mod runtime;
pub mod scope;
pub mod settings;
pub mod symbols;
#[cfg(test)]
mod tests;
pub mod view;
mod wire;

pub use config::Config;
pub use finding::{Compared, Finding, Status};
pub use level::Level;
pub use view::{Effective, Policy};
