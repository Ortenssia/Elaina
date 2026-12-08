// Tool Adapter — bridges CapabilityDescriptors and LLM-facing tool schemas.
//
// Tool execution has one production path:
//   dispatch_capability() — runtime-port admission, grants, and audit.

use serde_json::Value;

use crate::interface::capability::CapabilityDescriptor;
use crate::interface::command::{AppCommand, CommandKind, CommandResult};
use crate::interface::registry::ObjectRegistry;
use crate::interface::AgentRuntimePort;
use crate::Result;

pub const DEFAULT_COMPANION_PRINCIPAL: &str = "agent.elaina.default";

/// Default companion capabilities exposed to Elaina's dialogue turns.
pub const COMPANION_ALLOWED_CAPABILITIES: &[&str] = &[
    "capability.world_book_search",
    "capability.write_world_artifact",
    "capability.list_world_artifacts",
    "capability.read_world_artifact",
    "capability.search_world_artifacts",
    "capability.generate_image",
    "capability.web_search",
    "capability.read_web_page",
    "capability.extract_web_links",
    "capability.clip_web_page_to_world",
    "capability.open_elaina_browser",
    "capability.close_elaina_browser",
    "capability.clear_browser_page_cache",
    "capability.set_system_volume",
    "capability.change_avatar_skin",
    "capability.read_system_time",
    "capability.speech_synthesis",
];

/// Context for a tool execution dispatched through the runtime.
#[derive(Debug, Clone)]
pub struct AgentToolExecutionContext {
    pub allowed_capabilities: Vec<String>,
    pub correlation_id: Option<String>,
}

impl AgentToolExecutionContext {
    pub fn companion_default(correlation_id: Option<String>) -> Self {
        Self {
            allowed_capabilities: COMPANION_ALLOWED_CAPABILITIES
                .iter()
                .map(|id| (*id).to_string())
                .collect(),
            correlation_id,
        }
    }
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

/// Build the LLM-facing tool list from allowed companion capabilities.
pub fn build_agent_tools(registry: &ObjectRegistry, allowed: &[String]) -> Result<Vec<Value>> {
    let all_capabilities = registry.list_capabilities()?;
    let mut tools = Vec::new();

    for cap in &all_capabilities {
        if !allowed.iter().any(|id| id == &cap.id) {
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

/// Dispatch a tool call through the audited runtime port.
pub async fn dispatch_capability(
    runtime: &dyn AgentRuntimePort,
    registry: &ObjectRegistry,
    context: &AgentToolExecutionContext,
    tool_name: &str,
    args: Value,
) -> Result<String> {
    let capability_id = if tool_name.starts_with("capability.") {
        tool_name.to_string()
    } else {
        format!("capability.{tool_name}")
    };

    if !context
        .allowed_capabilities
        .iter()
        .any(|id| id == &capability_id)
    {
        return Err(crate::AppError::PermissionDenied(format!(
            "Capability '{capability_id}' is not allowed for companion tool dispatch"
        )));
    }

    if let Some(cap) = registry.get_capability(&capability_id)? {
        let agent_usable = cap
            .descriptor()
            .extra
            .get("agent_usable")
            .and_then(Value::as_bool)
            .unwrap_or(false);
        if !agent_usable {
            return Err(crate::AppError::PermissionDenied(format!(
                "Capability '{capability_id}' is not agent-usable"
            )));
        }
        super::tool_schema::validate_arguments(&cap.descriptor().input_schema, &args)?;
    } else {
        return Err(crate::AppError::NotFound(format!(
            "Capability not found: {capability_id}"
        )));
    }

    let mut command = AppCommand::new(
        crate::interface::new_protocol_id("cmd_tool"),
        DEFAULT_COMPANION_PRINCIPAL,
        &capability_id,
        CommandKind::Custom("agent_tool_call".into()),
    )
    .with_payload(args);

    if let Some(ref corr_id) = context.correlation_id {
        command = command.with_correlation(corr_id.clone());
    }

    let result = runtime.dispatch_command(command).await?;
    command_result_to_tool_text(&capability_id, result)
}

fn command_result_to_tool_text(capability_id: &str, result: CommandResult) -> Result<String> {
    if !result.ok {
        let detail = result
            .error
            .as_ref()
            .map(|error| error.message.as_str())
            .unwrap_or("runtime dispatch returned an unsuccessful command result");
        let message = format!("Capability '{capability_id}' failed: {detail}");
        use crate::interface::ProtocolErrorKind;
        return Err(match result.error.as_ref().map(|error| &error.kind) {
            Some(ProtocolErrorKind::BadRequest) => crate::AppError::Parse(message),
            Some(ProtocolErrorKind::Unauthorized | ProtocolErrorKind::PermissionDenied) => {
                crate::AppError::PermissionDenied(message)
            }
            Some(ProtocolErrorKind::NotFound) => crate::AppError::NotFound(message),
            Some(ProtocolErrorKind::Unsupported) => crate::AppError::Unsupported(message),
            _ => crate::AppError::Other(message),
        });
    }

    if result.payload.get("status").is_some()
        || result.payload.get("ok").is_some()
        || result.payload.get("success").is_some()
    {
        return Ok(result.payload.to_string());
    }
    if result.status != crate::interface::OperationStatus::Finished {
        return Ok(serde_json::json!({"status":"unknown_outcome", "content":result.payload}).to_string());
    }
    Ok(result
        .payload
        .get("result")
        .and_then(Value::as_str)
        .map(ToString::to_string)
        .unwrap_or_else(|| result.payload.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::interface::capability::{CapabilityInput, CapabilityKind};
    use crate::interface::{AppObject, Capability, CapabilityOutput, ObjectMetadata, ObjectType};
    use futures::future::BoxFuture;
    use serde_json::json;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::Arc;

    struct RecordingRuntime(AtomicUsize);
    impl AgentRuntimePort for RecordingRuntime {
        fn dispatch_command<'a>(&'a self, command: AppCommand) -> BoxFuture<'a, Result<CommandResult>> {
            self.0.fetch_add(1, Ordering::SeqCst);
            Box::pin(async move { Ok(CommandResult::finished(&command, json!({"ok": true}))) })
        }

        fn active_character_id(&self) -> String {
            String::new()
        }

        fn effective_skin(&self) -> String {
            String::new()
        }

        fn previous_committed_skin(&self) -> Option<String> {
            None
        }

        fn commit_skin<'a>(&'a self, _skin_path: &'a str) -> BoxFuture<'a, Result<Value>> {
            Box::pin(async { Ok(json!({})) })
        }
    }

    #[test]
    fn build_agent_tools_filters_by_allowed_and_usable() {
        let registry = ObjectRegistry::new();

        struct Probe {
            metadata: ObjectMetadata,
            descriptor: CapabilityDescriptor,
        }
        impl AppObject for Probe {
            fn metadata(&self) -> &ObjectMetadata {
                &self.metadata
            }
        }
        impl Capability for Probe {
            fn descriptor(&self) -> &CapabilityDescriptor {
                &self.descriptor
            }
            fn execute<'a>(&'a self, _input: CapabilityInput) -> BoxFuture<'a, Result<CapabilityOutput>> {
                Box::pin(async {
                    Ok(CapabilityOutput {
                        payload: json!({}),
                        artifacts: vec![],
                    })
                })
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

        let allowed = vec![
            "capability.test_good".into(),
            "capability.test_bad1".into(),
        ];
        let tools = build_agent_tools(&registry, &allowed).unwrap();
        assert_eq!(tools.len(), 1);
        assert_eq!(tools[0]["function"]["name"], "test_good");
    }

    #[tokio::test]
    async fn invalid_arguments_fail_before_runtime_dispatch() {
        let registry = ObjectRegistry::new();
        registry
            .register_capability(Arc::new(
                crate::service::agent::capabilities::SystemVolumeCapability::new(),
            ))
            .unwrap();
        let runtime = RecordingRuntime(AtomicUsize::new(0));
        let context = AgentToolExecutionContext {
            allowed_capabilities: vec!["capability.set_system_volume".into()],
            correlation_id: Some("test-turn".into()),
        };
        for args in [
            json!({}),
            json!({"volume_percent": 101}),
            json!({"volume_percent": "30"}),
            json!({"volume_percent": 30, "unexpected": true}),
        ] {
            assert!(
                dispatch_capability(&runtime, &registry, &context, "set_system_volume", args)
                    .await
                    .is_err()
            );
        }
        assert_eq!(runtime.0.load(Ordering::SeqCst), 0);
    }
}
