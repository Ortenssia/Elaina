use super::*;
use crate::domain::stardust::workbench::{ChatModelRoute, ChatPurpose};
use crate::infra::loader::config::StardustWorkbenchConfig;
use crate::infra::vfs::LocalFsBackend;
use serde_json::json;
use std::sync::{
    atomic::{AtomicBool, Ordering},
    Arc,
};

struct Fixture {
    root: std::path::PathBuf,
    vfs: VfsMount,
}
impl Fixture {
    async fn new() -> Self {
        let root = std::env::temp_dir().join(crate::interface::new_protocol_id("workspace-cas"));
        let vfs = VfsMount::new();
        vfs.mount("/sys", Arc::new(LocalFsBackend::new(root.clone())));
        let mut config = RuntimeConfig::default();
        config.traveler.name = "untouched traveler".into();
        config.stardust.persona = "untouched creative profile".into();
        config.stardust.workbench.agent.default_model =
            Some(crate::interface::stardust_agent::AgentModelRoute {
                provider: "independent".into(),
                model: "agent".into(),
                thinking_mode: None,
            });
        save_runtime_config_vfs(&vfs, &config).await.unwrap();
        Self { root, vfs }
    }
    fn load(&self) -> RuntimeConfig {
        load_runtime_config(&self.root).unwrap()
    }
    fn bytes(&self) -> Vec<u8> {
        std::fs::read(self.root.join("setting.yaml")).unwrap()
    }
}
impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.root);
    }
}
fn other_domains(config: &RuntimeConfig) -> Value {
    let mut value = serde_json::to_value(config).unwrap();
    value["stardust"]["workbench"]
        .as_object_mut()
        .unwrap()
        .remove("chatWorkspaces");
    value
}
fn edited_chat(config: &RuntimeConfig, name: &str) -> ChatWorkspaceCatalog {
    let mut catalog = config.stardust.workbench.chat_workspace_catalog();
    let mut workspace = catalog.workspaces[0].clone();
    workspace.id = "named-project".into();
    workspace.name = name.into();
    workspace.revision = 1;
    workspace.settings.system_prompt = "  literal instruction\n".into();
    workspace.settings.models = vec![ChatModelRoute {
        provider: "connection".into(),
        model: "owned-chat".into(),
        thinking_mode: None,
    }];
    workspace.display.font_family = "mono".into();
    workspace.display.font_size = 20;
    workspace.display.code_wrap = true;
    catalog.workspaces.push(workspace);
    catalog.selected_id = "named-project".into();
    catalog
}

#[test]
fn legacy_catalogs_seed_only_absent_fields_and_explicit_empty_preferences_survive() {
    let legacy = json!({"chat":{"defaultModels":[{"provider":"connection","model":"legacy-chat"}],"systemPrompt":"old prompt"},"drawing":{"defaultModel":{"provider":"connection","model":"legacy-image"}}});
    let migrated: StardustWorkbenchConfig = serde_json::from_value(legacy.clone()).unwrap();
    assert_eq!(
        migrated.chat_workspaces.workspaces[0].settings.models[0].model,
        "legacy-chat"
    );
    assert_eq!(
        migrated.chat_workspaces.workspaces[0]
            .settings
            .system_prompt,
        "old prompt"
    );
    assert_eq!(
        migrated.drawing_workspaces.workspaces[0]
            .default_model
            .as_ref()
            .unwrap()
            .model,
        "legacy-image"
    );
    let mut explicit = legacy;
    explicit["chatWorkspaces"] = serde_json::to_value(ChatWorkspaceCatalog::default()).unwrap();
    explicit["drawingWorkspaces"] =
        serde_json::to_value(DrawingWorkspaceCatalog::default()).unwrap();
    let config: StardustWorkbenchConfig = serde_json::from_value(explicit.clone()).unwrap();
    assert!(config.chat_workspace_catalog().workspaces[0]
        .settings
        .models
        .is_empty());
    assert!(config.drawing_workspace_catalog().workspaces[0]
        .default_model
        .is_none());
    explicit["drawingWorkspaces"] = Value::Null;
    assert!(serde_json::from_value::<StardustWorkbenchConfig>(explicit).is_err());
}

#[test]
fn workspace_validation_rejects_invalid_display_ids_models_and_paths() {
    let baseline = ChatWorkspaceCatalog::default();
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
            value["workspaces"][0]["display"][key] = item.clone();
        }
        let result = serde_json::from_value::<ChatWorkspaceCatalog>(value);
        assert!(result.is_err() || result.unwrap().validate().is_err());
    }
    let mut chat = baseline;
    chat.workspaces[0].id = "../escape".into();
    assert!(chat.validate().is_err());
    let mut drawing = DrawingWorkspaceCatalog::default();
    drawing.workspaces[0].output_directory = Some("relative/output".into());
    assert!(drawing.validate().is_err());
    drawing.workspaces[0].output_directory = None;
    drawing.workspaces[0].options.size = Some("200000x200000".into());
    assert!(drawing.validate().is_err());
    let mut too_many = ChatWorkspaceCatalog::default();
    for index in 0..32 {
        let mut item = too_many.workspaces[0].clone();
        item.id = format!("extra-{index}");
        too_many.workspaces.push(item);
    }
    assert!(too_many.validate().is_err());
}

#[tokio::test]
async fn catalog_cas_reopens_preferences_preserves_other_domains_and_stale_write_bytes() {
    let fixture = Fixture::new().await;
    let before = fixture.load();
    let catalog = edited_chat(&before, "项目讨论");
    let published = AtomicBool::new(false);
    let result = persist(
        &fixture.root,
        &fixture.vfs,
        Write::Chat {
            catalog: catalog.clone(),
            expected_revision: 1,
        },
        |_| published.store(true, Ordering::SeqCst),
    )
    .await
    .unwrap();
    assert!(published.load(Ordering::SeqCst));
    assert_eq!(result["revision"], 2);
    assert_eq!(result["selectedId"], "named-project");
    let reopened = fixture.load();
    assert_eq!(other_domains(&before), other_domains(&reopened));
    assert_eq!(
        reopened.stardust.workbench.chat_workspaces.workspaces[1]
            .settings
            .system_prompt,
        "  literal instruction\n"
    );
    assert_eq!(
        reopened.stardust.workbench.chat_workspaces.workspaces[1]
            .display
            .font_size,
        20
    );
    let bytes = fixture.bytes();
    assert!(persist(
        &fixture.root,
        &fixture.vfs,
        Write::Chat {
            catalog,
            expected_revision: 1
        },
        |_| panic!("stale published")
    )
    .await
    .is_err());
    assert_eq!(fixture.bytes(), bytes);
    let mut changed = reopened.stardust.workbench.chat_workspace_catalog();
    changed.workspaces[1].name = "重命名".into();
    let result = persist(
        &fixture.root,
        &fixture.vfs,
        Write::Chat {
            catalog: changed,
            expected_revision: 2,
        },
        |_| {},
    )
    .await
    .unwrap();
    assert_eq!(result["workspaces"][0]["revision"], 1);
    assert_eq!(result["workspaces"][1]["revision"], 2);
}

#[tokio::test]
async fn concurrent_owner_writes_merge_and_same_owner_cas_has_one_winner() {
    let fixture = Fixture::new().await;
    let config = fixture.load();
    let chat = edited_chat(&config, "chat");
    let mut drawing = DrawingWorkspaceCatalog::default();
    let mut item = drawing.workspaces[0].clone();
    item.id = "drawing-project".into();
    item.name = "illustration".into();
    item.options.quality = Some("high".into());
    drawing.workspaces.push(item);
    drawing.selected_id = "drawing-project".into();
    let (chat_result, drawing_result) = tokio::join!(
        persist(
            &fixture.root,
            &fixture.vfs,
            Write::Chat {
                catalog: chat,
                expected_revision: 1
            },
            |_| {}
        ),
        persist(
            &fixture.root,
            &fixture.vfs,
            Write::Drawing {
                catalog: drawing,
                expected_revision: 1
            },
            |_| {}
        )
    );
    assert!(chat_result.is_ok() && drawing_result.is_ok());
    let current = fixture.load();
    assert_eq!(
        current.stardust.workbench.chat_workspaces.selected_id,
        "named-project"
    );
    assert_eq!(
        current.stardust.workbench.drawing_workspaces.selected_id,
        "drawing-project"
    );
    let mut one = current.stardust.workbench.chat_workspace_catalog();
    one.workspaces[1].name = "winner-one".into();
    let mut two = one.clone();
    two.workspaces[1].name = "winner-two".into();
    let (one, two) = tokio::join!(
        persist(
            &fixture.root,
            &fixture.vfs,
            Write::Chat {
                catalog: one,
                expected_revision: 2
            },
            |_| {}
        ),
        persist(
            &fixture.root,
            &fixture.vfs,
            Write::Chat {
                catalog: two,
                expected_revision: 2
            },
            |_| {}
        )
    );
    assert_eq!(usize::from(one.is_ok()) + usize::from(two.is_ok()), 1);
}

#[tokio::test]
async fn failed_persistence_does_not_publish_or_change_authoritative_catalog() {
    let fixture = Fixture::new().await;
    let before = fixture.bytes();
    let broken = fixture.root.join("blocked-vfs");
    std::fs::create_dir_all(broken.join("setting.yaml")).unwrap();
    let vfs = VfsMount::new();
    vfs.mount("/sys", Arc::new(LocalFsBackend::new(broken)));
    let published = AtomicBool::new(false);
    let catalog = edited_chat(&fixture.load(), "cannot save");
    assert!(persist(
        &fixture.root,
        &vfs,
        Write::Chat {
            catalog,
            expected_revision: 1
        },
        |_| published.store(true, Ordering::SeqCst)
    )
    .await
    .is_err());
    assert!(!published.load(Ordering::SeqCst));
    assert_eq!(fixture.bytes(), before);
    assert_eq!(
        fixture.load().stardust.workbench.chat_workspaces.revision,
        1
    );
}

#[test]
fn workspace_removal_retains_owned_journals_and_legacy_default_membership() {
    let root = std::env::temp_dir().join(crate::interface::new_protocol_id("workspace-journal"));
    let service = crate::service::stardust::workbench::WorkbenchChatService::new(
        &root,
        Arc::new(RuntimeConfig::default),
        crate::interface::bus::EventBus::new(16).0,
    )
    .unwrap();
    let thread = service
        .create_thread_in_workspace(
            ChatPurpose::Chat,
            "kept history",
            Default::default(),
            "deleted-workspace",
        )
        .unwrap();
    let mut legacy = serde_json::to_value(&thread).unwrap();
    legacy.as_object_mut().unwrap().remove("workspaceId");
    let legacy: crate::domain::stardust::workbench::ChatThread =
        serde_json::from_value(legacy).unwrap();
    assert_eq!(legacy.workspace_id, "default");
    assert!(service
        .store
        .update_thread(&thread.id, |thread| {
            thread.workspace_id = "different".into();
            Ok(())
        })
        .is_err());
    let reopened = crate::infra::database::json_workbench::JsonWorkbenchStore::open(
        root.join("Data/Runtime/Stardust/workbench.json"),
    )
    .unwrap();
    assert_eq!(
        reopened.get(&thread.id).unwrap().workspace_id,
        "deleted-workspace"
    );
    let catalog = ChatWorkspaceCatalog::default();
    assert!(catalog.find(&thread.workspace_id).is_err());
    assert!(catalog.find("default").is_ok());
    drop(reopened);
    drop(service);
    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn strict_workspace_actions_require_cas_and_reject_wrong_owner_schema() {
    let catalog = ChatWorkspaceCatalog::default();
    assert!(serde_json::from_value::<Write>(
        json!({"action":"stardust_chat_workspaces_save","catalog":catalog})
    )
    .is_err());
    assert!(serde_json::from_value::<Write>(
        json!({"action":"stardust_drawing_workspaces_save","catalog":catalog,"expected_revision":1})
    )
    .is_err());
    assert!(serde_json::from_value::<Write>(json!({"action":"stardust_chat_workspaces_save","catalog":catalog,"expected_revision":1,"providers":{}})).is_err());
}
