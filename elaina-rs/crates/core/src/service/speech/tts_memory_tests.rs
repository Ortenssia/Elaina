//! Silent behavioral coverage using offline cache entries and disposable
//! supervised processes. No database, voice server, user config, or playback.
use super::*;
use crate::infra::supervisor::{ExternalProcessSupervisor, ExternalServiceManifest, RestartPolicy};
use crate::interface::bus::EventBus;
use futures::FutureExt;
use std::collections::HashMap;
use std::sync::RwLock;

const TEXT: &str = "これはキャッシュの確認です。";

#[tokio::test]
async fn voice_runtime_mode_rejects_invalid_command_payload() {
    let fixture = Fixture::new();
    let kind: CommandKind = serde_json::from_str("\"speech_runtime_mode_set\"").unwrap();
    assert_eq!(kind, CommandKind::SpeechRuntimeModeSet);
    for mode in [json!("fast"), Value::Null, json!({"command": "ignored"})] {
        let command = AppCommand::new("mode-test", "test", "service.tts", kind.clone())
            .with_payload(json!({"mode": mode}));
        assert!(matches!(
            fixture.service.handle_command(command).await,
            Err(crate::AppError::Parse(_))
        ));
    }
}

/// Uses a disposable prepared-engine root, never the user's mode file or service.
#[tokio::test]
#[ignore = "Requires ELAINA_ROOT pointing to a prepared mode-settings-fixture"]
async fn voice_runtime_mode_command_fixture() {
    let root = crate::infra::loader::paths::get_project_root();
    assert!(
        root.join("mode-settings-fixture").is_file(),
        "Refuse to change a non-fixture engine"
    );
    let fixture = Fixture::new();
    let read = || {
        AppCommand::new(
            "read-mode",
            "test",
            "service.tts",
            CommandKind::SpeechRuntimeModeRead,
        )
    };
    let status = fixture
        .service
        .handle_command(read())
        .await
        .unwrap()
        .payload;
    assert_eq!(status["available"], true);
    assert_eq!(status["policy"]["performance_available"], true);
    // Fixture has no managed process; an externally online engine is never restartable.
    assert_eq!(status["restart_available"], false);
    for mode in ["performance", "balanced"] {
        let command = AppCommand::new(
            "save-mode",
            "test",
            "service.tts",
            CommandKind::SpeechRuntimeModeSet,
        )
        .with_payload(json!({"mode": mode}));
        let saved = fixture
            .service
            .handle_command(command)
            .await
            .unwrap()
            .payload;
        assert_eq!(saved["policy"]["saved_mode"], mode);
        assert_eq!(saved["policy"]["effective_mode"], mode);
        let refreshed = fixture
            .service
            .handle_command(read())
            .await
            .unwrap()
            .payload;
        assert_eq!(refreshed["policy"]["saved_mode"], mode);
        let settings: Value = serde_json::from_slice(
            &std::fs::read(
                root.join("Voice/Engines/Style-Bert-VITS2/onnx-runtime/runtime-settings.json"),
            )
            .unwrap(),
        )
        .unwrap();
        assert_eq!(settings["fixture"], "preserved");
    }
}

struct Fixture {
    root: PathBuf,
    service: TtsService,
}

fn wav() -> Vec<u8> {
    let mut bytes = Vec::new();
    bytes.extend_from_slice(b"RIFF");
    bytes.extend_from_slice(&3236u32.to_le_bytes());
    bytes.extend_from_slice(b"WAVEfmt ");
    bytes.extend_from_slice(&16u32.to_le_bytes());
    bytes.extend_from_slice(&1u16.to_le_bytes());
    bytes.extend_from_slice(&1u16.to_le_bytes());
    bytes.extend_from_slice(&16000u32.to_le_bytes());
    bytes.extend_from_slice(&32000u32.to_le_bytes());
    bytes.extend_from_slice(&2u16.to_le_bytes());
    bytes.extend_from_slice(&16u16.to_le_bytes());
    bytes.extend_from_slice(b"data");
    bytes.extend_from_slice(&3200u32.to_le_bytes());
    bytes.resize(3244, 0);
    bytes
}

impl Fixture {
    fn new() -> Self {
        static NEXT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        let root = std::env::temp_dir().join(format!(
            "elaina_tts_memory_{}_{}_{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos(),
            NEXT.fetch_add(1, Ordering::Relaxed),
        ));
        std::fs::create_dir_all(&root).unwrap();
        let reference = root.join("reference.wav");
        std::fs::write(&reference, wav()).unwrap();
        let (bus, _rx) = EventBus::new(32);
        let mut config = RuntimeConfig::default();
        config.companion.skin.clear();
        config.companion.tts_cross_engine_fallback = false;
        config.companion.tts_idle_unload_minutes = 10;
        config.companion.tts_speech_language = "ja".into();
        config.tts_primary.provider = TTS_SERVICES[0].id.into();
        config.tts_primary.model = "fixture".into();
        let mut service = TtsService::new(
            Arc::new(RwLock::new(config)),
            Arc::new(String::new),
            Arc::new(String::new),
            Arc::new(ObjectRegistry::new()),
            Arc::new(ExternalProcessSupervisor::new(bus.clone())),
            bus.clone(),
        );
        // Discard discovered real manifests. Missing/corrupt cache tests must
        // never launch a model or call a real provider on this machine.
        service.supervisor = Arc::new(ExternalProcessSupervisor::new(bus));
        service.cache_dir = root.clone();
        service.synthesis_log_dir = root.clone();
        service.voice_desc = Some(VoiceDescriptor {
            ref_audio_map: HashMap::from([("Normal".into(), reference)]),
            ..VoiceDescriptor::default()
        });
        Self { root, service }
    }

    fn cached_path(&self, provider: &str) -> PathBuf {
        self.cached_path_with_speed(provider, 1.0)
    }

    fn cached_path_with_speed(&self, provider: &str, speed: f64) -> PathBuf {
        // Fixture for the existing on-disk cache identity, not a new cache
        // format. Calling the real synthesize entry point verifies ordering.
        let seed = format!(
            "{provider}|fixture|ja|{TEXT}|Normal|{}|{speed:.4}|1.20|0.20|0.60|0.80",
            self.root.join("reference.wav").display(),
        );
        let seed = if provider == "style-bert-vits2-jpextra" {
            format!("sbv-natural-timing-v4|{seed}")
        } else {
            format!("spoken-text-lines-v2|{seed}")
        };
        self.root
            .join(format!("elaina_rs_{:016x}.wav", fnv1a_64(seed.as_bytes())))
    }

    fn register_child(&self, provider: &str) {
        self.service
            .supervisor
            .register(ExternalServiceManifest {
                id: provider.into(),
                kind: "test".into(),
                label: "Disposable TTS lifecycle fixture".into(),
                command: std::env::current_exe()
                    .unwrap()
                    .to_string_lossy()
                    .into_owned(),
                args: vec![
                    "--exact".into(),
                    "service::speech::tts::memory_tests::supervised_fixture_process".into(),
                    "--ignored".into(),
                    "--nocapture".into(),
                ],
                cwd: self.root.clone(),
                env: HashMap::from([(
                    "ELAINA_TTS_FIXTURE_MARKER".into(),
                    self.root
                        .join(format!("{provider}.ready"))
                        .to_string_lossy()
                        .into_owned(),
                )]),
                health_check_url: None,
                expected_port: None,
                restart: RestartPolicy::Never,
                log_path: Some(self.root.join(format!("{provider}.log"))),
            })
            .unwrap();
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

#[tokio::test]
async fn opening_cache_lookup_is_bounded_and_never_starts_inference() {
    let fixture = Fixture::new();
    let lookup = |payload| {
        AppCommand::new(
            "opening-cache",
            "test",
            "service.tts",
            CommandKind::SpeechSynthesize,
        )
        .with_payload(payload)
    };
    for spec in TTS_SERVICES {
        let payload = json!({ "candidates": [{ "text": TEXT, "mood": "Normal" }],
            "cache_only": true, "language": "ja", "provider": spec.id });
        assert_eq!(
            fixture
                .service
                .handle_command(lookup(payload.clone()))
                .await
                .unwrap()
                .payload["cached"],
            json!([])
        );
        let path = fixture.cached_path(spec.id);
        std::fs::write(&path, wav()).unwrap();
        let hit = fixture
            .service
            .handle_command(lookup(payload.clone()))
            .await
            .unwrap();
        assert_eq!(hit.payload["cached"][0]["index"], 0);
        assert_eq!(
            PathBuf::from(hit.payload["cached"][0]["wav_path"].as_str().unwrap()),
            path
        );
        let mut different = payload.clone();
        different["model"] = json!("new-model");
        assert_eq!(
            fixture
                .service
                .handle_command(lookup(different))
                .await
                .unwrap()
                .payload["cached"],
            json!([])
        );
        std::fs::write(&path, b"corrupt").unwrap();
        assert_eq!(
            fixture
                .service
                .handle_command(lookup(payload))
                .await
                .unwrap()
                .payload["cached"],
            json!([])
        );
        std::fs::remove_file(path).unwrap();
    }
    for payload in [
        json!({"candidates": [], "cache_only": true}),
        json!({"candidates": vec![json!({"text": TEXT, "mood": "Normal"}); 31], "cache_only": true}),
        json!({"candidates": [{"text": TEXT, "mood": "Normal"}]}),
        json!({"candidates": [{"text": 42, "mood": "Normal"}], "cache_only": true}),
    ] {
        assert!(matches!(
            fixture.service.handle_command(lookup(payload)).await,
            Err(crate::AppError::Parse(_))
        ));
    }
    assert!(fixture.service.supervisor.list_statuses().is_empty());
    assert!(
        !fixture.root.join("tts_synthesis.log").exists(),
        "read-only probes should not flood synthesis logs"
    );
}

#[tokio::test]
async fn speech_command_finishes_with_cached_audio_and_segment_parameters() {
    let fixture = Fixture::new();
    for spec in TTS_SERVICES {
        for speed in [0.85, 1.15] {
            let path = fixture.cached_path_with_speed(spec.id, speed);
            std::fs::write(&path, wav()).unwrap();
            // The explicit request language must override the configured value.
            fixture
                .service
                .config
                .write()
                .unwrap()
                .companion
                .tts_speech_language = "en".into();
            let command = AppCommand::new(
                "cmd_diary_tts_fixture",
                "runtime.elaina",
                "service.tts",
                CommandKind::SpeechSynthesize,
            )
            .with_payload(json!({
                "text": TEXT, "mood": "Normal", "language": "ja", "speed": speed,
                "provider": spec.id,
            }));
            let result = fixture.service.handle_command(command).await.unwrap();
            assert!(result.ok);
            assert_eq!(result.status, crate::interface::OperationStatus::Finished);
            assert_eq!(
                PathBuf::from(result.payload["wav_path"].as_str().unwrap()),
                path
            );
            assert!(fixture.service.supervisor.list_statuses().is_empty());
        }
    }
}

#[tokio::test]
async fn speech_command_rejects_invalid_speed_and_disabled_service() {
    let fixture = Fixture::new();
    for speed in [json!(0), json!(2.1), json!("fast"), Value::Null] {
        let command = AppCommand::new(
            "cmd_diary_invalid_speed",
            "runtime.elaina",
            "service.tts",
            CommandKind::SpeechSynthesize,
        )
        .with_payload(json!({"text": TEXT, "speed": speed}));
        let error = fixture.service.handle_command(command).await.unwrap_err();
        assert!(error.to_string().contains("TTS speed must be"));
    }
    fixture.service.set_enabled(false);
    let command = AppCommand::new(
        "cmd_diary_disabled",
        "runtime.elaina",
        "service.tts",
        CommandKind::SpeechSynthesize,
    )
    .with_payload(json!({"text": TEXT}));
    assert!(fixture.service.handle_command(command).await.is_err());
    assert!(fixture.service.supervisor.list_statuses().is_empty());
}

#[tokio::test]
async fn corrupt_missing_or_different_model_cache_requires_inference() {
    let fixture = Fixture::new();
    for spec in TTS_SERVICES {
        let path = fixture.cached_path(spec.id);
        for bytes in [vec![b'x'; 4096], wav()[..2048].to_vec()] {
            std::fs::write(&path, bytes).unwrap();
            let result = fixture
                .service
                .synthesize(TEXT, "Normal", Some(json!({"provider": spec.id})), None)
                .await;
            assert!(
                result.is_err(),
                "invalid cache was returned without inference"
            );
        }
        std::fs::write(&path, wav()).unwrap();
        assert!(fixture
            .service
            .synthesize(
                TEXT,
                "Normal",
                Some(json!({
                    "provider": spec.id, "model": "different-model",
                })),
                None
            )
            .await
            .is_err());
        std::fs::remove_file(&path).unwrap();
        assert!(fixture
            .service
            .synthesize(TEXT, "Normal", Some(json!({"provider": spec.id})), None)
            .await
            .is_err());
    }
}

#[test]
#[ignore = "invoked only as a disposable child by the lifecycle smoke"]
fn supervised_fixture_process() {
    let marker = std::env::var_os("ELAINA_TTS_FIXTURE_MARKER").expect("fixture marker required");
    std::fs::write(marker, b"ready").unwrap();
    std::thread::sleep(Duration::from_secs(60));
}

#[tokio::test]
async fn reaper_stops_only_the_idle_supervised_process() {
    let fixture = Fixture::new();
    let a = TTS_SERVICES[0].id;
    let b = TTS_SERVICES[1].id;
    let outcome = std::panic::AssertUnwindSafe(async {
        for spec in TTS_SERVICES {
            fixture.register_child(spec.id);
            fixture.service.supervisor.start(spec.id).await.unwrap();
        }
        for spec in TTS_SERVICES {
            let marker = fixture.root.join(format!("{}.ready", spec.id));
            tokio::time::timeout(Duration::from_secs(10), async {
                while !marker.exists() {
                    tokio::time::sleep(Duration::from_millis(20)).await;
                }
            })
            .await
            .expect("fixture child did not start");
        }
        let a_pid = fixture.service.supervisor.status(a).unwrap().pid;
        let b_pid = fixture.service.supervisor.status(b).unwrap().pid;
        let session = fixture.service.usage.gate.clone().read_owned().await;
        let active = fixture.service.usage.acquire_provider(a).await.unwrap();
        for spec in TTS_SERVICES {
            fixture
                .service
                .usage
                .age_provider(spec.id, Duration::from_secs(601));
        }
        fixture
            .service
            .config
            .write()
            .unwrap()
            .companion
            .tts_idle_unload_minutes = 0;
        fixture.service.unload_idle_managed_services().await;
        assert_eq!(fixture.service.supervisor.status(b).unwrap().pid, b_pid);
        fixture
            .service
            .config
            .write()
            .unwrap()
            .companion
            .tts_idle_unload_minutes = 10;
        fixture.service.unload_idle_managed_services().await;
        let a_after = fixture.service.supervisor.status(a).unwrap().pid;
        let b_after = fixture.service.supervisor.status(b).unwrap().pid;
        drop(active);
        drop(session);
        fixture.service.unload_idle_managed_services().await;
        let a_after_completion = fixture.service.supervisor.status(a).unwrap().pid;
        fixture
            .service
            .usage
            .age_provider(a, Duration::from_secs(601));
        fixture.service.unload_idle_managed_services().await;
        let a_after_expiry = fixture.service.supervisor.status(a).unwrap().pid;
        (
            a_pid,
            b_pid,
            a_after,
            b_after,
            a_after_completion,
            a_after_expiry,
        )
    })
    .catch_unwind()
    .await;
    fixture.service.supervisor.stop_all().await;
    let outcome = outcome.unwrap_or_else(|error| std::panic::resume_unwind(error));
    let (a_pid, b_pid, a_after, b_after, a_after_completion, a_after_expiry) = outcome;
    assert!(a_pid.is_some() && b_pid.is_some());
    assert_eq!(a_after, a_pid, "active provider was stopped");
    assert_eq!(
        b_after, None,
        "idle provider was kept alive by the active provider"
    );
    assert_eq!(
        a_after_completion, a_pid,
        "completion must start a fresh quiet window"
    );
    assert_eq!(a_after_expiry, None);
    println!("tts_memory_smoke active_pid={a_pid:?} idle_pid={b_pid:?} idle_stopped=true active_preserved=true final_stopped=true");
}

#[tokio::test]
async fn readiness_probe_cannot_pass_using_a_cached_waveform() {
    let fixture = Fixture::new();
    let provider = fixture
        .service
        .config
        .read()
        .unwrap()
        .tts_primary
        .provider
        .clone();
    let path = fixture.cached_path(&provider);
    std::fs::write(&path, wav()).unwrap();
    assert_eq!(
        fixture
            .service
            .synthesize(TEXT, "Normal", None, None)
            .await
            .unwrap(),
        path.to_string_lossy()
    );
    // No provider or supervised service is registered. Ordinary cached playback
    // succeeds, but readiness must attempt the primary model and report failure.
    fixture
        .service
        .config
        .write()
        .unwrap()
        .companion
        .tts_cross_engine_fallback = true;
    assert!(fixture
        .service
        .synthesize_inner(TEXT, "Normal", None, None, true)
        .await
        .is_err());
    assert_eq!(std::fs::read(path).unwrap(), wav());
}

#[tokio::test]
async fn readiness_command_rejects_a_different_model_without_starting_it() {
    let fixture = Fixture::new();
    let provider = fixture
        .service
        .config
        .read()
        .unwrap()
        .tts_primary
        .provider
        .clone();
    let command = AppCommand::new(
        "readiness-route",
        "test",
        "service.tts",
        CommandKind::SpeechServiceStart,
    )
    .with_payload(json!({"service":provider,"model":"different-model","verify_ready":true}));
    let error = fixture.service.handle_command(command).await.unwrap_err();
    assert!(error.to_string().contains("Selected voice route changed"));
}
