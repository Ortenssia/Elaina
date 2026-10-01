//! Independent Stardust assistants and durable Agent tasks.
mod service;
pub(crate) use service::tool_schemas;
pub use service::{AgentToolHost, StardustAgentService};
#[cfg(test)]
mod tests;
