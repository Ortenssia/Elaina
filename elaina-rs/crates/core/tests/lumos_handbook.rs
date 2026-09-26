use elaina_core::domain::handbook::DrawingStatus;
use elaina_core::infra::database::{
    postgres_activity::PostgresActivityRepository, postgres_memory::PostgresMemoryRepository,
};
use elaina_core::infra::loader::config::ProviderConfig;
use elaina_core::interface::{new_protocol_id, AppCommand, CommandKind};
use elaina_core::service::agent::image_generation::ImageGenerationCapability;
use serde_json::{json, Value};
use std::sync::{
    atomic::{AtomicUsize, Ordering},
    Arc,
};
use tokio::io::{AsyncReadExt, AsyncWriteExt};

struct RootGuard(Option<std::ffi::OsString>);
impl Drop for RootGuard {
    fn drop(&mut self) {
        if let Some(root) = &self.0 {
            std::env::set_var("ELAINA_ROOT", root);
        } else {
            std::env::remove_var("ELAINA_ROOT");
        }
    }
}

#[tokio::test]
async fn handbook_protocol_saves_rejects_remote_writes_and_deduplicates_jobs() {
    let root = std::env::temp_dir().join(new_protocol_id("handbook-protocol"));
    let _root_guard = RootGuard(std::env::var_os("ELAINA_ROOT"));
    std::env::set_var("ELAINA_ROOT", &root);
    let calls = Arc::new(AtomicUsize::new(0));
    let counter = calls.clone();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let server = tokio::spawn(async move {
        while let Ok((mut stream, _)) = listener.accept().await {
            let mut request = Vec::new();
            loop {
                let mut bytes = [0u8; 4096];
                let count = stream.read(&mut bytes).await.unwrap();
                assert!(count > 0);
                request.extend_from_slice(&bytes[..count]);
                if let Some(offset) = request.windows(4).position(|w| w == b"\r\n\r\n") {
                    let headers = String::from_utf8_lossy(&request[..offset]).to_lowercase();
                    let length: usize = headers
                        .lines()
                        .find_map(|line| line.strip_prefix("content-length:"))
                        .unwrap()
                        .trim()
                        .parse()
                        .unwrap();
                    if request.len() >= offset + 4 + length {
                        assert!(headers.starts_with("post /v1/images/generations "));
                        let payload: Value =
                            serde_json::from_slice(&request[offset + 4..offset + 4 + length])
                                .unwrap();
                        assert_eq!(payload["model"], "fixture");
                        assert_eq!(payload["prompt"], "a bookmark");
                        assert_eq!(payload["n"], 1);
                        break;
                    }
                }
            }
            counter.fetch_add(1, Ordering::SeqCst);
            let body = json!({"data":[{"b64_json":"iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mP8/x8AAwMCAO+a0R8AAAAASUVORK5CYII="}]}).to_string();
            let response = format!("HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nConnection: close\r\nContent-Length: {}\r\n\r\n{}", body.len(), body);
            stream.write_all(response.as_bytes()).await.unwrap();
        }
    });
    let repo = Arc::new(PostgresMemoryRepository::new(Arc::new(
        elaina_core::infra::database::postgres::PostgresDatabase::isolated_from_env().unwrap(),
    )));
    let activity = Arc::new(PostgresActivityRepository::new(repo.database().clone()));
    let (bus, mut events) = elaina_core::interface::bus::EventBus::new(128);
    let mut config = elaina_core::infra::loader::config::RuntimeConfig::default();
    config.image_primary.provider = "fixture".into();
    config.image_primary.model = "fixture".into();
    config.providers.insert(
        "fixture".into(),
        ProviderConfig {
            base_url: format!("http://{address}/v1"),
            api_key: String::new(),
            timeout_seconds: 5,
            model_parameters: Default::default(),
            api_type: Default::default(),
            max_tokens: 1024,
            temperature: 0.0,
        },
    );
    let runtime = elaina_core::runtime::AppRuntime::new_with_root(
        config,
        repo,
        bus,
        Arc::new(elaina_core::infra::vfs::VfsMount::new()),
        &root,
        activity,
    );
    runtime.set_active_character_id("elaina");
    let command = |payload: Value| {
        AppCommand::new(
            new_protocol_id("cmd_test"),
            "ui.frontend",
            "runtime.elaina",
            CommandKind::SettingsWrite,
        )
        .with_payload(payload)
    };
    let save = command(
        json!({"action":"save_handbook_entry","character_id":"elaina","revision":0,"entry":{
        "id":"","kind":"item","title":"书签","body":"银色书签","quantity":1}}),
    );
    let result = runtime.dispatch(save.clone()).await.unwrap();
    assert!(result.ok, "{:?}", result.error);
    let id = result.payload["document"]["entries"][0]["id"]
        .as_str()
        .unwrap();
    let mut remote = save.clone();
    remote.source = "mobile.social.fixture".into();
    let denied = runtime.dispatch(remote).await;
    assert!(denied.is_err() || !denied.unwrap().ok);
    runtime
        .registry
        .register_capability(Arc::new(ImageGenerationCapability::new(
            runtime.config.clone(),
            runtime.event_bus.clone(),
        )))
        .unwrap();
    let draw = command(
        json!({"action":"illustrate_handbook","character_id":"elaina","entry_id":id,"prompt":"a bookmark","request_id":"one"}),
    );
    assert!(runtime.dispatch(draw.clone()).await.unwrap().ok);
    assert!(runtime.dispatch(draw.clone()).await.unwrap().ok);
    let mut collision = draw.clone();
    collision.payload["prompt"] = json!("a different prompt");
    let denied = runtime.dispatch(collision).await;
    assert!(denied.is_err() || !denied.unwrap().ok);
    let mut parallel = draw.clone();
    parallel.payload["request_id"] = json!("another-request");
    let denied = runtime.dispatch(parallel).await;
    assert!(denied.is_err() || !denied.unwrap().ok);
    tokio::time::timeout(std::time::Duration::from_secs(5), async {
        loop {
            if runtime.handbook.read("elaina").unwrap().drawings[0].status
                == DrawingStatus::Finished
            {
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(10)).await;
        }
    })
    .await
    .unwrap();
    assert!(runtime.dispatch(draw).await.unwrap().ok);
    assert_eq!(calls.load(Ordering::SeqCst), 1);
    let mut event_count = 0;
    while events.try_recv().is_ok() {
        event_count += 1;
    }
    assert!(event_count >= 3);
    drop(runtime);
    let persisted = elaina_core::infra::database::handbook::HandbookStore::new(&root)
        .read("elaina")
        .unwrap();
    let drawing = persisted.drawings[0].drawing.as_ref().unwrap();
    assert_eq!(persisted.drawings[0].model, "fixture / fixture");
    assert!(std::fs::read(drawing["image_path"].as_str().unwrap())
        .unwrap()
        .starts_with(b"\x89PNG"));
    assert!(
        std::fs::read_to_string(drawing["record_path"].as_str().unwrap())
            .unwrap()
            .contains("a bookmark")
    );
    assert_eq!(persisted.drawings[0].entry_id, id);
    server.abort();
    std::fs::remove_dir_all(root).unwrap();
}
