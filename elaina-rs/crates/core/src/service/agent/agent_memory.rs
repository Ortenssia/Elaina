//! `capability.agent_memory` — governed wrapper over [`AgentMemoryStore`].
//!
//! Cross-session key-value memory for the agent loop. Operations: `set`, `get`,
//! `delete`, `search`, `list_keys`. Memory is scoped to the calling principal
//! (from the dispatch context `source`) and an optional namespace, so different
//! agents and topical groups never collide.

use std::sync::Arc;

use futures::future::BoxFuture;
use serde_json::{json, Value};

use crate::infra::database::agent_memory::{AgentMemoryEntry, AgentMemoryStore};
use crate::interface::{
    AppObject, Capability, CapabilityDescriptor, CapabilityInput, CapabilityKind, CapabilityOutput,
    ObjectMetadata, ObjectType,
};
use crate::runtime::agent_profile::validate_agent_profile_id;
use crate::{AppError, Result};

const MAX_KEY: usize = 255;
const MAX_VALUE: usize = 10_000;
const MAX_QUERY: usize = 500;
const MAX_NAMESPACE: usize = 64;
const READ_LIMIT: usize = 50;

/// Governed wrapper exposing [`AgentMemoryStore`] as `capability.agent_memory`.
pub struct AgentMemoryCapability {
    metadata: ObjectMetadata,
    descriptor: CapabilityDescriptor,
    store: Arc<AgentMemoryStore>,
}

impl AgentMemoryCapability {
    pub fn new(store: Arc<AgentMemoryStore>) -> Self {
        Self {
            metadata: ObjectMetadata::new(
                "capability.agent_memory",
                ObjectType::Capability,
                "Agent Memory Capability",
            ),
            descriptor: CapabilityDescriptor {
                id: "capability.agent_memory".into(),
                kind: CapabilityKind::Custom("agent_memory".into()),
                name: "Agent Memory".into(),
                input_schema: json!({
                    "type": "object",
                    "required": ["operation"],
                    "properties": {
                        "operation": {
                            "type": "string",
                            "enum": ["get", "set", "delete", "search", "list_keys"],
                            "description": "Memory operation to perform."
                        },
                        "key": {
                            "type": "string",
                            "description": "Key for get/set/delete (max 255 chars)."
                        },
                        "value": {
                            "type": "string",
                            "description": "Value for set (max 10000 chars)."
                        },
                        "query": {
                            "type": "string",
                            "description": "Search query for the search operation (max 500 chars)."
                        },
                        "namespace": {
                            "type": "string",
                            "description": "Optional namespace grouping related keys (default 'default', max 64 chars)."
                        }
                    },
                    "additionalProperties": false
                }),
                output_schema: json!({
                    "type": "object",
                    "required": ["success"],
                    "properties": {
                        "success": { "type": "boolean" },
                        "value": { "type": "string" },
                        "entries": { "type": "array" },
                        "total": { "type": "integer" }
                    }
                }),
                description: "Cross-session key-value memory for the agent, scoped per profile and namespace. Use it to remember facts, preferences, and working notes between turns and sessions.".into(),
                extra: json!({
                    "source": "system.agent",
                    "sensitivity": "safe",
                    "owner_layer": "service",
                    "owner_path": "service/agent/agent_memory",
                    "ui_category": "memory",
                    "agent_usable": true,
                    "requires_grant": false,
                    "execution_model": "sync",
                }),
            },
            store,
        }
    }
}

impl AppObject for AgentMemoryCapability {
    fn metadata(&self) -> &ObjectMetadata {
        &self.metadata
    }
}

fn entries_to_json(entries: &[AgentMemoryEntry]) -> Vec<Value> {
    entries
        .iter()
        .map(|entry| {
            json!({
                "key": entry.key,
                "value": entry.value,
                "updated_at": entry.updated_at,
            })
        })
        .collect()
}

impl Capability for AgentMemoryCapability {
    fn descriptor(&self) -> &CapabilityDescriptor {
        &self.descriptor
    }

    fn execute<'a>(&'a self, input: CapabilityInput) -> BoxFuture<'a, Result<CapabilityOutput>> {
        Box::pin(async move {
            let operation = input
                .payload
                .get("operation")
                .and_then(Value::as_str)
                .unwrap_or("");

            // Scope memory only to an explicitly authenticated agent source.
            // Missing or non-agent sources must never inherit the default
            // profile's namespace.
            let profile_id = input
                .context
                .get("source")
                .and_then(Value::as_str)
                .filter(|value| !value.is_empty())
                .ok_or_else(|| {
                    AppError::PermissionDenied(
                        "agent_memory requires an explicit agent profile source".into(),
                    )
                })?;
            validate_agent_profile_id(profile_id)?;

            let namespace = input
                .payload
                .get("namespace")
                .and_then(Value::as_str)
                .filter(|value| !value.is_empty())
                .unwrap_or("default");
            if namespace.chars().count() > MAX_NAMESPACE {
                return Err(AppError::Api(format!(
                    "namespace exceeds {MAX_NAMESPACE} characters"
                )));
            }

            let key = input.payload.get("key").and_then(Value::as_str);
            let payload = match operation {
                "set" => {
                    let key = require_field(key, "key")?;
                    ensure_len(key, MAX_KEY, "key")?;
                    let value =
                        require_field(input.payload.get("value").and_then(Value::as_str), "value")?;
                    ensure_len(value, MAX_VALUE, "value")?;
                    self.store.set(profile_id, namespace, key, value)?;
                    json!({ "success": true })
                }
                "get" => {
                    let key = require_field(key, "key")?;
                    ensure_len(key, MAX_KEY, "key")?;
                    match self.store.get(profile_id, namespace, key)? {
                        Some(value) => json!({ "success": true, "value": value }),
                        None => json!({ "success": false }),
                    }
                }
                "delete" => {
                    let key = require_field(key, "key")?;
                    ensure_len(key, MAX_KEY, "key")?;
                    let deleted = self.store.delete(profile_id, namespace, key)?;
                    json!({ "success": deleted })
                }
                "search" => {
                    let query =
                        require_field(input.payload.get("query").and_then(Value::as_str), "query")?;
                    ensure_len(query, MAX_QUERY, "query")?;
                    let entries = self
                        .store
                        .search(profile_id, namespace, query, READ_LIMIT)?;
                    json!({
                        "success": true,
                        "entries": entries_to_json(&entries),
                        "total": entries.len(),
                    })
                }
                "list_keys" => {
                    let entries = self.store.list_keys(profile_id, namespace, READ_LIMIT)?;
                    json!({
                        "success": true,
                        "entries": entries_to_json(&entries),
                        "total": entries.len(),
                    })
                }
                other => {
                    return Err(AppError::Api(format!(
                        "unknown agent_memory operation '{other}'"
                    )));
                }
            };

            Ok(CapabilityOutput {
                payload,
                artifacts: vec![],
            })
        })
    }
}

fn require_field<'a>(value: Option<&'a str>, field: &str) -> Result<&'a str> {
    match value {
        Some(value) if !value.is_empty() => Ok(value),
        _ => Err(AppError::Api(format!(
            "agent_memory requires a non-empty '{field}'"
        ))),
    }
}

fn ensure_len(value: &str, max: usize, field: &str) -> Result<()> {
    if value.chars().count() > max {
        return Err(AppError::Api(format!("{field} exceeds {max} characters")));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn capability() -> AgentMemoryCapability {
        let store = Arc::new(AgentMemoryStore::new_in_memory().unwrap());
        AgentMemoryCapability::new(store)
    }

    async fn run_as(cap: &AgentMemoryCapability, source: &str, payload: Value) -> CapabilityOutput {
        cap.execute(CapabilityInput {
            payload,
            context: json!({ "source": source }),
        })
        .await
        .unwrap()
    }

    async fn run(cap: &AgentMemoryCapability, payload: Value) -> CapabilityOutput {
        run_as(cap, "agent.elaina.default", payload).await
    }

    #[tokio::test]
    async fn set_then_get_via_capability() {
        let cap = capability();
        run(
            &cap,
            json!({ "operation": "set", "key": "city", "value": "Kyoto" }),
        )
        .await;
        let out = run(&cap, json!({ "operation": "get", "key": "city" })).await;
        assert_eq!(out.payload["success"], json!(true));
        assert_eq!(out.payload["value"], json!("Kyoto"));
    }

    #[tokio::test]
    async fn memory_is_isolated_between_agent_profile_sources() {
        let cap = capability();
        run_as(
            &cap,
            "agent.elaina.default",
            json!({ "operation": "set", "key": "secret", "value": "default-only" }),
        )
        .await;

        let custom = run_as(
            &cap,
            "agent.custom.reader",
            json!({ "operation": "get", "key": "secret" }),
        )
        .await;

        assert_eq!(custom.payload["success"], json!(false));
        assert!(custom.payload.get("value").is_none());
    }

    #[tokio::test]
    async fn memory_rejects_missing_empty_and_non_agent_sources() {
        let cap = capability();
        let contexts = [
            json!({}),
            json!({ "source": "" }),
            json!({ "source": "ui.frontend" }),
            json!({ "source": "plugin.weather" }),
        ];

        for context in contexts {
            let error = cap
                .execute(CapabilityInput {
                    payload: json!({ "operation": "get", "key": "secret" }),
                    context,
                })
                .await
                .unwrap_err();
            assert!(matches!(error, AppError::PermissionDenied(_)));
        }
    }

    #[tokio::test]
    async fn get_missing_reports_failure() {
        let cap = capability();
        let out = run(&cap, json!({ "operation": "get", "key": "absent" })).await;
        assert_eq!(out.payload["success"], json!(false));
    }

    #[tokio::test]
    async fn list_keys_returns_entries_and_total() {
        let cap = capability();
        run(
            &cap,
            json!({ "operation": "set", "key": "a", "value": "1" }),
        )
        .await;
        run(
            &cap,
            json!({ "operation": "set", "key": "b", "value": "2" }),
        )
        .await;
        let out = run(&cap, json!({ "operation": "list_keys" })).await;
        assert_eq!(out.payload["total"], json!(2));
        assert_eq!(out.payload["entries"].as_array().unwrap().len(), 2);
    }

    #[tokio::test]
    async fn set_without_value_errors() {
        let cap = capability();
        let result = cap
            .execute(CapabilityInput {
                payload: json!({ "operation": "set", "key": "k" }),
                context: json!({}),
            })
            .await;
        assert!(result.is_err());
    }

    #[tokio::test]
    async fn unknown_operation_errors() {
        let cap = capability();
        let result = cap
            .execute(CapabilityInput {
                payload: json!({ "operation": "explode" }),
                context: json!({}),
            })
            .await;
        assert!(result.is_err());
    }
}
