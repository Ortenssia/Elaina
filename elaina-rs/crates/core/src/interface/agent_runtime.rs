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

    /// Bounded user-curated companion reference data, never instructions or RP state.
    fn handbook_context(&self, _query: &str) -> Result<Value> { Ok(Value::Null) }

    /// Sanitized rolling ambient shared context (`elaina.shared-context.v1`) for Companion turns.
    fn shared_context_snapshot(&self) -> Result<Value> { Ok(Value::Null) }

    /// Current Companion state; null when the host/character does not own Lumos.
    fn record_companion_turn(&self, _turn_id: &str, _text: &str) -> Result<()> { Ok(()) }

    fn companion_state(&self) -> Result<Value> { Ok(Value::Null) }

    fn effective_skin(&self) -> String;

    fn previous_committed_skin(&self) -> Option<String>;

    fn commit_skin<'a>(&'a self, skin_path: &'a str) -> BoxFuture<'a, Result<Value>>;
}
