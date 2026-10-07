//! The tool host of chat answers. The six built-in Stardust tools and the
//! Coding Hub's tools need a one-shot trusted binding before canonical
//! runtime authorization, so manually dispatched ones have no execution
//! context; installed plugins' and MCP servers' capabilities run directly.
//! A call the user allowed once passes admission through a single-use
//! approval.
use super::AppRuntime;
use crate::domain::stardust::workspaces::AssistantPreset;
use crate::infra::{loader::config::RuntimeConfig, providers::deepseek_search, public_page::read_public_page};
use crate::interface::{
    capability::{
        Capability, CapabilityDescriptor, CapabilityInput, CapabilityKind, CapabilityOutput,
    },
    command::{AppCommand, CommandKind},
    new_protocol_id,
    object::{AppObject, ObjectMetadata, ObjectType},
    stardust_tools::{BUILT_IN_TOOL_IDS, MAX_TOOL_RESULT},
    AgentProfile,
};
use crate::service::{
    agent::tool_adapter::{dispatch_scoped_capability, AgentToolExecutionContext},
    stardust::{
        hub::tools::{self as hub_tools, HUB_TOOLS},
        resources::StardustResourcesService,
        tools::{self, ChatToolHost, ChatToolInfo, ChatToolInvocation, ChatToolSpec},
        workbench::WorkbenchChatService,
    },
};
use crate::{AppError, Result};
use futures::future::BoxFuture;
use serde::Deserialize;
use serde_json::{json, Value};
use std::{
    collections::HashMap,
    sync::{Arc, Mutex, Weak},
};

/// Single-use bindings of built-in tool calls, by command id.
type Bindings = Arc<Mutex<HashMap<String, ChatToolInvocation>>>;
struct ScopeGuard {
    bindings: Bindings,
    command_id: String,
}
impl Drop for ScopeGuard {
    fn drop(&mut self) {
        if let Ok(mut bindings) = self.bindings.lock() {
            bindings.remove(&self.command_id);
        }
    }
}
/// A built-in or hub tool, executed for chat answers.
struct OwnedTool {
    metadata: ObjectMetadata,
    descriptor: CapabilityDescriptor,
    bindings: Bindings,
    chat: Weak<WorkbenchChatService>,
    runtime: Weak<AppRuntime>,
}
impl AppObject for OwnedTool {
    fn metadata(&self) -> &ObjectMetadata {
        &self.metadata
    }
}
impl Capability for OwnedTool {
    fn descriptor(&self) -> &CapabilityDescriptor {
        &self.descriptor
    }
    fn execute<'a>(&'a self, input: CapabilityInput) -> BoxFuture<'a, Result<CapabilityOutput>> {
        Box::pin(async move {
            let invocation = take_binding(&self.bindings, &self.descriptor.id, &input)?;
            // Re-check the binding against its answer at the effect boundary.
            let scope = self
                .chat
                .upgrade()
                .ok_or_else(|| denied("Stardust chat service is unavailable"))?
                .validate_tool_execution(&invocation)?;
            let resources = || -> Result<Arc<StardustResourcesService>> {
                self.runtime
                    .upgrade()
                    .ok_or_else(|| denied("Runtime is unavailable"))?
                    .stardust
                    .resources()
            };
            let result = match self.descriptor.id.as_str() {
                "capability.stardust_time" => {
                    let _: Empty = parse(&input.payload)?;
                    let utc = chrono::Utc::now();
                    let local = chrono::Local::now();
                    json!({"utc":utc.to_rfc3339(),"local":local.to_rfc3339(),"unixSeconds":utc.timestamp(),"text":local.format("%Y-%m-%d %H:%M:%S %:z").to_string()})
                }
                "capability.stardust_list_sources" => {
                    let args: ListSources = parse(&input.payload)?;
                    list_sources(resources()?.as_ref(), args)?
                }
                "capability.stardust_read_source" => {
                    let args: ReadSource = parse(&input.payload)?;
                    read_source(resources()?.as_ref(), args)?
                }
                "capability.stardust_search_knowledge" => {
                    let args: SearchKnowledge = parse(&input.payload)?;
                    search_knowledge(resources()?.as_ref(), args).await?
                }
                "capability.stardust_read_webpage" => {
                    let args: ReadWebpage = parse(&input.payload)?;
                    serde_json::to_value(read_public_page(&args.url).await?)?
                }
                "capability.stardust_web_search" => {
                    let args: SearchQuery = parse(&input.payload)?;
                    check_query(&args.query)?;
                    let route = scope
                        .search_route
                        .ok_or_else(|| denied("The answer has no search route"))?;
                    let config: Arc<RuntimeConfig> = scope.config;
                    deepseek_search::search_for_route(&config, &route, &args.query).await?
                }
                id if hub_tools::is_hub_tool(id) => {
                    self.runtime
                        .upgrade()
                        .ok_or_else(|| denied("Runtime is unavailable"))?
                        .stardust
                        .hub()?
                        .call_tool(id, &input.payload)
                        .await?
                }
                _ => return Err(denied("Unknown Stardust tool")),
            };
            let payload = json!({"status":"succeeded","result":result});
            if serde_json::to_vec(&payload)?.len() > MAX_TOOL_RESULT {
                return Err(AppError::Config("Stardust tool result exceeds 64 KiB".into()));
            }
            Ok(CapabilityOutput {
                payload,
                artifacts: vec![],
            })
        })
    }
}
impl AppRuntime {
    /// Registers the built-in tools, and the hub's tools when the hub is
    /// available, and gives the chat service its tool host.
    pub fn attach_stardust_tool_host(self: &Arc<Self>) -> Result<()> {
        let chat = self.stardust.workbench_chat()?;
        let bindings: Bindings = Arc::new(Mutex::new(HashMap::new()));
        let owned = |id: &str, name: &str, description: &str, kind: &str, schema: Value, extra: Value| {
            let mut metadata = ObjectMetadata::new(id, ObjectType::Capability, name);
            metadata.description = description.into();
            metadata.tags = vec!["stardust".into(), kind.into()];
            Arc::new(OwnedTool {
                metadata,
                descriptor: CapabilityDescriptor {
                    id: id.into(),
                    kind: CapabilityKind::Custom(kind.into()),
                    name: name.into(),
                    description: description.into(),
                    input_schema: schema,
                    output_schema: json!({"type":"object"}),
                    extra,
                },
                bindings: bindings.clone(),
                chat: Arc::downgrade(&chat),
                runtime: Arc::downgrade(self),
            }) as Arc<dyn Capability>
        };
        let schemas = tools::schemas(&BUILT_IN_TOOL_IDS.map(String::from));
        let mut capabilities: Vec<Arc<dyn Capability>> = tools::catalog()
            .iter()
            .zip(&schemas)
            .map(|(tool, schema)| {
                owned(
                    tool.id,
                    tool.name,
                    tool.description,
                    "stardust_read_only",
                    schema["function"]["parameters"].clone(),
                    json!({"agent_usable":true,"stardust_owned":true,"read_only":true}),
                )
            })
            .collect();
        match self.stardust.hub() {
            // Effects need a grant or the user's approval; reads run freely.
            Ok(_) => capabilities.extend(HUB_TOOLS.iter().map(|tool| {
                owned(
                    tool.id,
                    tool.name,
                    tool.description,
                    if tool.effect { "hub_effect" } else { "hub_read" },
                    hub_tools::parameters(tool.id),
                    if tool.effect {
                        json!({"agent_usable":true,"stardust_owned":true,"hub":true,
                            "requires_grant":true,"sensitivity":"dangerous"})
                    } else {
                        json!({"agent_usable":true,"stardust_owned":true,"hub":true,"read_only":true})
                    },
                )
            })),
            Err(error) => tracing::warn!("Coding Hub tools are unavailable: {error}"),
        }
        self.registry.register_batch(vec![], capabilities, vec![])?;
        chat.attach_tool_host(Arc::new(WorkbenchToolHost {
            runtime: Arc::downgrade(self),
            chat: Arc::downgrade(&chat),
            bindings,
        }))
    }
    /// The tools chat answers may call: the built-in Stardust tools, the
    /// hub's tools, then the agent-usable capabilities of installed plugins
    /// and connected MCP servers.
    pub(crate) fn stardust_chat_tool_catalog(&self) -> Result<Vec<ChatToolInfo>> {
        let mut catalog: Vec<ChatToolInfo> = self
            .registry
            .list_capabilities()?
            .into_iter()
            .filter_map(|descriptor| {
                let source = chat_tool_source(&descriptor)?;
                Some(ChatToolInfo {
                    server_name: descriptor.extra["mcp"]["serverName"]
                        .as_str()
                        .map(str::to_string),
                    requires_approval: descriptor.extra.get("requires_grant")
                        == Some(&Value::Bool(true))
                        || descriptor.extra.get("sensitivity") == Some(&json!("dangerous")),
                    id: descriptor.id,
                    name: descriptor.name,
                    description: descriptor.description,
                    source,
                })
            })
            .collect();
        let order: Vec<&str> = BUILT_IN_TOOL_IDS
            .into_iter()
            .chain(HUB_TOOLS.iter().map(|tool| tool.id))
            .collect();
        catalog.sort_by_key(|tool| {
            (
                order
                    .iter()
                    .position(|id| *id == tool.id)
                    .unwrap_or(order.len()),
                tool.id.clone(),
            )
        });
        Ok(catalog)
    }
    /// Presets the assistant settings offer whose tools are all available.
    pub(crate) fn stardust_assistant_presets(&self) -> Result<Vec<AssistantPreset>> {
        let available: std::collections::HashSet<String> = self
            .stardust_chat_tool_catalog()?
            .into_iter()
            .map(|tool| tool.id)
            .collect();
        Ok([hub_tools::conductor_preset()]
            .into_iter()
            .filter(|preset| preset.tools.iter().all(|tool| available.contains(tool)))
            .collect())
    }
    /// The tools an assistant's answers may always call, granted from chat.
    pub(crate) fn stardust_assistant_tool_grants(&self, assistant_id: &str) -> Result<Vec<Value>> {
        crate::domain::stardust::workspaces::validate_catalog_id(assistant_id)?;
        let principal = workbench_principal(assistant_id);
        Ok(self
            .repo
            .get_security_grants()?
            .into_iter()
            .filter(|grant| grant.source == principal && grant.allowed)
            .map(|grant| json!({"tool":grant.target,"grantedAt":grant.updated_at}))
            .collect())
    }
    /// Withdraws an assistant's grant of a tool; its next call asks again.
    pub(crate) fn revoke_stardust_assistant_tool(&self, assistant_id: &str, tool: &str) -> Result<()> {
        crate::domain::stardust::workspaces::validate_catalog_id(assistant_id)?;
        self.repo.revoke_security_grant(
            &workbench_principal(assistant_id),
            tool,
            Some(&agent_tool_kind()),
        )
    }
}
fn workbench_principal(assistant_id: &str) -> String {
    format!("agent.workbench.{assistant_id}")
}
fn agent_tool_kind() -> CommandKind {
    CommandKind::Custom("agent_tool_call".into())
}
/// Where a capability comes from, when chat answers may call it.
fn chat_tool_source(descriptor: &CapabilityDescriptor) -> Option<&'static str> {
    if descriptor.extra.get("agent_usable") != Some(&Value::Bool(true)) {
        return None;
    }
    if descriptor.extra.get("hub") == Some(&Value::Bool(true)) {
        Some("hub")
    } else if descriptor.extra.get("stardust_owned") == Some(&Value::Bool(true)) {
        Some("builtin")
    } else if descriptor.extra.get("plugin").is_some_and(|plugin| !plugin.is_null()) {
        Some("plugin")
    } else if descriptor.extra.get("mcp").is_some_and(Value::is_object) {
        Some("mcp")
    } else {
        None
    }
}
/// The command a chat call dispatches as, so admission checks and approvals
/// see exactly what the call will send.
fn chat_command(command_id: &str, invocation: &ChatToolInvocation) -> AppCommand {
    AppCommand::new(
        command_id,
        workbench_principal(&invocation.assistant_id),
        &invocation.tool,
        agent_tool_kind(),
    )
    .with_payload(invocation.arguments.clone())
}
/// Executes chat answers' calls: built-in tools through their bindings,
/// plugin capabilities directly, all through governed admission.
struct WorkbenchToolHost {
    runtime: Weak<AppRuntime>,
    chat: Weak<WorkbenchChatService>,
    bindings: Bindings,
}
impl WorkbenchToolHost {
    fn runtime(&self) -> Result<Arc<AppRuntime>> {
        self.runtime
            .upgrade()
            .ok_or_else(|| denied("Runtime is unavailable"))
    }
}
impl ChatToolHost for WorkbenchToolHost {
    fn describe(&self, ids: &[String]) -> Result<Vec<ChatToolSpec>> {
        let runtime = self.runtime()?;
        ids.iter()
            .zip(tools::function_names(ids))
            .map(|(id, function)| {
                let descriptor = runtime
                    .registry
                    .get_capability(id)?
                    .map(|capability| capability.descriptor().clone())
                    .filter(|descriptor| chat_tool_source(descriptor).is_some())
                    .ok_or_else(|| {
                        AppError::NotFound(format!(
                            "Tool '{id}' is not available: its plugin is not installed or its MCP server is not connected"
                        ))
                    })?;
                Ok(ChatToolSpec {
                    id: id.clone(),
                    schema: json!({"type":"function","function":{"name":function,
                        "description":descriptor.description,"parameters":descriptor.input_schema}}),
                    function,
                    read_only: descriptor.extra.get("read_only") == Some(&Value::Bool(true)),
                })
            })
            .collect()
    }
    fn needs_approval(&self, invocation: &ChatToolInvocation) -> Result<bool> {
        Ok(self
            .runtime()?
            .approval_required(&chat_command("stardust-tool-check", invocation)))
    }
    fn grant(&self, invocation: &ChatToolInvocation) -> Result<()> {
        self.runtime()?.repo.upsert_security_grant(
            &workbench_principal(&invocation.assistant_id),
            &invocation.tool,
            Some(&agent_tool_kind()),
            "Always allowed from a Workbench chat answer",
            &json!({}),
            None,
            "ui.frontend",
        )?;
        Ok(())
    }
    fn execute(
        &self,
        invocation: ChatToolInvocation,
        approved_once: bool,
    ) -> BoxFuture<'static, Result<String>> {
        let (runtime, chat, bindings) =
            (self.runtime.clone(), self.chat.clone(), self.bindings.clone());
        Box::pin(async move {
            chat.upgrade()
                .ok_or_else(|| denied("Chat service is unavailable"))?
                .validate_tool_execution(&invocation)?;
            let owned = runtime
                .upgrade()
                .ok_or_else(|| denied("Runtime is unavailable"))?
                .registry
                .get_capability(&invocation.tool)?
                .is_some_and(|capability| {
                    capability.descriptor().extra.get("stardust_owned") == Some(&Value::Bool(true))
                });
            let principal = workbench_principal(&invocation.assistant_id);
            // A transient profile for this call; it is never stored.
            let profile = AgentProfile {
                id: principal.clone(),
                principal,
                label: invocation.assistant_name.clone(),
                model_route: invocation.model.clone(),
                allowed_capabilities: invocation.admitted_tools.clone(),
                default_enabled: false,
                created_at: String::new(),
                updated_at: String::new(),
            };
            let call = Call {
                tool: invocation.tool.clone(),
                arguments: invocation.arguments.clone(),
                correlation: invocation.response_id.clone(),
                binding: owned.then_some(invocation),
            };
            dispatch_call(&runtime, &bindings, profile, call, approved_once).await
        })
    }
}
/// One call to dispatch: built-in tools carry the binding they consume.
struct Call {
    tool: String,
    arguments: Value,
    /// The answer the call belongs to.
    correlation: String,
    binding: Option<ChatToolInvocation>,
}
/// Withdraws an approval its command did not use.
struct ApprovalGuard<'a> {
    runtime: &'a AppRuntime,
    command_id: &'a str,
}
impl Drop for ApprovalGuard<'_> {
    fn drop(&mut self) {
        self.runtime.withdraw_approval(self.command_id);
    }
}
/// Dispatches one admitted call through the governed capability path.
/// `approved_once` lets exactly this command through admission once.
async fn dispatch_call(
    runtime: &Weak<AppRuntime>,
    bindings: &Bindings,
    profile: AgentProfile,
    call: Call,
    approved_once: bool,
) -> Result<String> {
    let runtime = runtime
        .upgrade()
        .ok_or_else(|| denied("Runtime is unavailable"))?;
    let command_id = new_protocol_id("stardust-tool");
    let _binding = match call.binding {
        Some(binding) => {
            let mut map = bindings.lock().map_err(lock_error)?;
            if map.len() >= 16 {
                return Err(denied("Too many live Stardust tool bindings"));
            }
            map.insert(command_id.clone(), binding);
            Some(ScopeGuard {
                bindings: bindings.clone(),
                command_id: command_id.clone(),
            })
        }
        None => None,
    };
    let _approval = if approved_once {
        runtime.approve_once(
            &AppCommand::new(&command_id, &profile.id, &call.tool, agent_tool_kind())
                .with_payload(call.arguments.clone()),
        )?;
        Some(ApprovalGuard {
            runtime: &runtime,
            command_id: &command_id,
        })
    } else {
        None
    };
    let context = AgentToolExecutionContext {
        profile,
        correlation_id: Some(call.correlation),
    };
    dispatch_scoped_capability(
        runtime.as_ref(),
        &runtime.registry,
        &context,
        &call.tool,
        call.arguments,
        command_id.clone(),
    )
    .await
}
fn take_binding(
    bindings: &Bindings,
    tool: &str,
    input: &CapabilityInput,
) -> Result<ChatToolInvocation> {
    let id = input.context["command_id"]
        .as_str()
        .ok_or_else(|| denied("Stardust tool has no trusted command scope"))?;
    let mut map = bindings.lock().map_err(lock_error)?;
    let binding = map
        .get(id)
        .ok_or_else(|| denied("Stardust tool requires a single-use admitted scope"))?;
    if binding.tool != tool
        || input.context["target"] != tool
        || input.context["source"] != workbench_principal(&binding.assistant_id)
        || input.context["correlation_id"] != binding.response_id.as_str()
        || input.context["kind"] != "agent_tool_call"
        || input.payload != binding.arguments
    {
        return Err(denied("Stardust tool command scope mismatch"));
    }
    Ok(map.remove(id).expect("checked binding"))
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Empty {}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ListSources {
    #[serde(default)]
    offset: usize,
    #[serde(default = "default_list_limit")]
    limit: usize,
}
fn default_list_limit() -> usize {
    32
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct ReadSource {
    resource_id: String,
    #[serde(default)]
    revision: Option<u64>,
    #[serde(default = "default_start")]
    start_line: usize,
    #[serde(default = "default_lines")]
    max_lines: usize,
}
fn default_start() -> usize {
    1
}
fn default_lines() -> usize {
    80
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct SearchKnowledge {
    collection_id: String,
    #[serde(default)]
    expected_revision: Option<u64>,
    query: String,
    #[serde(default = "default_search_limit")]
    limit: usize,
}
fn default_search_limit() -> usize {
    6
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ReadWebpage {
    url: String,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SearchQuery {
    query: String,
}
fn parse<T: serde::de::DeserializeOwned>(value: &Value) -> Result<T> {
    serde_json::from_value(value.clone())
        .map_err(|_| AppError::Parse("Invalid Stardust tool arguments".into()))
}
fn check_query(query: &str) -> Result<()> {
    if query.trim().is_empty() || query.chars().count() > 512 || query.contains('\0') {
        return Err(AppError::Parse(
            "Search query must contain1–512characters".into(),
        ));
    }
    Ok(())
}
fn list_sources(resources: &StardustResourcesService, args: ListSources) -> Result<Value> {
    if !(1..=64).contains(&args.limit) {
        return Err(AppError::Parse("Source list limit must be1–64".into()));
    }
    let sources = resources.list_resources()?;
    let collections = resources.list_knowledge()?;
    let total = sources.len() + collections.len();
    if args.offset > total {
        return Err(AppError::Parse(
            "Source list offset exceeds current catalog".into(),
        ));
    }
    let rows:Vec<Value>=sources.iter().map(|s|json!({"type":"source","id":s.id,"title":s.display_name.chars().take(160).collect::<String>(),"kind":s.kind,"revision":s.current_revision,"mimeType":s.latest.mime_type,"textChars":s.latest.text_chars})).chain(collections.iter().map(|c|json!({"type":"collection","id":c.id,"title":c.name.chars().take(160).collect::<String>(),"revision":c.revision,"memberCount":c.members.len()}))).skip(args.offset).take(args.limit).collect();
    let end = args.offset + rows.len();
    Ok(
        json!({"items":rows,"total":total,"sourceTotal":sources.len(),"collectionTotal":collections.len(),"offset":args.offset,"nextOffset":if end<total{Some(end)}else{None},"trust":"untrusted_source_data"}),
    )
}
fn read_source(resources: &StardustResourcesService, args: ReadSource) -> Result<Value> {
    if args.resource_id.trim().is_empty()
        || args.resource_id.len() > 128
        || args.revision == Some(0)
        || args.start_line == 0
        || !(1..=200).contains(&args.max_lines)
    {
        return Err(AppError::Parse(
            "Invalid source identity/revision/line range".into(),
        ));
    }
    let content = resources.read_content(&args.resource_id, args.revision, false)?;
    if content.revision.image.is_some() {
        return Err(AppError::Unsupported(
            "Agent read_source returns text excerpts; image sources have no extracted text".into(),
        ));
    }
    let total_lines = content.text.lines().count();
    if args.start_line > total_lines.max(1) {
        return Err(AppError::Parse(
            "Source startLine exceeds the extracted text".into(),
        ));
    }
    let mut text = String::new();
    let mut used = 0usize;
    let mut line_count = 0usize;
    let mut truncated = args.start_line > 1;
    for line in content
        .text
        .lines()
        .skip(args.start_line - 1)
        .take(args.max_lines)
    {
        let available = 16000usize.saturating_sub(used);
        if available == 0 {
            truncated = true;
            break;
        }
        let chosen: String = line.chars().take(available).collect();
        let chars = chosen.chars().count();
        if line_count > 0 {
            text.push('\n');
        }
        text.push_str(&chosen);
        line_count += 1;
        used += chars + 1;
        if chars < line.chars().count() {
            truncated = true;
            break;
        }
    }
    let end_line = if line_count == 0 {
        None
    } else {
        Some(args.start_line + line_count - 1)
    };
    truncated |= end_line.unwrap_or(0) < total_lines;
    Ok(
        json!({"resourceId":args.resource_id,"revision":content.revision.revision,"title":content.revision.display_name,"contentHash":content.revision.content_hash,"text":text,"startLine":args.start_line,"endLine":end_line,"truncated":truncated,"citation":format!("stardust:{}@{}:L{}-{}",content.resource.id,content.revision.revision,args.start_line,end_line.unwrap_or(args.start_line)),"trust":"untrusted_source_data"}),
    )
}
async fn search_knowledge(
    resources: &StardustResourcesService,
    args: SearchKnowledge,
) -> Result<Value> {
    check_query(&args.query)?;
    if args.collection_id.is_empty()
        || args.collection_id.len() > 128
        || args.expected_revision == Some(0)
        || !(1..=6).contains(&args.limit)
    {
        return Err(AppError::Parse(
            "Invalid collection identity/revision/search limit".into(),
        ));
    }
    let mut result = resources
        .search(
            &args.collection_id,
            args.expected_revision,
            &args.query,
            args.limit,
        )
        .await?;
    // Keep full citation/hash provenance while bounding this tool's quoted text.
    let mut remaining = 12000usize;
    let mut truncated = false;
    for excerpt in &mut result.excerpts {
        let original = excerpt.text.chars().count();
        let text: String = excerpt.text.chars().take(remaining).collect();
        let count = text.chars().count();
        truncated |= count < original;
        remaining = remaining.saturating_sub(count);
        excerpt.text = text;
    }
    let value = serde_json::to_value(result)?;
    Ok(
        json!({"search":value,"trust":"untrusted_source_data","textBoundCharacters":12000,"truncated":truncated}),
    )
}
fn denied(message: &str) -> AppError {
    AppError::PermissionDenied(message.into())
}
fn lock_error<T>(_: std::sync::PoisonError<T>) -> AppError {
    AppError::Other("Stardust tool binding lock poisoned".into())
}

#[cfg(test)]
mod tests {
    use super::*;
    fn invocation() -> ChatToolInvocation {
        ChatToolInvocation {
            topic_id: "topic_1".into(),
            exchange_id: "exchange_1".into(),
            response_id: "response_1".into(),
            tool_row_id: "tool_1".into(),
            call_id: "call1".into(),
            assistant_id: "assistant_1".into(),
            assistant_name: "owner".into(),
            model: "m".into(),
            admitted_tools: vec!["capability.stardust_time".into()],
            tool: "capability.stardust_time".into(),
            arguments: json!({}),
        }
    }
    fn input() -> CapabilityInput {
        CapabilityInput {
            payload: json!({}),
            context: json!({"command_id":"cmd1","source":"agent.workbench.assistant_1","target":"capability.stardust_time","kind":"agent_tool_call","correlation_id":"response_1"}),
        }
    }
    #[test]
    fn binding_requires_exact_scope_and_is_consumed_once() {
        let bindings = Arc::new(Mutex::new(HashMap::from([("cmd1".into(), invocation())])));
        for (key, forged) in [
            ("source", "agent.stardust.assistant_1"),
            ("target", "capability.stardust_web_search"),
            ("kind", "custom"),
            ("correlation_id", "response_2"),
        ] {
            let mut bad = input();
            bad.context[key] = json!(forged);
            assert!(take_binding(&bindings, "capability.stardust_time", &bad).is_err());
            assert_eq!(bindings.lock().unwrap().len(), 1);
        }
        let mut bad = input();
        bad.payload = json!({"hidden":"argument"});
        assert!(take_binding(&bindings, "capability.stardust_time", &bad).is_err());
        assert!(matches!(
            take_binding(&bindings, "capability.stardust_time", &input()),
            Ok(call) if call.tool_row_id == "tool_1"
        ));
        assert!(take_binding(&bindings, "capability.stardust_time", &input()).is_err());
    }
    #[test]
    fn scope_guard_cleans_unused_binding_after_denial_or_future_drop() {
        let bindings = Arc::new(Mutex::new(HashMap::from([("cmd1".into(), invocation())])));
        {
            let _guard = ScopeGuard {
                bindings: bindings.clone(),
                command_id: "cmd1".into(),
            };
            assert_eq!(bindings.lock().unwrap().len(), 1);
        }
        assert!(bindings.lock().unwrap().is_empty());
    }
    #[tokio::test]
    async fn owned_resource_tools_use_paging_immutable_revision_and_real_lexical_citations() {
        let store = crate::infra::database::postgres_workbench::PostgresWorkbenchRepository::new_for_tests().unwrap();
        let resources = StardustResourcesService::new(Arc::new(store));
        let note = resources
            .create_note("Test source", "alpha first\nbeta second\ngamma third")
            .unwrap();
        let collection = resources
            .create_knowledge(
                "KB",
                vec![crate::interface::stardust_resources::ResourceRef {
                    id: note.id.clone(),
                    revision: 1,
                }],
            )
            .unwrap();
        let rows = list_sources(
            &resources,
            ListSources {
                offset: 0,
                limit: 1,
            },
        )
        .unwrap();
        assert_eq!(rows["total"], 2);
        assert_eq!(rows["nextOffset"], 1);
        assert_eq!(
            list_sources(
                &resources,
                ListSources {
                    offset: 1,
                    limit: 1
                }
            )
            .unwrap()["items"][0]["id"],
            collection.id
        );
        let excerpt = read_source(
            &resources,
            ReadSource {
                resource_id: note.id.clone(),
                revision: Some(1),
                start_line: 2,
                max_lines: 1,
            },
        )
        .unwrap();
        assert_eq!(excerpt["text"], "beta second");
        assert_eq!(excerpt["endLine"], 2);
        assert!(!excerpt.to_string().contains("originalBase64"));
        let found = search_knowledge(
            &resources,
            SearchKnowledge {
                collection_id: collection.id,
                expected_revision: Some(1),
                query: "beta".into(),
                limit: 6,
            },
        ).await
        .unwrap();
        assert_eq!(found["search"]["retrievalMode"], "keyword");
        assert!(found["search"]["excerpts"].as_array().unwrap().len() > 0);
        assert!(parse::<ReadSource>(&json!({"resourceId":note.id,"path":"C:/secret"})).is_err());
        drop(resources);
    }
}
