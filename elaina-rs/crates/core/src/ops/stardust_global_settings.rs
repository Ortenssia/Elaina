//! Production-command acceptance for shared connections and platform defaults.
//! Only the caller's isolated configuration is edited, then restored.
use crate::infra::loader::config::{load_runtime_config, RuntimeConfig};
use crate::interface::command::{AppCommand, CommandKind, CommandResult};
use crate::runtime::AppRuntime;
use crate::{AppError, Result};
use serde_json::{json, Value};
use std::path::Path;

fn require(condition: bool, message: &str) -> Result<()> {
    if condition {
        Ok(())
    } else {
        Err(AppError::Other(format!(
            "Stardust global-settings fixture: {message}"
        )))
    }
}

async fn command(runtime: &AppRuntime, kind: CommandKind, payload: Value) -> Result<CommandResult> {
    runtime
        .dispatch(
            AppCommand::new(
                crate::interface::new_protocol_id("global-settings-smoke"),
                "ui.frontend",
                "runtime.elaina",
                kind,
            )
            .with_payload(payload),
        )
        .await
}

fn succeeded(result: CommandResult) -> Result<Value> {
    require(result.ok, &format!("command failed: {:?}", result.error))?;
    Ok(result.payload)
}

async fn write(runtime: &AppRuntime, payload: Value) -> Result<Value> {
    succeeded(command(runtime, CommandKind::SettingsWrite, payload).await?)
}

async fn read(runtime: &AppRuntime) -> Result<Value> {
    succeeded(
        command(
            runtime,
            CommandKind::SettingsRead,
            json!({"scope":"runtime_config"}),
        )
        .await?,
    )
}

fn domains_except(mut config: Value, fields: &[&str]) -> Value {
    for field in fields {
        config
            .as_object_mut()
            .expect("typed runtime config")
            .remove(*field);
    }
    config
}

async fn reject_without_write(
    runtime: &AppRuntime,
    setting_path: &Path,
    payload: Value,
) -> Result<()> {
    let bytes = std::fs::read(setting_path)?;
    let result = command(runtime, CommandKind::SettingsWrite, payload).await;
    require(
        result.map(|result| !result.ok).unwrap_or(true),
        "invalid or stale write succeeded",
    )?;
    require(
        std::fs::read(setting_path)? == bytes,
        "rejected write changed configuration bytes",
    )
}

async fn run_inner(runtime: &AppRuntime, root: &Path, baseline: &RuntimeConfig) -> Result<Value> {
    let setting_path = root.join("Config/setting.yaml");
    let initial = read(runtime).await?;
    let first = json!({
        "base_url":"https://first.invalid/v1", "api_key":"local-fixture-only",
        "timeout_seconds":7,"max_tokens":1024,"temperature":0.25,
        "model_parameters":{"manual-model":{"max_tokens":768,"timeout_seconds":9,"temperature":0.5}}
    });
    let added = write(
        runtime,
        json!({
            "action":"upsert_provider_config","provider_id":"global-first",
            "provider":first,"expected_provider":null
        }),
    )
    .await?;
    require(
        added["success"] == true && added["providers"]["global-first"].is_object(),
        "add result lacks fresh provider snapshot",
    )?;
    let expected_first = added["providers"]["global-first"].clone();
    let second = write(
        runtime,
        json!({
            "action":"upsert_provider_config","provider_id":"global-second",
            "provider":{"base_url":"https://second.invalid/v1"},"expected_provider":null
        }),
    )
    .await?;
    require(
        second["providers"]["global-first"] == expected_first,
        "second add lost first provider",
    )?;
    let second_snapshot = second["providers"]["global-second"].clone();
    let mut changed = expected_first.clone();
    changed["base_url"] = json!("https://updated.invalid/v1");
    changed["api_type"] = json!("anthropic");
    let updated = write(
        runtime,
        json!({
            "action":"upsert_provider_config","provider_id":"global-first",
            "provider":changed,"expected_provider":expected_first
        }),
    )
    .await?;
    require(
        updated["providers"]["global-second"] == second_snapshot,
        "update lost another provider",
    )?;
    let after_providers = read(runtime).await?;
    require(
        updated["providers"] == after_providers["providers"],
        "returned provider map is not authoritative",
    )?;
    require(
        domains_except(initial.clone(), &["providers"])
            == domains_except(after_providers.clone(), &["providers"]),
        "provider write changed unrelated resolved domains or routes",
    )?;
    for (id, provider) in initial["providers"]
        .as_object()
        .ok_or_else(|| AppError::Other("missing fixture providers".into()))?
    {
        require(
            after_providers["providers"][id] == *provider,
            "provider write changed an existing connection or model override",
        )?;
    }
    for invalid in [
        json!({"action":"upsert_provider_config","provider_id":"global-first","provider":changed,"expected_provider":expected_first}),
        json!({"action":"upsert_provider_config","provider_id":"global-first","provider":changed,"expected_provider":null}),
        json!({"action":"upsert_provider_config","provider_id":"missing-snapshot","provider":{}}),
        json!({"action":"upsert_provider_config","provider_id":"../escape","provider":{},"expected_provider":null}),
        json!({"action":"upsert_provider_config","provider_id":"invalid-budget","provider":{"max_tokens":0},"expected_provider":null}),
    ] {
        reject_without_write(runtime, &setting_path, invalid).await?;
    }
    // Seed inert chapter prompt/import choices, then emulate the global editor
    // editing defaults from its authoritative snapshot without replacing them.
    let mut seeded = serde_json::to_value(&baseline.stardust)?;
    seeded["cardImportEnabled"] = json!(true);
    seeded["workbench"]["quickAsk"] = json!({
        "shortcut":"Ctrl+Alt+Q", "assistantId":"saved-quick-assistant"
    });
    seeded["promptPresets"] = json!({"enabled":false,"selectedPresetId":"","preferCharacterPrompts":true,"presets":[{
        "id":"retained-chapter-preset","name":"Retained preset","mainPrompt":"RETAIN_MAIN","postHistoryInstructions":"RETAIN_POST"
    }]});
    let seeded_result = write(runtime, json!({
        "action":"save_stardust_config","stardust":seeded,"expected_stardust":after_providers["stardust"]
    })).await?;
    let expected_stardust = seeded_result["stardust"].clone();
    let mut defaults = expected_stardust.clone();
    defaults["modelPrimary"]["provider"] = json!("global-first");
    defaults["modelPrimary"]["model"] = json!("manual-model");
    defaults["persona"] = json!("GLOBAL_PLATFORM_DEFAULTS");
    defaults["voiceEnabled"] = json!(false);
    defaults["maxBeats"] = json!(5);
    let saved = write(runtime, json!({
        "action":"save_stardust_config","stardust":defaults,"expected_stardust":expected_stardust
    })).await?;
    require(
        saved["stardust"]["promptPresets"] == seeded["promptPresets"]
            && saved["stardust"]["cardImportEnabled"] == true
            && saved["stardust"]["workbench"]["quickAsk"] == seeded["workbench"]["quickAsk"],
        "global defaults lost chapter prompt/import or quick-ask settings",
    )?;
    let final_read = read(runtime).await?;
    require(
        final_read["stardust"] == saved["stardust"],
        "Stardust returned snapshot differs from authoritative read",
    )?;
    require(
        domains_except(after_providers, &["stardust"])
            == domains_except(final_read.clone(), &["stardust"]),
        "Stardust write changed a shared or Lumos domain",
    )?;
    for invalid in [
        json!({"action":"save_stardust_config","stardust":defaults,"expected_stardust":expected_stardust}),
        json!({"action":"save_stardust_config","stardust":defaults,"expected_stardust":null}),
    ] {
        reject_without_write(runtime, &setting_path, invalid).await?;
    }
    for quick_ask in [
        json!({"shortcut":"", "assistantId":""}),
        json!({"shortcut":" Ctrl+Q", "assistantId":""}),
        json!({"shortcut":"Ctrl+Q", "assistantId":"invalid/id"}),
    ] {
        let mut invalid = saved["stardust"].clone();
        invalid["workbench"]["quickAsk"] = quick_ask;
        reject_without_write(
            runtime,
            &setting_path,
            json!({
                "action":"save_stardust_config", "stardust":invalid,
                "expected_stardust":saved["stardust"]
            }),
        )
        .await?;
    }
    let reopened = serde_json::to_value(load_runtime_config(&root.join("Config"))?)?;
    require(
        reopened == final_read,
        "persisted configuration lost data on reopen",
    )?;
    Ok(json!({
        "runtime_command_path":true,"provider_add_update":true,"multiple_providers_preserved":true,
        "provider_model_overrides_preserved":true,"resolved_unrelated_domains_and_routes_preserved":true,
        "stale_and_invalid_writes_byte_identical":true,"stardust_snapshot_checked":true,
        "chapter_prompt_and_import_settings_preserved":true,"quick_ask_settings_preserved":true,
        "invalid_quick_ask_writes_byte_identical":true,"authoritative_snapshots":true,"restart_equivalent":true
    }))
}

pub async fn run(runtime: &AppRuntime, root: &Path) -> Result<Value> {
    let baseline = load_runtime_config(&root.join("Config"))?;
    let result = run_inner(runtime, root, &baseline).await;
    // Restore even when acceptance fails; later fixtures must not inherit these
    // providers, platform defaults or the temporary import switch.
    let restored = async {
        write(
            runtime,
            json!({"action":"save_stardust_config","stardust":baseline.stardust}),
        )
        .await?;
        write(
            runtime,
            json!({"action":"save_runtime_config","config":baseline}),
        )
        .await?;
        Ok::<(), AppError>(())
    }
    .await;
    match (result, restored) {
        (Ok(report), Ok(())) => Ok(report),
        (Err(error), Ok(())) => Err(error),
        (Ok(_), Err(error)) => Err(error),
        (Err(error), Err(restore)) => Err(AppError::Other(format!(
            "{error}; fixture restoration failed: {restore}"
        ))),
    }
}
