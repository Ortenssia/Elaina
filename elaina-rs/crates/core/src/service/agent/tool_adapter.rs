// Tool Adapter — bridges CapabilityDescriptors and LLM-facing tool schemas.
//
// This module converts from the canonical capability registry to the
// OpenAI function-calling format the LLM understands.
//
// Two dispatch paths exist:
//   dispatch_capability_via_runtime()  — canonical path through AppRuntime
//   dispatch_capability()              — compatibility shim (no audit)
//
// New code MUST use dispatch_capability_via_runtime().

use serde_json::Value;

use crate::interface::capability::CapabilityDescriptor;
use crate::interface::command::{AppCommand, CommandKind};
use crate::interface::registry::ObjectRegistry;
use crate::runtime::agent_profile::AgentProfile;
use crate::runtime::AppRuntime;
use crate::Result;

/// Context for a tool execution dispatched through the runtime.
pub struct AgentToolExecutionContext {
    /// The active agent profile that requested the tool call.
    pub profile: AgentProfile,
    /// Optional correlation ID for audit linking (e.g. dialogue turn ID).
    pub correlation_id: Option<String>,
}

/// Convert a single CapabilityDescriptor into an OpenAI function-calling tool schema.
pub fn descriptor_to_openai_tool(desc: &CapabilityDescriptor) -> Value {
    let tool_name = desc.id.strip_prefix("capability.").unwrap_or(&desc.id);

    serde_json::json!({
        "type": "function",
        "function": {
            "name": tool_name,
            "description": desc.description,
            "parameters": desc.input_schema.clone(),
        }
    })
}

/// Build the LLM-facing tool list from a profile's allowed capabilities.
pub fn build_agent_tools(
    registry: &ObjectRegistry,
    profile: &AgentProfile,
) -> Result<Vec<Value>> {
    let all_capabilities = registry.list_capabilities()?;
    let mut tools = Vec::new();

    for cap in &all_capabilities {
        if !profile.allowed_capabilities.iter().any(|id| id == &cap.id) {
            continue;
        }
        let agent_usable = cap
            .extra
            .get("agent_usable")
            .and_then(Value::as_bool)
            .unwrap_or(false);
        if !agent_usable {
            continue;
        }
        tools.push(descriptor_to_openai_tool(cap));
    }

    Ok(tools)
}

/// Dispatch a tool call through `AppRuntime::dispatch()`.
///
/// This is the canonical execution path. It applies:
/// - Profile allow-list validation (re-checks at execution time)
/// - `SecurityGuard` static ACL
/// - `SecurityGrant` persistent lookup
/// - Security audit persistence
/// - Descriptor `agent_usable` enforcement
///
/// The call returns the plain-text result string for the LLM tool-result message.
pub async fn dispatch_capability_via_runtime(
    runtime: &AppRuntime,
    registry: &ObjectRegistry,
    context: &AgentToolExecutionContext,
    tool_name: &str,
    args: Value,
) -> Result<String> {
    // Resolve short name → full capability ID
    let capability_id = if tool_name.starts_with("capability.") {
        tool_name.to_string()
    } else {
        format!("capability.{tool_name}")
    };

    // ── Execution-time validation ──────────────────────────────────

    // Reject if capability is not in profile's allow-list (defense in depth)
    if !context
        .profile
        .allowed_capabilities
        .iter()
        .any(|id| id == &capability_id)
    {
        return Err(crate::AppError::Other(format!(
            "Capability '{capability_id}' is not allowed by profile '{}'",
            context.profile.id
        )));
    }

    // Reject if capability descriptor does not exist or is not agent_usable
    if let Some(cap) = registry.get_capability(&capability_id)? {
        let agent_usable = cap
            .descriptor()
            .extra
            .get("agent_usable")
            .and_then(Value::as_bool)
            .unwrap_or(false);
        if !agent_usable {
            return Err(crate::AppError::Other(format!(
                "Capability '{capability_id}' is not agent-usable"
            )));
        }
    } else {
        return Err(crate::AppError::NotFound(format!(
            "Capability not found: {capability_id}"
        )));
    }

    // ── Build and dispatch AppCommand ─────────────────────────────

    let mut command = AppCommand::new(
        crate::interface::new_protocol_id("cmd_tool"),
        &context.profile.principal,
        &capability_id,
        CommandKind::Custom("agent_tool_call".into()),
    )
    .with_payload(args);

    if let Some(ref corr_id) = context.correlation_id {
        command = command.with_correlation(corr_id.clone());
    }

    let result = runtime.dispatch(command).await?;

    // ── Extract tool result text ──────────────────────────────────

    Ok(result
        .payload
        .get("result")
        .and_then(Value::as_str)
        .map(ToString::to_string)
        .unwrap_or_else(|| result.payload.to_string()))
}

/// [COMPATIBILITY SHIM] Dispatch a tool call directly through the ObjectRegistry.
///
/// **Deprecated.** This path bypasses AppRuntime dispatch, SecurityGuard,
/// SecurityGrant lookup, and audit persistence. It exists only for callers
/// that do not have an AppRuntime reference.
///
/// New code should use `dispatch_capability_via_runtime()`.
pub async fn dispatch_capability(
    registry: &ObjectRegistry,
    capability_id: &str,
    args: Value,
) -> Result<String> {
    let full_id = if capability_id.starts_with("capability.") {
        capability_id.to_string()
    } else {
        format!("capability.{capability_id}")
    };

    let cap = registry
        .get_capability(&full_id)?
        .ok_or_else(|| crate::AppError::NotFound(format!("Capability not found: {full_id}")))?;

    let input = crate::interface::capability::CapabilityInput {
        payload: args,
        context: serde_json::json!({
            "source": "engine.dialogue",
            "kind": "tool_call",
        }),
    };

    let output = cap.execute(input).await?;

    Ok(output
        .payload
        .get("result")
        .and_then(Value::as_str)
        .map(ToString::to_string)
        .unwrap_or_else(|| output.payload.to_string()))
}

/// Resolve a tool name to the full `capability.*` ID.
fn _resolve_tool_name(tool_name: &str) -> String {
    if tool_name.starts_with("capability.") {
        tool_name.to_string()
    } else {
        format!("capability.{tool_name}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::interface::capability::{CapabilityKind, CapabilityInput};
    use serde_json::json;

    #[test]
    fn descriptor_to_openai_tool_strips_capability_prefix() {
        let desc = CapabilityDescriptor {
            id: "capability.write_world_artifact".into(),
            kind: CapabilityKind::Custom("world_artifact".into()),
            name: "Write World Artifact".into(),
            input_schema: json!({
                "type": "object",
                "required": ["kind", "title", "content"],
                "properties": {
                    "kind": { "type": "string" }
                },
                "additionalProperties": false
            }),
            output_schema: json!({}),
            description: "Writes an artifact.".into(),
            extra: json!({}),
        };

        let tool = descriptor_to_openai_tool(&desc);

        assert_eq!(tool["type"], "function");
        assert_eq!(tool["function"]["name"], "write_world_artifact");
        assert_eq!(tool["function"]["description"], "Writes an artifact.");
        assert!(tool["function"]["parameters"]["required"].is_array());
    }

    #[test]
    fn build_agent_tools_filters_by_allowed_and_usable() {
        let registry = crate::interface::registry::ObjectRegistry::new();
        use std::sync::Arc;
        use crate::interface::{AppObject, Capability, CapabilityOutput, ObjectMetadata, ObjectType};
        use futures::future::BoxFuture;

        struct Probe {
            metadata: ObjectMetadata,
            descriptor: CapabilityDescriptor,
        }
        impl AppObject for Probe {
            fn metadata(&self) -> &ObjectMetadata { &self.metadata }
        }
        impl Capability for Probe {
            fn descriptor(&self) -> &CapabilityDescriptor { &self.descriptor }
            fn execute<'a>(&'a self, _input: CapabilityInput) -> BoxFuture<'a, Result<CapabilityOutput>> {
                Box::pin(async { Ok(CapabilityOutput { payload: json!({}), artifacts: vec![] }) })
            }
        }

        let good = Arc::new(Probe {
            metadata: ObjectMetadata::new("capability.test_good", ObjectType::Capability, "Good"),
            descriptor: CapabilityDescriptor {
                id: "capability.test_good".into(),
                kind: CapabilityKind::Custom("test".into()),
                name: "Test Good".into(),
                input_schema: json!({"type": "object"}),
                output_schema: json!({}),
                description: "A test capability.".into(),
                extra: json!({"agent_usable": true}),
            },
        });
        let bad_not_usable = Arc::new(Probe {
            metadata: ObjectMetadata::new("capability.test_bad1", ObjectType::Capability, "Bad1"),
            descriptor: CapabilityDescriptor {
                id: "capability.test_bad1".into(),
                kind: CapabilityKind::Custom("test".into()),
                name: "Test Bad 1".into(),
                input_schema: json!({"type": "object"}),
                output_schema: json!({}),
                description: "Not agent-usable.".into(),
                extra: json!({"agent_usable": false}),
            },
        });

        registry.register_capability(good).unwrap();
        registry.register_capability(bad_not_usable).unwrap();

        let profile = AgentProfile {
            id: "agent.test".into(),
            label: "Test".into(),
            principal: "agent.test".into(),
            model_route: "reason_primary".into(),
            allowed_capabilities: vec![
                "capability.test_good".into(),
                "capability.test_bad1".into(),
            ],
            default_enabled: true,
            created_at: String::new(),
            updated_at: String::new(),
        };

        let tools = build_agent_tools(&registry, &profile).unwrap();
        assert_eq!(tools.len(), 1);
        assert_eq!(tools[0]["function"]["name"], "test_good");
    }

    #[test]
    fn resolve_tool_name_preserves_capability_prefix() {
        assert_eq!(
            _resolve_tool_name("write_world_artifact"),
            "capability.write_world_artifact"
        );
        assert_eq!(
            _resolve_tool_name("capability.web_search"),
            "capability.web_search"
        );
    }
}
