// Tool Adapter — bridges CapabilityDescriptors and LLM-facing tool schemas.
//
// This module converts from the canonical capability registry to the
// OpenAI function-calling format the LLM understands. Tool-call dispatch
// goes back through the registry so every execution carries audit metadata.

use serde_json::Value;

use crate::interface::capability::CapabilityDescriptor;
use crate::interface::registry::ObjectRegistry;
use crate::runtime::agent_profile::AgentProfile;
use crate::Result;

/// Convert a single CapabilityDescriptor into an OpenAI function-calling tool schema.
pub fn descriptor_to_openai_tool(desc: &CapabilityDescriptor) -> Value {
    // Derive a short, stable tool name by stripping the "capability." prefix.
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
///
/// Returns the list of OpenAI tool schema objects. Only capabilities that
/// satisfy ALL of the following are included:
/// 1. Listed in `profile.allowed_capabilities`
/// 2. Registered in the ObjectRegistry
/// 3. Marked `agent_usable: true` in their descriptor extra metadata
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

/// Dispatch a tool call through the ObjectRegistry and return the result as
/// a plain-text string suitable for the LLM tool-result message.
pub async fn dispatch_capability(
    registry: &ObjectRegistry,
    capability_id: &str,
    args: Value,
) -> Result<String> {
    // The LLM sends the short name (no "capability." prefix).
    // Reconstruct the full capability ID if needed.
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

    // Extract the "result" field from the payload, or fall back to
    // serializing the entire payload as a string.
    Ok(output
        .payload
        .get("result")
        .and_then(Value::as_str)
        .map(ToString::to_string)
        .unwrap_or_else(|| output.payload.to_string()))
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
        // Register a test capability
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
}
