use super::*;

#[tokio::test]
async fn tts_export_protocol_reports_idle_and_rejects_invalid_or_remote_mutations() {
    let (runtime, _rx) = test_runtime();
    let read = AppCommand::new(
        "export-read",
        "ui.frontend",
        "runtime.elaina",
        CommandKind::SettingsRead,
    )
    .with_payload(serde_json::json!({"scope":"tts_export"}));
    assert!(runtime.handle_settings_read(&read).unwrap().is_null());
    for source in [
        "plugin.fixture",
        "agent.fixture",
        "mobile.fixture",
        "social.fixture",
    ] {
        let command = AppCommand::new(
            "export-denied",
            source,
            "runtime.elaina",
            CommandKind::SettingsWrite,
        )
        .with_payload(serde_json::json!({"action":"start_tts_export","model":"Elaina/fixture"}));
        assert!(runtime.handle_settings_write(&command).await.is_err());
    }
    for payload in [
        serde_json::json!({"action":"start_tts_export","model":"../escape"}),
        serde_json::json!({"action":"cancel_tts_export","job_id":"missing-job"}),
    ] {
        let command = AppCommand::new(
            "export-invalid",
            "ui.frontend",
            "runtime.elaina",
            CommandKind::SettingsWrite,
        )
        .with_payload(payload);
        assert!(runtime.handle_settings_write(&command).await.is_err());
    }
    assert!(runtime.handle_settings_read(&read).unwrap().is_null());
}
