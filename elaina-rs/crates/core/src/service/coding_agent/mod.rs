//! Coding session proposals, approval, execution and persisted status.

pub mod adapter_registry;
pub mod approval;
pub mod capabilities;
pub mod events;
pub mod plan;
pub mod prepare;
pub mod runner;
pub mod session;
pub mod store;

#[cfg(test)]
mod tests;
