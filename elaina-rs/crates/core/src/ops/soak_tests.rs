#[cfg(test)]
mod soak_tests {
    use std::sync::Arc;

    use crate::infra::audio::wav::looks_like_audio;
    use crate::infra::database::postgres_activity::PostgresActivityRepository;
    use crate::infra::database::postgres_memory::PostgresMemoryRepository;
    use crate::infra::loader::bootstrap::bootstrap;
    use crate::infra::loader::config::RuntimeConfig;
    use crate::infra::providers::local_tts::style_bert::synthesize_style_bert;
    use crate::infra::vfs::VfsMount;
    use crate::interface::bus::EventBus;
    use crate::interface::command::{AppCommand, CommandHandler, CommandKind};
    use crate::interface::new_protocol_id;
    use crate::runtime::AppRuntime;

    #[tokio::test]
    #[ignore]
    async fn soak_tts_style_bert_synthesis() {
        let (event_bus, _rx) = EventBus::new(128);
        let ctx = bootstrap(event_bus).await.unwrap();

        for i in 0..10 {
            let command = AppCommand::new(
                &new_protocol_id("cmd_soak_tts"),
                "ui.frontend",
                "capability.speech_synthesis",
                CommandKind::SpeechSynthesize,
            )
            .with_payload(serde_json::json!({
                "text": format!("テスト文章番号{}。これはソークテストです。", i),
                "mood": "Normal",
                "session_id": "default",
                "surface_mode": "companion",
                "standalone": true,
            }));

            let result = ctx.runtime.dispatch(command).await;
            assert!(
                result.is_ok(),
                "TTS synthesis iteration {} failed: {:?}",
                i,
                result.err()
            );
            let cmd_result = result.unwrap();
            assert!(
                cmd_result.ok,
                "TTS synthesis iteration {} returned error: {:?}",
                i, cmd_result.error
            );
            tokio::time::sleep(std::time::Duration::from_millis(500)).await;
        }
    }

    #[tokio::test]
    #[ignore]
    async fn soak_tts_style_bert_happy_falls_back_to_neutral() {
        let connection =
            crate::infra::providers::local_tts::service::service_spec("style-bert-vits2-jpextra")
                .unwrap()
                .connection()
                .unwrap();
        let audio = synthesize_style_bert(
            &connection,
            crate::interface::provider::TtsSynthesisContext {
                text: "これはハッピーな音声合成のフォールバック確認です。",
                mood: "Happy",
                language: "ja",
                provider_id: "style-bert-vits2-jpextra",
                model_identity: "default",
                ref_audio_path: std::path::Path::new(""),
                voice_descriptor: None,
                cancellation_flag: None,
                speed: None,
                style_weight: None,
                style_bert_tuning: None,
            },
        )
        .await
        .expect("Style-Bert Happy fallback should synthesize through Neutral");

        assert!(looks_like_audio(&audio, "wav"));
    }

    #[tokio::test]
    #[ignore]
    async fn soak_tts_service_lifecycle() {
        let (event_bus, _rx) = EventBus::new(128);
        let ctx = bootstrap(event_bus).await.unwrap();

        for i in 0..3 {
            let start = AppCommand::new(
                &new_protocol_id("cmd_soak_start"),
                "ui.frontend",
                "service.tts",
                CommandKind::SpeechServiceStartAll,
            );
            let start_result = ctx.runtime.dispatch(start).await;
            assert!(start_result.is_ok(), "TTS start iteration {} failed", i);

            tokio::time::sleep(std::time::Duration::from_secs(5)).await;

            let stop = AppCommand::new(
                &new_protocol_id("cmd_soak_stop"),
                "ui.frontend",
                "service.tts",
                CommandKind::SpeechServiceStop,
            )
            .with_payload(serde_json::json!({
                "service": "style_bert_vits2"
            }));
            let stop_result = ctx.runtime.dispatch(stop).await;
            assert!(stop_result.is_ok(), "TTS stop iteration {} failed", i);

            tokio::time::sleep(std::time::Duration::from_secs(2)).await;
        }
    }

    #[tokio::test]
    #[ignore]
    async fn soak_camera_capture_frames() {
        let (event_bus, _rx) = EventBus::new(128);
        let ctx = bootstrap(event_bus).await.unwrap();

        for i in 0..20 {
            let command = AppCommand::new(
                &new_protocol_id("cmd_soak_cam"),
                "ui.frontend",
                "capability.camera_capture",
                CommandKind::CameraCapture,
            )
            .with_payload(serde_json::json!({
                "data_url": "data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg==",
                "filename": format!("soak_frame_{}.png", i),
            }));

            let result = ctx.runtime.dispatch(command).await;
            assert!(
                result.is_ok(),
                "Camera capture iteration {} failed: {:?}",
                i,
                result.err()
            );
            tokio::time::sleep(std::time::Duration::from_millis(200)).await;
        }
    }

    #[tokio::test]
    #[ignore]
    async fn soak_desktop_capture() {
        let (event_bus, _rx) = EventBus::new(128);
        let ctx = bootstrap(event_bus).await.unwrap();

        for i in 0..5 {
            let command = AppCommand::new(
                &new_protocol_id("cmd_soak_desktop"),
                "ui.frontend",
                "capability.desktop_capture",
                CommandKind::DesktopCapture,
            );

            let result = ctx.runtime.dispatch(command).await;
            assert!(
                result.is_ok(),
                "Desktop capture iteration {} failed: {:?}",
                i,
                result.err()
            );
            tokio::time::sleep(std::time::Duration::from_secs(1)).await;
        }
    }

    #[tokio::test]
    #[ignore]
    async fn soak_dialogue_roundtrip_with_memory() {
        let (event_bus, _rx) = EventBus::new(128);
        let ctx = bootstrap(event_bus).await.unwrap();

        let prompts = [
            "你好，今天天气怎么样？",
            "给我讲一个关于旅行的故事",
            "你觉得什么是自由？",
            "你最喜欢吃什么？",
            "描述一下你今天的穿着",
        ];

        for (i, prompt) in prompts.iter().enumerate() {
            let command = AppCommand::new(
                &new_protocol_id("cmd_soak_dialogue"),
                "ui.frontend",
                "engine.dialogue",
                CommandKind::DialogueSendText,
            )
            .with_correlation(new_protocol_id("turn_soak"))
            .with_payload(serde_json::json!({
                "text": prompt,
            }));

            let result = ctx.runtime.dispatch(command).await;
            assert!(
                result.is_ok(),
                "Dialogue iteration {} failed: {:?}",
                i,
                result.err()
            );

            tokio::time::sleep(std::time::Duration::from_secs(3)).await;
        }

        let profile_cmd = AppCommand::new(
            &new_protocol_id("cmd_soak_profile"),
            "ui.frontend",
            "runtime.elaina",
            CommandKind::SettingsRead,
        )
        .with_payload(serde_json::json!({ "scope": "memory_profile" }));
        let profile = ctx.runtime.handle_command(profile_cmd).await.unwrap();
        assert!(profile.payload["layers"].as_array().unwrap().len() >= 6);
    }

    #[tokio::test]
    async fn soak_scheduler_tick_cycle() {
        let (event_bus, _rx) = EventBus::new(128);
        let test_root = std::env::temp_dir().join(format!(
            "elaina_scheduler_soak_{}",
            crate::interface::new_protocol_id("root")
        ));
        let repo = Arc::new(PostgresMemoryRepository::new_for_tests().unwrap());
        let activity_store = Arc::new(PostgresActivityRepository::new(repo.database().clone()));
        let runtime = AppRuntime::new_with_root(
            RuntimeConfig::default(),
            repo,
            event_bus,
            Arc::new(VfsMount::new()),
            &test_root,
            activity_store,
        );

        let tasks_before = runtime.tasks.list().len();
        let plans_before = runtime.action_plans.list().len();

        for i in 0..5 {
            let result = runtime
                .tick_scheduler_from_system("interval", Some(10))
                .await;
            assert!(
                result.is_ok(),
                "Scheduler tick {} failed: {:?}",
                i,
                result.err()
            );
            tokio::time::sleep(std::time::Duration::from_secs(1)).await;
        }

        assert_eq!(
            runtime.tasks.list().len(),
            tasks_before,
            "scheduler created an interval task before it was due"
        );
        assert_eq!(
            runtime.action_plans.list().len(),
            plans_before,
            "scheduler created an interval action plan before it was due"
        );

        let _ = std::fs::remove_dir_all(test_root);
    }

    #[tokio::test]
    async fn soak_readiness_gate_stability() {
        let (event_bus, _rx) = EventBus::new(128);
        let ctx = bootstrap(event_bus).await.unwrap();

        let tasks_before = ctx.runtime.tasks.list().len();
        let plans_before = ctx.runtime.action_plans.list().len();

        for i in 0..50 {
            let command = AppCommand::new(
                &new_protocol_id("cmd_soak_readiness"),
                "ui.frontend",
                "runtime.elaina",
                CommandKind::SettingsRead,
            )
            .with_payload(serde_json::json!({ "scope": "readiness_gate" }));

            let result = ctx.runtime.handle_command(command).await;
            assert!(result.is_ok(), "Readiness gate check {} failed", i);
            let payload = result.unwrap().payload;
            assert_eq!(
                payload["ready"], true,
                "Readiness gate failed at iteration {}",
                i
            );
            assert_eq!(payload["version"], "object-architecture-v5.8.0");
        }

        assert_eq!(
            ctx.runtime.tasks.list().len(),
            tasks_before,
            "readiness gate stability leaked tasks"
        );
        assert_eq!(
            ctx.runtime.action_plans.list().len(),
            plans_before,
            "readiness gate stability leaked action plans"
        );
    }

    #[tokio::test]
    #[ignore]
    async fn soak_live_provider_api() {
        let (event_bus, _rx) = EventBus::new(128);
        let ctx = bootstrap(event_bus).await.unwrap();

        let command = AppCommand::new(
            &new_protocol_id("cmd_soak_provider"),
            "ui.frontend",
            "engine.dialogue",
            CommandKind::DialogueSendText,
        )
        .with_correlation(new_protocol_id("turn_live"))
        .with_payload(serde_json::json!({
            "text": "你好，请简短回答：1+1等于几？",
        }));

        let result = ctx.runtime.dispatch(command).await;
        assert!(
            result.is_ok(),
            "Live provider call failed: {:?}",
            result.err()
        );
        let cmd_result = result.unwrap();
        assert!(
            cmd_result.ok,
            "Live provider returned error: {:?}",
            cmd_result.error
        );
    }
}
