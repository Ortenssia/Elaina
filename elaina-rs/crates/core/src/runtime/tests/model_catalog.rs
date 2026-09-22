use super::*;

#[tokio::test]
async fn model_catalog_connection_and_selected_route_survive_settings_save_and_reload() {
    use crate::infra::loader::config::{load_runtime_config, save_runtime_config_vfs};
    use crate::infra::vfs::{LocalFsBackend, VfsMount};
    let root = std::env::temp_dir().join(crate::interface::new_protocol_id("model-settings-save"));
    let config_dir = root.join("Config");
    let vfs = VfsMount::new();
    vfs.mount("/sys", Arc::new(LocalFsBackend::new(config_dir.clone())));
    let mut draft = RuntimeConfig::default();
    draft.providers.insert(
        "MultimodelAPI".into(),
        serde_json::from_value(serde_json::json!({
            "base_url": "https://api.deepseek.com", "api_key": "fake-save-key"
        }))
        .unwrap(),
    );
    draft.reason_primary.provider = "MultimodelAPI".into();
    draft.reason_primary.model = "selected-from-new-endpoint".into();
    // Explicitly disabling perception must survive serialization and reload.
    draft.vision_primary = Default::default();
    draft.asr_primary = Default::default();
    save_runtime_config_vfs(&vfs, &draft).await.unwrap();
    let restored = load_runtime_config(&config_dir).unwrap();
    assert_eq!(
        restored.providers["MultimodelAPI"].base_url,
        "https://api.deepseek.com"
    );
    assert_eq!(restored.providers["MultimodelAPI"].api_key, "fake-save-key");
    assert_eq!(restored.reason_primary.provider, "MultimodelAPI");
    assert_eq!(restored.reason_primary.model, "selected-from-new-endpoint");
    assert!(!restored.vision_primary.is_enabled());
    assert!(!restored.asr_primary.is_enabled());
    assert_eq!(restored.vision_primary.provider, "");
    assert_eq!(restored.asr_primary.model, "");
}

#[tokio::test]
async fn disabled_vision_route_blocks_proactive_capture_even_with_grant() {
    let (runtime, _rx) = test_runtime();
    let probe = Arc::new(DesktopCaptureProbe::new());
    runtime.registry.register_capability(probe.clone()).unwrap();
    runtime.handle_settings_write(&AppCommand::new(
        "enable-visual-grant", "ui.frontend", "runtime.elaina", CommandKind::SettingsWrite,
    ).with_payload(serde_json::json!({ "action": "set_proactive_visual_roast_grant", "enabled": true })))
        .await.unwrap();
    let error = runtime
        .dispatch_proactive_visual_roast_capture()
        .await
        .unwrap_err();
    assert!(error.to_string().contains("视觉观测未启用"));
    assert!(probe.seen_payload().is_none());
}

#[tokio::test]
async fn model_catalog_commands_use_draft_endpoint_and_key_and_persist_new_inventory() {
    use crate::infra::providers::model_catalog::ModelCatalogStore;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let root =
        std::env::temp_dir().join(crate::interface::new_protocol_id("model-catalog-command"));
    let (runtime, _rx) = test_runtime_at(&root);
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let endpoint = format!("http://{}", listener.local_addr().unwrap());
    let server = tokio::spawn(async move {
        for (path, key, status, body) in [
            (
                "/draft/models",
                "draft-key",
                "200 OK",
                r#"{"data":[{"id":"new-model"}]}"#,
            ),
            ("/draft/models", "wrong-key", "401 Unauthorized", "{}"),
            (
                "/batch/models",
                "batch-key",
                "200 OK",
                r#"{"data":[{"id":"batch-model"}]}"#,
            ),
        ] {
            let (mut socket, _) = listener.accept().await.unwrap();
            let mut request = Vec::new();
            loop {
                let mut buffer = [0; 1024];
                let size = socket.read(&mut buffer).await.unwrap();
                assert_ne!(size, 0);
                request.extend_from_slice(&buffer[..size]);
                if request.windows(4).any(|window| window == b"\r\n\r\n") {
                    break;
                }
            }
            let request = String::from_utf8(request).unwrap().to_lowercase();
            assert!(request.starts_with(&format!("get {path} http/1.1")));
            assert!(request.contains(&format!("authorization: bearer {key}")));
            socket.write_all(format!("HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len()).as_bytes()).await.unwrap();
        }
    });
    let mut saved = runtime.current_runtime_config();
    saved.providers.insert(
        "MultimodelAPI".into(),
        serde_json::from_value(serde_json::json!({
            "base_url": "http://127.0.0.1:1/old", "api_key": "saved-key"
        }))
        .unwrap(),
    );
    runtime.publish_runtime_config(saved);
    runtime
        .model_catalog
        .merge_live(
            "MultimodelAPI",
            "http://127.0.0.1:1/old",
            vec![crate::infra::providers::model_catalog::DiscoveredModel::new("old-qwen")],
        )
        .unwrap();
    let command = |payload| {
        AppCommand::new(
            crate::interface::new_protocol_id("cmd"),
            "test.model-catalog",
            "runtime.elaina",
            CommandKind::SettingsWrite,
        )
        .with_payload(payload)
    };
    let entry = runtime
        .handle_command(command(serde_json::json!({
            "action": "refresh_provider_models", "provider": "MultimodelAPI",
            "provider_config": {"base_url": format!("{endpoint}/draft/"), "api_key": "draft-key"}
        })))
        .await
        .unwrap()
        .payload;
    assert_eq!(entry["status"], "ok");
    assert_eq!(entry["models"][0]["id"], "new-model");
    assert_eq!(entry["models"].as_array().unwrap().len(), 1);
    assert_eq!(
        runtime.current_runtime_config().providers["MultimodelAPI"].api_key,
        "saved-key",
        "preview must not save the form"
    );
    let path = root.join("Data/Runtime/model_catalog.json");
    let reopened = ModelCatalogStore::open(&path).unwrap();
    assert_eq!(
        reopened.provider("MultimodelAPI").unwrap().models[0].id,
        "new-model"
    );
    assert!(!std::fs::read_to_string(&path)
        .unwrap()
        .contains("draft-key"));
    let failed = runtime
        .handle_command(command(serde_json::json!({
            "action": "refresh_provider_models", "provider": "MultimodelAPI",
            "provider_config": {"base_url": format!("{endpoint}/draft"), "api_key": "wrong-key"}
        })))
        .await
        .unwrap()
        .payload;
    assert_eq!(failed["status"], "error");
    assert_eq!(failed["models"].as_array().unwrap().len(), 0);
    assert!(failed["last_error"].as_str().unwrap().contains("401"));
    let batch = runtime.handle_command(command(serde_json::json!({
        "action": "refresh_all_provider_models",
        "providers": {"NewUnsavedProvider": {"base_url": format!("{endpoint}/batch"), "api_key": "batch-key"}}
    }))).await.unwrap().payload;
    assert_eq!(
        batch["providers"]["NewUnsavedProvider"]["models"][0]["id"],
        "batch-model"
    );
    server.await.unwrap();
}
