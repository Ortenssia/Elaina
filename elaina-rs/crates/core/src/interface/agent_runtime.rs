use futures::future::BoxFuture;
use serde_json::Value;

use crate::interface::{AppCommand, CommandResult};
use crate::Result;

/// Narrow host port required by governed Agent and dialogue services.
///
/// Runtime lifecycle, settings, storage, and security internals deliberately
/// stay outside this contract.
pub trait AgentRuntimePort: Send + Sync {
    fn dispatch_command<'a>(&'a self, command: AppCommand) -> BoxFuture<'a, Result<CommandResult>>;

    fn active_character_id(&self) -> String;

    fn effective_skin(&self) -> String;

    fn previous_committed_skin(&self) -> Option<String>;

    fn commit_skin<'a>(&'a self, skin_path: &'a str) -> BoxFuture<'a, Result<Value>>;
}
