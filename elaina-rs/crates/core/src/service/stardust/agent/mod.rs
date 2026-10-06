//! Independent Stardust assistants and durable Agent tasks.
mod service;
pub use service::{AgentToolHost, StardustAgentService};
#[cfg(test)]
mod tests;
