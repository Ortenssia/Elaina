//! The built-in Stardust tools that Agent tasks and chat answers call: their
//! catalog, model schemas and web search route rule, and the contract between
//! a chat answer and the host that executes its calls
//! (`runtime::stardust_tools`).
use crate::domain::stardust::workbench::{ChatModelRoute, ChatSettings};
use crate::infra::loader::config::{ModelRoute, RuntimeConfig};
use crate::interface::stardust_agent::{AgentToolInfo, AGENT_TOOL_IDS};
pub use crate::interface::stardust_agent::WEB_SEARCH_TOOL as WEB_SEARCH;
use crate::{AppError, Result};
use futures::future::BoxFuture;
use serde_json::{json, Value};
use std::sync::Arc;

pub fn catalog() -> Vec<AgentToolInfo> {
    let descriptions = [
        ("Time", "Read the current local time."),
        (
            "Sources",
            "List Stardust source and knowledge collection metadata.",
        ),
        (
            "Read source",
            "Read a bounded excerpt from a Stardust source.",
        ),
        (
            "Knowledge search",
            "Search an explicitly selected Stardust knowledge collection.",
        ),
        (
            "Read webpage",
            "Read a bounded public webpage as untrusted source data.",
        ),
        (
            "Web search",
            "Search with the assistant's explicit official DeepSeek search route.",
        ),
    ];
    AGENT_TOOL_IDS
        .iter()
        .zip(descriptions)
        .map(|(id, (name, description))| AgentToolInfo {
            id: (*id).into(),
            name: name.into(),
            description: description.into(),
            requires_search_route: *id == WEB_SEARCH,
        })
        .collect()
}

/// The function name a model sees for a tool id.
pub fn function_name(id: &str) -> &str {
    id.strip_prefix("capability.").unwrap_or(id)
}

/// The tool id a model's function name refers to.
pub fn qualify(tool: &str) -> String {
    if tool.starts_with("capability.") {
        tool.into()
    } else {
        format!("capability.{tool}")
    }
}

pub fn schemas(ids: &[String]) -> Vec<Value> {
    ids.iter().map(|id|{let name=function_name(id);let info=match name{
    "stardust_time"=>("Read current time",json!({}),vec![]),
    "stardust_list_sources"=>("List owned source and knowledge metadata",json!({"offset":{"type":"integer","minimum":0},"limit":{"type":"integer","minimum":1,"maximum":64}}),vec![]),
    "stardust_read_source"=>("Read a bounded untrusted source excerpt",json!({"resourceId":{"type":"string"},"revision":{"type":"integer","minimum":1},"startLine":{"type":"integer","minimum":1},"maxLines":{"type":"integer","minimum":1,"maximum":200}}),vec!["resourceId"]),
    "stardust_search_knowledge"=>("Search an explicitly selected owned knowledge collection",json!({"collectionId":{"type":"string"},"expectedRevision":{"type":"integer","minimum":1},"query":{"type":"string","minLength":1,"maxLength":512},"limit":{"type":"integer","minimum":1,"maximum":6}}),vec!["collectionId","query"]),
    "stardust_read_webpage"=>("Read a bounded public webpage as untrusted data",json!({"url":{"type":"string","maxLength":2048}}),vec!["url"]),
    _=>("Search with explicit official DeepSeek search route",json!({"query":{"type":"string","minLength":1,"maxLength":512}}),vec!["query"]),
};json!({"type":"function","function":{"name":name,"description":info.0,"parameters":{"type":"object","properties":info.1,"required":info.2,"additionalProperties":false}}})}).collect()
}

/// Web search runs only through a configured official DeepSeek provider; with
/// `credentials`, its key and timeout must also be usable now. The caller
/// checks the route's shape.
pub fn validate_search_route(
    route: &ModelRoute,
    config: &RuntimeConfig,
    credentials: bool,
) -> Result<()> {
    let provider = config
        .providers
        .get(&route.provider)
        .ok_or_else(|| AppError::Config("Web search provider is not configured".into()))?;
    let url = reqwest::Url::parse(&provider.base_url)
        .map_err(|_| AppError::Config("Unsupported web search provider origin".into()))?;
    if url.scheme() != "https"
        || url.host_str() != Some("api.deepseek.com")
        || url.port_or_known_default() != Some(443)
        || !url.username().is_empty()
        || url.password().is_some()
        || url.query().is_some()
        || url.fragment().is_some()
    {
        return Err(AppError::Unsupported(
            "Web search requires an explicit official DeepSeek provider route".into(),
        ));
    }
    if credentials {
        crate::infra::providers::deepseek_search::validate_search_route(config, route)?;
    }
    Ok(())
}

pub fn search_model_route(route: &ChatModelRoute) -> ModelRoute {
    ModelRoute {
        provider: route.provider.clone(),
        model: route.model.clone(),
        thinking_mode: route.thinking_mode.clone(),
        streaming_tools: false,
    }
}

/// Checks chat settings' tools against the configuration: web search needs a
/// search route on a configured official DeepSeek provider.
pub fn validate_chat_tools(
    settings: &ChatSettings,
    config: &RuntimeConfig,
    credentials: bool,
) -> Result<()> {
    if !settings.tools.iter().any(|id| id == WEB_SEARCH) {
        return Ok(());
    }
    let route = settings
        .search_route
        .as_ref()
        .ok_or_else(|| AppError::Config("联网搜索需要指定搜索模型".into()))?;
    validate_search_route(&search_model_route(route), config, credentials)
}

/// One call a running chat answer asks the host to execute. Only the chat
/// service builds it, from the answer's admission and the call's stored row.
#[derive(Debug, Clone, PartialEq)]
pub struct ChatToolInvocation {
    pub topic_id: String,
    pub exchange_id: String,
    pub response_id: String,
    /// The stored row of this call.
    pub tool_row_id: String,
    pub call_id: String,
    pub assistant_id: String,
    pub assistant_name: String,
    /// The answer's model.
    pub model: String,
    /// The tools admitted for the answer.
    pub admitted_tools: Vec<String>,
    pub tool: String,
    pub arguments: Value,
}

/// What a validated chat call may use: the provider configuration captured
/// when its answer was accepted and the answer's search route.
pub struct ChatToolScope {
    pub config: Arc<RuntimeConfig>,
    pub search_route: Option<ModelRoute>,
}

pub type ChatToolHost =
    Arc<dyn Fn(ChatToolInvocation) -> BoxFuture<'static, Result<String>> + Send + Sync>;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::infra::loader::config::ProviderConfig;

    #[test]
    fn web_search_needs_a_configured_official_deepseek_route() {
        let provider = |url: &str, key: &str| ProviderConfig {
            base_url: url.into(),
            api_key: key.into(),
            api_type: Default::default(),
            timeout_seconds: 30,
            max_tokens: 1024,
            temperature: 0.5,
            model_parameters: Default::default(),
        };
        let mut config = RuntimeConfig::default();
        config.providers.clear();
        let mut settings = ChatSettings {
            tools: vec![WEB_SEARCH.into()],
            search_route: Some(ChatModelRoute {
                provider: "DeepSeek".into(),
                model: "deepseek-chat".into(),
                thinking_mode: None,
            }),
            ..Default::default()
        };
        assert!(validate_chat_tools(&settings, &config, false).is_err());
        config
            .providers
            .insert("DeepSeek".into(), provider("https://example.com/v1", "key"));
        assert!(matches!(
            validate_chat_tools(&settings, &config, false),
            Err(AppError::Unsupported(_))
        ));
        config
            .providers
            .insert("DeepSeek".into(), provider("https://api.deepseek.com", ""));
        assert!(validate_chat_tools(&settings, &config, false).is_ok());
        assert!(validate_chat_tools(&settings, &config, true).is_err(), "no key");
        config
            .providers
            .insert("DeepSeek".into(), provider("https://api.deepseek.com", "key"));
        assert!(validate_chat_tools(&settings, &config, true).is_ok());
        settings.tools = vec!["capability.stardust_time".into()];
        settings.search_route = None;
        config.providers.clear();
        assert!(validate_chat_tools(&settings, &config, true).is_ok());
    }
}
