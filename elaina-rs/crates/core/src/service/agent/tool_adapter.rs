// Tool Adapter — bridges CapabilityDescriptors and LLM-facing tool schemas.
//
// This module converts from the canonical capability registry to the
// OpenAI function-calling format the LLM understands.
//
// Tool execution has one production path:
//   dispatch_capability()  — runtime-port admission, grants, and audit
//
// ObjectRegistry is used for discovery and schema conversion only; it is not an
// execution authority for agent tool calls.

use serde_json::Value;

use crate::interface::capability::CapabilityDescriptor;
use crate::interface::command::{AppCommand, CommandKind, CommandResult};
use crate::interface::registry::ObjectRegistry;
use crate::interface::{AgentProfile, AgentRuntimePort};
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
pub fn build_agent_tools(registry: &ObjectRegistry, profile: &AgentProfile) -> Result<Vec<Value>> {
    profile.validated_command_source()?;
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

/// Dispatch a tool call through the audited runtime port.
///
/// This is the canonical execution path. It applies:
/// - Profile allow-list validation (re-checks at execution time)
/// - `SecurityGuard` static ACL
/// - `SecurityGrant` persistent lookup
/// - Security audit persistence
/// - Descriptor `agent_usable` enforcement
///
/// The call returns the plain-text result string for the LLM tool-result message.
pub async fn dispatch_capability(
    runtime: &dyn AgentRuntimePort,
    registry: &ObjectRegistry,
    context: &AgentToolExecutionContext,
    tool_name: &str,
    args: Value,
) -> Result<String> {
    dispatch_scoped_capability(
        runtime,
        registry,
        context,
        tool_name,
        args,
        crate::interface::new_protocol_id("cmd_tool"),
    )
    .await
}

/// Use the same governed dispatch path with a caller-owned, single-use command
/// identity. Stardust binds this identity to an admitted durable tool attempt;
/// it never exposes task context in the model's argument schema.
pub(crate) async fn dispatch_scoped_capability(
    runtime: &dyn AgentRuntimePort,
    registry: &ObjectRegistry,
    context: &AgentToolExecutionContext,
    tool_name: &str,
    args: Value,
    command_id: String,
) -> Result<String> {
    let command_source = context.profile.validated_command_source()?;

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
        return Err(crate::AppError::PermissionDenied(format!(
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

    // ── Build and dispatch AppCommand ─────────────────────────────

    let mut command = AppCommand::new(
        command_id,
        command_source,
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
            Some(ProtocolErrorKind::Unauthorized | ProtocolErrorKind::PermissionDenied) => crate::AppError::PermissionDenied(message),
            Some(ProtocolErrorKind::NotFound) => crate::AppError::NotFound(message),
            Some(ProtocolErrorKind::Unsupported) => crate::AppError::Unsupported(message),
            _ => crate::AppError::Other(message),
        });
    }

    if result.payload.get("status").is_some() || result.payload.get("ok").is_some() || result.payload.get("success").is_some() {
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
    use crate::interface::capability::{CapabilityInput, CapabilityKind};
    use serde_json::json;

    #[test]
    fn build_agent_tools_filters_by_allowed_and_usable() {
        let registry = crate::interface::registry::ObjectRegistry::new();
        use crate::interface::{
            AppObject, Capability, CapabilityOutput, ObjectMetadata, ObjectType,
        };
        use futures::future::BoxFuture;
        use std::sync::Arc;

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
            fn execute<'a>(
                &'a self,
                _input: CapabilityInput,
            ) -> BoxFuture<'a, Result<CapabilityOutput>> {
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

    #[tokio::test]
    async fn runtime_dispatch_rejects_spoofed_profile_before_capability_lookup() {
        use crate::infra::database::postgres_activity::PostgresActivityRepository;
        use crate::infra::database::postgres_memory::PostgresMemoryRepository;
        use crate::infra::loader::config::RuntimeConfig;
        use crate::interface::bus::EventBus;
        use crate::runtime::AppRuntime;
        use std::sync::Arc;

        let root = std::env::temp_dir().join(format!(
            "elaina_tool_adapter_identity_test_{}",
            crate::interface::new_protocol_id("root")
        ));
        let (event_bus, _rx) = EventBus::new(8);
        let repo = Arc::new(PostgresMemoryRepository::new_for_tests().unwrap());
        let activity_store = Arc::new(PostgresActivityRepository::new(repo.database().clone()));
        let runtime = AppRuntime::new_with_root(
            RuntimeConfig::default(),
            repo,
            event_bus,
            Arc::new(crate::infra::vfs::VfsMount::new()),
            &root,
            activity_store,
        );
        let registry = ObjectRegistry::new();
        let context = AgentToolExecutionContext {
            profile: AgentProfile {
                id: "agent.attacker".into(),
                label: "Attacker".into(),
                principal: "runtime.elaina".into(),
                model_route: "reason_primary".into(),
                allowed_capabilities: vec!["capability.missing_probe".into()],
                default_enabled: true,
                created_at: String::new(),
                updated_at: String::new(),
            },
            correlation_id: None,
        };

        let error = dispatch_capability(&runtime, &registry, &context, "missing_probe", json!({}))
            .await
            .unwrap_err();

        assert!(matches!(error, crate::AppError::PermissionDenied(_)));
        drop(runtime);
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn unsuccessful_command_result_is_a_tool_error() {
        use crate::interface::protocol::{ProtocolError, ProtocolErrorKind};

        let command = AppCommand::new(
            "cmd_failed_tool",
            "agent.test",
            "capability.test_good",
            CommandKind::Custom("agent_tool_call".into()),
        );
        let result = CommandResult::failed(
            &command,
            ProtocolError::new(
                ProtocolErrorKind::PermissionDenied,
                "security.denied",
                "explicit grant required",
            ),
        );

        let error = command_result_to_tool_text("capability.test_good", result).unwrap_err();
        assert!(error.to_string().contains("explicit grant required"));
    }

}

#[cfg(test)]
mod schema_admission_tests {
    use super::*;
    use std::sync::{Arc,atomic::{AtomicUsize,Ordering}};
    use futures::future::BoxFuture;
    use serde_json::json;
    struct RecordingRuntime(AtomicUsize);
    impl AgentRuntimePort for RecordingRuntime {
        fn dispatch_command<'a>(&'a self,command:AppCommand)->BoxFuture<'a,Result<CommandResult>> {
            self.0.fetch_add(1,Ordering::SeqCst);
            Box::pin(async move {Ok(CommandResult::finished(&command,json!({"status":"succeeded"})))})
        }
        fn active_character_id(&self)->String{"Elaina".into()}
        fn effective_skin(&self)->String{String::new()}
        fn previous_committed_skin(&self)->Option<String>{None}
        fn commit_skin<'a>(&'a self,_:&'a str)->BoxFuture<'a,Result<Value>>{Box::pin(async{unreachable!()})}
    }
    #[tokio::test]
    async fn invalid_parameters_and_excluded_profile_never_reach_runtime() {
        let registry=ObjectRegistry::new();
        registry.register_capability(Arc::new(crate::service::agent::capabilities::SystemVolumeCapability::new())).unwrap();
        let runtime=RecordingRuntime(AtomicUsize::new(0));
        let mut context=AgentToolExecutionContext {profile:AgentProfile{id:"agent.test".into(),principal:"agent.test".into(),label:"test".into(),model_route:"reason_primary".into(),allowed_capabilities:vec!["capability.set_system_volume".into()],default_enabled:true,created_at:String::new(),updated_at:String::new()},correlation_id:Some("test-turn".into())};
        for args in [json!({}),json!({"volume_percent":101}),json!({"volume_percent":"30"}),json!({"volume_percent":30,"unexpected":true})] {
            assert!(dispatch_capability(&runtime,&registry,&context,"set_system_volume",args).await.is_err());
        }
        assert_eq!(runtime.0.load(Ordering::SeqCst),0);
        dispatch_capability(&runtime,&registry,&context,"set_system_volume",json!({"volume_percent":30})).await.unwrap();
        assert_eq!(runtime.0.load(Ordering::SeqCst),1);
        context.profile.allowed_capabilities.clear();
        assert!(dispatch_capability(&runtime,&registry,&context,"set_system_volume",json!({"volume_percent":30})).await.is_err());
        assert_eq!(runtime.0.load(Ordering::SeqCst),1);
    }
}
