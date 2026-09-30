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

/// Both scenarios set the process-wide `ELAINA_ROOT`; run them one at a time.
static ROOT_ENV: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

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
    let _env = ROOT_ENV.lock().await;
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

#[tokio::test]
async fn offline_journeys_persist_until_read_and_audit_rows_are_not_memories() {
    use elaina_core::domain::life::state::{OfflineStory, OfflineTravelBridge, OfflineTravelScene};
    use elaina_core::infra::database::MemoryRepo;
    let _env = ROOT_ENV.lock().await;
    let root = std::env::temp_dir().join(new_protocol_id("handbook-journeys"));
    let _root_guard = RootGuard(std::env::var_os("ELAINA_ROOT"));
    std::env::set_var("ELAINA_ROOT", &root);
    let repo = Arc::new(PostgresMemoryRepository::new(Arc::new(
        elaina_core::infra::database::postgres::PostgresDatabase::isolated_from_env().unwrap(),
    )));
    repo.add_episodic_milestone("memory_maintenance", "一起看过港口的日落")
        .unwrap();
    repo.add_episodic_milestone("memory_maintenance", "一起看过港口的日落")
        .unwrap();
    repo.add_episodic_milestone("scheduler", "Scheduler queued startup self-check")
        .unwrap();
    repo.add_episodic_milestone("action_loop", "Action loop completed for task 'x': 3 steps")
        .unwrap();
    let activity = Arc::new(PostgresActivityRepository::new(repo.database().clone()));
    let (bus, _events) = elaina_core::interface::bus::EventBus::new(128);
    let runtime = elaina_core::runtime::AppRuntime::new_with_root(
        elaina_core::infra::loader::config::RuntimeConfig::default(),
        repo,
        bus,
        Arc::new(elaina_core::infra::vfs::VfsMount::new()),
        &root,
        activity,
    );
    runtime.set_active_character_id("elaina");
    let resumed_at = chrono::Utc::now();
    let mut historical = elaina_core::domain::life::state::LifeState::default();
    historical.last_tick_at = resumed_at; historical.energy.level = 0.2;
    historical.emotion.valence = 0.8; historical.emotion.arousal = 0.8;
    let endpoint = elaina_core::domain::life::presentation::HistoricalLifeState::from_state(&historical);
    runtime.lumos.write().unwrap().state.offline_travel_bridge = Some(OfflineTravelBridge {
        last_observed_at: resumed_at - chrono::Duration::hours(9),
        resumed_at,
        scene: OfflineTravelScene::EveningStop,
        friend_thread: None,
        story: Some(OfflineStory {
            premise: "在河边小镇歇脚".into(),
            beats: vec!["买了一袋刚出炉的面包".into(), "在旅店写旅行笔记".into()],
            lingering_thought: "明天想去看看钟楼".into(),
            based_on_chat_at: None,
        }),
        endpoint: Some(endpoint.clone()),
        activity_timeline: None,
    });
    let command = |kind: CommandKind, payload: Value| {
        AppCommand::new(
            new_protocol_id("cmd_test"),
            "ui.frontend",
            "runtime.elaina",
            kind,
        )
        .with_payload(payload)
    };

    assert!(runtime.archive_offline_journey());
    assert!(
        !runtime.archive_offline_journey(),
        "archiving must be idempotent"
    );

    // The live bridge is replaced by the next resume; the page must survive.
    runtime.lumos.write().unwrap().state.offline_travel_bridge = None;
    runtime.lumos.write().unwrap().state.energy.level = 0.95;
    let energy_before_read = runtime.lumos.read().unwrap().state.energy.level;
    let inbox = runtime
        .dispatch(command(
            CommandKind::SettingsRead,
            json!({"scope":"lumos_journey_inbox"}),
        ))
        .await
        .unwrap();
    assert!(inbox.ok, "{:?}", inbox.error);
    let unread = inbox.payload["unread"].as_array().unwrap();
    assert_eq!(unread.len(), 1);
    assert_eq!(unread[0]["scene_label"], "傍晚歇脚");
    assert_eq!(unread[0]["beats"].as_array().unwrap().len(), 2);
    assert_eq!(unread[0]["endpoint"]["energy_basis_points"], 2000);
    assert_eq!(unread[0]["endpoint"]["mood"], "Excited");
    assert_eq!(runtime.lumos.read().unwrap().state.energy.level, energy_before_read);
    let journey_id = unread[0]["id"].as_str().unwrap().to_string();

    let snapshot = runtime
        .dispatch(command(
            CommandKind::SettingsRead,
            json!({"scope":"lumos_handbook"}),
        ))
        .await
        .unwrap();
    assert!(snapshot.ok, "{:?}", snapshot.error);
    assert_eq!(
        snapshot.payload["document"]["journeys"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
    let bodies: Vec<&str> = snapshot.payload["sources"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|source| source["label"] == "Memora · 经历")
        .map(|source| source["body"].as_str().unwrap())
        .collect();
    assert_eq!(
        bodies,
        ["一起看过港口的日落"],
        "audit rows or duplicates leaked"
    );

    let mut remote = command(
        CommandKind::SettingsWrite,
        json!({"action":"mark_journey_read","character_id":"elaina","journey_id":journey_id}),
    );
    remote.source = "mobile.social.fixture".into();
    let denied = runtime.dispatch(remote).await;
    assert!(denied.is_err() || !denied.unwrap().ok);

    let read = runtime
        .dispatch(command(
            CommandKind::SettingsWrite,
            json!({"action":"mark_journey_read","character_id":"elaina","journey_id":journey_id}),
        ))
        .await
        .unwrap();
    assert!(read.ok, "{:?}", read.error);
    assert!(read.payload["unread"].as_array().unwrap().is_empty());
    assert_eq!(runtime.lumos.read().unwrap().state.energy.level, energy_before_read);
    assert_eq!(read.payload["total"], 1);

    drop(runtime);
    let persisted = elaina_core::infra::database::handbook::HandbookStore::new(&root)
        .read("elaina")
        .unwrap();
    assert_eq!(persisted.journeys.len(), 1);
    assert!(persisted.journeys[0].read_at.is_some());
    std::fs::remove_dir_all(root).unwrap();
}
