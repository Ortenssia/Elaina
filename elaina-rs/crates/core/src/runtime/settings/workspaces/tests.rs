use super::*;
use crate::infra::loader::config::StardustWorkbenchConfig;
use serde_json::json;

// Catalog storage, CAS and archiving are covered by the PostgreSQL repository
// tests (`infra::database::postgres_workbench::{assistants,drawing}`). These
// tests cover the configuration import input and catalog validation.

#[test]
fn legacy_catalogs_seed_only_absent_fields_and_explicit_empty_preferences_survive() {
    let legacy = json!({"chat":{"defaultModels":[{"provider":"connection","model":"legacy-chat"}],"systemPrompt":"old prompt"},"drawing":{"defaultModel":{"provider":"connection","model":"legacy-image"}}});
    let migrated: StardustWorkbenchConfig = serde_json::from_value(legacy.clone()).unwrap();
    let chat = migrated.legacy_chat_workspace_catalog();
    assert_eq!(chat.assistants[0].settings.models[0].model, "legacy-chat");
    assert_eq!(chat.assistants[0].settings.system_prompt, "old prompt");
    assert_eq!(
        migrated.legacy_drawing_workspace_catalog().workspaces[0]
            .default_model
            .as_ref()
            .unwrap()
            .model,
        "legacy-image"
    );
    // Both catalogs are import input only and are never written back.
    let written = serde_json::to_value(&migrated).unwrap();
    assert!(written.get("chatWorkspaces").is_none());
    assert!(written.get("drawingWorkspaces").is_none());
    let mut explicit = legacy;
    explicit["chatWorkspaces"] = serde_json::to_value(AssistantCatalog::default()).unwrap();
    explicit["drawingWorkspaces"] =
        serde_json::to_value(DrawingWorkspaceCatalog::default()).unwrap();
    let config: StardustWorkbenchConfig = serde_json::from_value(explicit.clone()).unwrap();
    assert!(config.legacy_chat_workspace_catalog().assistants[0]
        .settings
        .models
        .is_empty());
    assert!(config.legacy_drawing_workspace_catalog().workspaces[0]
        .default_model
        .is_none());
    explicit["drawingWorkspaces"] = Value::Null;
    assert!(serde_json::from_value::<StardustWorkbenchConfig>(explicit).is_err());
}

#[test]
fn workspace_validation_rejects_invalid_display_ids_models_and_paths() {
    let baseline = AssistantCatalog::default();
    for patch in [
        json!({"fontSize":11}),
        json!({"lineHeight":2.3}),
        json!({"renderMode":"html"}),
        json!({"fontFamily":"url(evil)"}),
        json!({"contentWidth":"arbitrary"}),
        json!({"fontSize":16.5}),
    ] {
        let mut value = serde_json::to_value(&baseline).unwrap();
        for (key, item) in patch.as_object().unwrap() {
            value["assistants"][0]["display"][key] = item.clone();
        }
        let result = serde_json::from_value::<AssistantCatalog>(value);
        assert!(result.is_err() || result.unwrap().validate().is_err());
    }
    let mut chat = baseline;
    chat.assistants[0].id = "../escape".into();
    assert!(chat.validate().is_err());
    let mut drawing = DrawingWorkspaceCatalog::default();
    drawing.workspaces[0].output_directory = Some("relative/output".into());
    assert!(drawing.validate().is_err());
    drawing.workspaces[0].output_directory = None;
    drawing.workspaces[0].options.size = Some("200000x200000".into());
    assert!(drawing.validate().is_err());
    let mut too_many = AssistantCatalog::default();
    for index in 0..32 {
        let mut item = too_many.assistants[0].clone();
        item.id = format!("extra-{index}");
        too_many.assistants.push(item);
    }
    assert!(too_many.validate().is_err());
}

#[test]
fn assistant_tools_are_known_once_with_a_search_route_and_bounded_calls() {
    use crate::domain::stardust::workbench::ChatModelRoute;
    let tool = |name: &str| format!("capability.{name}");
    let mut catalog = AssistantCatalog::default();
    catalog.assistants[0].settings.tools = vec![tool("stardust_time"), tool("plugin.echo.run")];
    assert!(catalog.validate().is_ok(), "plugin tools are capability ids too");
    for tools in [
        vec!["stardust_time".to_string()],
        vec![tool("bad id")],
        vec![tool("stardust_time"), tool("stardust_time")],
        vec![tool("stardust_web_search")],
        (0..17).map(|index| tool(&format!("plugin.tool{index}"))).collect(),
    ] {
        let mut invalid = catalog.clone();
        invalid.assistants[0].settings.tools = tools;
        assert!(invalid.validate().is_err());
    }
    for calls in [0, 33] {
        let mut invalid = catalog.clone();
        invalid.assistants[0].settings.max_tool_calls = calls;
        assert!(invalid.validate().is_err());
    }
    let mut search = catalog.clone();
    search.assistants[0].settings.tools.push(tool("stardust_web_search"));
    search.assistants[0].settings.search_route = Some(ChatModelRoute {
        provider: "DeepSeek".into(),
        model: "deepseek-chat".into(),
        thinking_mode: None,
    });
    assert!(search.validate().is_ok());
    search.assistants[0].settings.search_route.as_mut().unwrap().model = " padded".into();
    assert!(search.validate().is_err());
    // Tool-free settings keep their stored shape.
    let stored = serde_json::to_value(AssistantCatalog::default()).unwrap();
    let settings = &stored["assistants"][0]["settings"];
    assert!(settings.get("tools").is_none());
    assert!(settings.get("searchRoute").is_none());
    assert!(settings.get("maxToolCalls").is_none());
}
