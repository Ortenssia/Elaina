//! The six built-in Stardust tools, executed for Agent tasks and chat answers.
//! A one-shot trusted binding precedes canonical runtime authorization;
//! manually dispatched capabilities have no execution context.
use super::AppRuntime;
use crate::infra::{
    loader::config::{ModelRoute, RuntimeConfig},
    providers::deepseek_search,
    public_page::read_public_page,
};
use crate::interface::{
    capability::{
        Capability, CapabilityDescriptor, CapabilityInput, CapabilityKind, CapabilityOutput,
    },
    new_protocol_id,
    object::{AppObject, ObjectMetadata, ObjectType},
    registry::ObjectRegistry,
    stardust_agent::*,
    AgentProfile, AgentRuntimePort,
};
use crate::service::{
    agent::tool_adapter::{dispatch_scoped_capability, AgentToolExecutionContext},
    stardust::{
        agent::{AgentToolHost, StardustAgentService},
        resources::StardustResourcesService,
        tools::{self, ChatToolHost, ChatToolInvocation, ChatToolScope},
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

/// What a call was admitted for: an Agent task or a chat answer.
#[derive(Debug, Clone)]
enum Binding {
    Agent(AgentToolInvocation),
    Chat(ChatToolInvocation),
}
impl Binding {
    fn tool(&self) -> &str {
        match self {
            Self::Agent(invocation) => &invocation.tool,
            Self::Chat(invocation) => &invocation.tool,
        }
    }
    fn arguments(&self) -> &Value {
        match self {
            Self::Agent(invocation) => &invocation.arguments,
            Self::Chat(invocation) => &invocation.arguments,
        }
    }
    /// The audited principal the call runs as.
    fn principal(&self) -> String {
        match self {
            Self::Agent(invocation) => format!("agent.stardust.{}", invocation.assistant.id),
            Self::Chat(invocation) => format!("agent.workbench.{}", invocation.assistant_id),
        }
    }
    /// The task or answer the call belongs to.
    fn correlation(&self) -> &str {
        match self {
            Self::Agent(invocation) => &invocation.task_id,
            Self::Chat(invocation) => &invocation.response_id,
        }
    }
}
type Bindings = Arc<Mutex<HashMap<String, Binding>>>;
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
/// Where a web search finds its provider settings and route.
enum SearchScope {
    Agent(Arc<StardustAgentService>, String, Option<ModelRoute>),
    Chat(ChatToolScope),
}
impl SearchScope {
    fn resolve(self) -> Result<(Arc<RuntimeConfig>, ModelRoute)> {
        let (config, route) = match self {
            Self::Agent(agent, task_id, route) => {
                (Arc::new(agent.execution_config(&task_id)?), route)
            }
            Self::Chat(scope) => (scope.config, scope.search_route),
        };
        Ok((
            config,
            route.ok_or_else(|| denied("The assistant has no frozen search route"))?,
        ))
    }
}
struct OwnedTool {
    metadata: ObjectMetadata,
    descriptor: CapabilityDescriptor,
    bindings: Bindings,
    agent: Weak<StardustAgentService>,
    chat: Weak<WorkbenchChatService>,
    runtime: Weak<AppRuntime>,
}
impl AppObject for OwnedTool {
    fn metadata(&self) -> &ObjectMetadata {
        &self.metadata
    }
}
impl OwnedTool {
    /// Re-checks a binding against its owner at the effect boundary.
    fn admit(&self, binding: &Binding) -> Result<SearchScope> {
        match binding {
            Binding::Agent(invocation) => {
                let agent = self
                    .agent
                    .upgrade()
                    .ok_or_else(|| denied("Stardust Agent service is unavailable"))?;
                let task = agent.validate_tool_execution(
                    &invocation.task_id,
                    &invocation.tool,
                    &invocation.arguments,
                )?;
                if task.assistant != invocation.assistant
                    || task.route != invocation.route
                    || task.tools != invocation.admitted_tools
                    || !task.tool_records.iter().any(|r| {
                        r.call_id == invocation.call_id
                            && r.status == AgentToolStatus::Running
                            && r.tool == invocation.tool
                            && serde_json::from_str::<Value>(&r.arguments).ok().as_ref()
                                == Some(&invocation.arguments)
                    })
                {
                    return Err(denied(
                        "Agent binding does not match the exact durable attempt",
                    ));
                }
                let route = invocation.assistant.search_route.as_ref().map(|selected| {
                    ModelRoute {
                        provider: selected.provider.clone(),
                        model: selected.model.clone(),
                        thinking_mode: selected.thinking_mode.clone(),
                        streaming_tools: false,
                    }
                });
                Ok(SearchScope::Agent(agent, invocation.task_id.clone(), route))
            }
            Binding::Chat(invocation) => {
                let chat = self
                    .chat
                    .upgrade()
                    .ok_or_else(|| denied("Stardust chat service is unavailable"))?;
                Ok(SearchScope::Chat(chat.validate_tool_execution(invocation)?))
            }
        }
    }
}
impl Capability for OwnedTool {
    fn descriptor(&self) -> &CapabilityDescriptor {
        &self.descriptor
    }
    fn execute<'a>(&'a self, input: CapabilityInput) -> BoxFuture<'a, Result<CapabilityOutput>> {
        Box::pin(async move {
            let binding = take_binding(&self.bindings, &self.descriptor.id, &input)?;
            let search = self.admit(&binding)?;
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
                    search_knowledge(resources()?.as_ref(), args)?
                }
                "capability.stardust_read_webpage" => {
                    let args: ReadWebpage = parse(&input.payload)?;
                    serde_json::to_value(read_public_page(&args.url).await?)?
                }
                "capability.stardust_web_search" => {
                    let args: SearchQuery = parse(&input.payload)?;
                    check_query(&args.query)?;
                    let (config, route) = search.resolve()?;
                    deepseek_search::search_for_route(&config, &route, &args.query).await?
                }
                _ => return Err(denied("Unknown Stardust tool")),
            };
            let payload = json!({"status":"succeeded","result":result});
            if serde_json::to_vec(&payload)?.len() > MAX_AGENT_RECEIPT {
                return Err(AppError::Config("Stardust tool result exceeds64KiB".into()));
            }
            Ok(CapabilityOutput {
                payload,
                artifacts: vec![],
            })
        })
    }
}
impl AppRuntime {
    /// Registers the built-in tools once and gives their host to the Agent and
    /// chat services; fails after composing the available ones when either
    /// service is missing.
    pub fn attach_stardust_tool_hosts(self: &Arc<Self>) -> Result<()> {
        let agent = self.stardust.agent();
        let chat = self.stardust.workbench_chat();
        let bindings: Bindings = Arc::new(Mutex::new(HashMap::new()));
        let catalog = tools::catalog();
        let schemas = tools::schemas(&AGENT_TOOL_IDS.map(String::from));
        let capabilities: Vec<Arc<dyn Capability>> = catalog
            .iter()
            .zip(&schemas)
            .map(|(tool, schema)| {
                let mut metadata =
                    ObjectMetadata::new(&tool.id, ObjectType::Capability, &tool.name);
                metadata.description = tool.description.clone();
                metadata.tags = vec!["stardust".into(), "read_only".into()];
                Arc::new(OwnedTool {
                    metadata,
                    descriptor: CapabilityDescriptor {
                        id: tool.id.clone(),
                        kind: CapabilityKind::Custom("stardust_read_only".into()),
                        name: tool.name.clone(),
                        description: tool.description.clone(),
                        input_schema: schema["function"]["parameters"].clone(),
                        output_schema: json!({"type":"object"}),
                        extra: json!({"agent_usable":true,"stardust_owned":true,"read_only":true}),
                    },
                    bindings: bindings.clone(),
                    agent: agent.as_ref().map(Arc::downgrade).unwrap_or_default(),
                    chat: chat.as_ref().map(Arc::downgrade).unwrap_or_default(),
                    runtime: Arc::downgrade(self),
                }) as Arc<dyn Capability>
            })
            .collect();
        self.registry.register_batch(vec![], capabilities, vec![])?;
        let port: Arc<dyn AgentRuntimePort> = self.clone();
        let port = Arc::downgrade(&port);
        if let Ok(agent) = &agent {
            let (bindings, port, registry) = (bindings.clone(), port.clone(), self.registry.clone());
            let weak_agent = Arc::downgrade(agent);
            let host: AgentToolHost = Arc::new(move |invocation| {
                let (bindings, port, registry) = (bindings.clone(), port.clone(), registry.clone());
                let agent = weak_agent.clone();
                Box::pin(async move {
                    agent
                        .upgrade()
                        .ok_or_else(|| denied("Agent service is unavailable"))?
                        .validate_tool_execution(
                            &invocation.task_id,
                            &invocation.tool,
                            &invocation.arguments,
                        )?;
                    let principal = format!("agent.stardust.{}", invocation.assistant.id);
                    let profile = AgentProfile {
                        id: principal.clone(),
                        principal,
                        label: invocation.assistant.name.clone(),
                        model_route: invocation.route.model.clone(),
                        allowed_capabilities: invocation.admitted_tools.clone(),
                        default_enabled: false,
                        created_at: invocation.assistant.created_at.clone(),
                        updated_at: invocation.assistant.updated_at.clone(),
                    };
                    dispatch_bound(&port, &registry, bindings, profile, Binding::Agent(invocation))
                        .await
                })
            });
            agent.attach_tool_host(host)?;
        }
        if let Ok(chat) = &chat {
            let (bindings, port, registry) = (bindings.clone(), port.clone(), self.registry.clone());
            let weak_chat = Arc::downgrade(chat);
            let host: ChatToolHost = Arc::new(move |invocation| {
                let (bindings, port, registry) = (bindings.clone(), port.clone(), registry.clone());
                let chat = weak_chat.clone();
                Box::pin(async move {
                    chat.upgrade()
                        .ok_or_else(|| denied("Chat service is unavailable"))?
                        .validate_tool_execution(&invocation)?;
                    let principal = format!("agent.workbench.{}", invocation.assistant_id);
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
                    dispatch_bound(&port, &registry, bindings, profile, Binding::Chat(invocation))
                        .await
                })
            });
            chat.attach_tool_host(host)?;
        }
        agent.and(chat).map(|_| ())
    }
}
/// Dispatches one admitted call through the governed capability path, with a
/// single-use binding the capability consumes.
async fn dispatch_bound(
    port: &Weak<dyn AgentRuntimePort>,
    registry: &ObjectRegistry,
    bindings: Bindings,
    profile: AgentProfile,
    binding: Binding,
) -> Result<String> {
    let runtime = port
        .upgrade()
        .ok_or_else(|| denied("Runtime is unavailable"))?;
    let context = AgentToolExecutionContext {
        profile,
        correlation_id: Some(binding.correlation().into()),
    };
    let command_id = new_protocol_id("stardust-tool");
    let (tool, arguments) = (binding.tool().to_string(), binding.arguments().clone());
    {
        let mut map = bindings.lock().map_err(lock_error)?;
        if map.len() >= 16 {
            return Err(denied("Too many live Stardust tool bindings"));
        }
        map.insert(command_id.clone(), binding);
    }
    let _guard = ScopeGuard {
        bindings,
        command_id: command_id.clone(),
    };
    dispatch_scoped_capability(runtime.as_ref(), registry, &context, &tool, arguments, command_id)
        .await
}
fn take_binding(bindings: &Bindings, tool: &str, input: &CapabilityInput) -> Result<Binding> {
    let id = input.context["command_id"]
        .as_str()
        .ok_or_else(|| denied("Stardust tool has no trusted command scope"))?;
    let mut map = bindings.lock().map_err(lock_error)?;
    let binding = map
        .get(id)
        .ok_or_else(|| denied("Stardust tool requires a single-use admitted scope"))?;
    if binding.tool() != tool
        || input.context["target"] != tool
        || input.context["source"] != binding.principal()
        || input.context["correlation_id"] != binding.correlation()
        || input.context["kind"] != "agent_tool_call"
        || input.payload != *binding.arguments()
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
fn search_knowledge(resources: &StardustResourcesService, args: SearchKnowledge) -> Result<Value> {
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
    let mut result = resources.search(
        &args.collection_id,
        args.expected_revision,
        &args.query,
        args.limit,
    )?;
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
    fn invocation() -> AgentToolInvocation {
        let route = AgentModelRoute {
            provider: "p".into(),
            model: "m".into(),
            thinking_mode: None,
        };
        AgentToolInvocation {
            task_id: "task_1".into(),
            assistant: AgentAssistant {
                id: "assistant_1".into(),
                revision: 1,
                name: "owner".into(),
                system_prompt: "".into(),
                route: route.clone(),
                search_route: None,
                tools: vec!["capability.stardust_time".into()],
                max_iterations: 8,
                max_context_messages: 40,
                created_at: "now".into(),
                updated_at: "now".into(),
            },
            route,
            admitted_tools: vec!["capability.stardust_time".into()],
            call_id: "call1".into(),
            tool: "capability.stardust_time".into(),
            arguments: json!({}),
        }
    }
    fn input() -> CapabilityInput {
        CapabilityInput {
            payload: json!({}),
            context: json!({"command_id":"cmd1","source":"agent.stardust.assistant_1","target":"capability.stardust_time","kind":"agent_tool_call","correlation_id":"task_1"}),
        }
    }
    #[test]
    fn binding_requires_exact_scope_and_is_consumed_once() {
        let bindings = Arc::new(Mutex::new(HashMap::from([(
            "cmd1".into(),
            Binding::Agent(invocation()),
        )])));
        for key in ["source", "target", "kind", "correlation_id"] {
            let mut bad = input();
            bad.context[key] = json!("forged");
            assert!(take_binding(&bindings, "capability.stardust_time", &bad).is_err());
            assert_eq!(bindings.lock().unwrap().len(), 1);
        }
        let mut bad = input();
        bad.payload = json!({"hiddenTask":"task1"});
        assert!(take_binding(&bindings, "capability.stardust_time", &bad).is_err());
        assert!(matches!(
            take_binding(&bindings, "capability.stardust_time", &input()),
            Ok(Binding::Agent(call)) if call.call_id == "call1"
        ));
        assert!(take_binding(&bindings, "capability.stardust_time", &input()).is_err());
    }
    #[test]
    fn chat_binding_runs_as_its_workbench_assistant_for_its_answer() {
        let chat = ChatToolInvocation {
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
        };
        let bindings = Arc::new(Mutex::new(HashMap::from([("cmd1".into(), Binding::Chat(chat))])));
        // The Agent principal and task correlation of the same assistant are refused.
        assert!(take_binding(&bindings, "capability.stardust_time", &input()).is_err());
        let mut scoped = input();
        scoped.context["source"] = json!("agent.workbench.assistant_1");
        scoped.context["correlation_id"] = json!("response_1");
        assert!(matches!(
            take_binding(&bindings, "capability.stardust_time", &scoped),
            Ok(Binding::Chat(call)) if call.tool_row_id == "tool_1"
        ));
        assert!(bindings.lock().unwrap().is_empty());
    }
    #[test]
    fn scope_guard_cleans_unused_binding_after_denial_or_future_drop() {
        let bindings = Arc::new(Mutex::new(HashMap::from([(
            "cmd1".into(),
            Binding::Agent(invocation()),
        )])));
        {
            let _guard = ScopeGuard {
                bindings: bindings.clone(),
                command_id: "cmd1".into(),
            };
            assert_eq!(bindings.lock().unwrap().len(), 1);
        }
        assert!(bindings.lock().unwrap().is_empty());
    }
    #[test]
    fn owned_resource_tools_use_paging_immutable_revision_and_real_lexical_citations() {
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
        )
        .unwrap();
        assert_eq!(found["search"]["retrievalMode"], "keyword");
        assert!(found["search"]["excerpts"].as_array().unwrap().len() > 0);
        assert!(parse::<ReadSource>(&json!({"resourceId":note.id,"path":"C:/secret"})).is_err());
        drop(resources);
    }
}
