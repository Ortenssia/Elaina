//! Exact debug-artifact acceptance of the production binary-card command path.
//! The caller supplies an isolated runtime/root; no user card or provider is used.
use crate::domain::stardust::conversation::ConversationSession;
use crate::infra::database::json_conversation::JsonConversationStore;
use crate::infra::loader::config::RuntimeConfig;
use crate::interface::command::{AppCommand, CommandKind, CommandResult};
use crate::runtime::AppRuntime;
use crate::{AppError, Result};
use base64::{engine::general_purpose::STANDARD, Engine};
use serde_json::{json, Value};
use std::io::Write;

const SESSION: &str = "image-card-acceptance";

fn require(condition: bool, message: &str) -> Result<()> {
    if condition {
        Ok(())
    } else {
        Err(AppError::Other(format!(
            "Stardust image-card fixture: {message}"
        )))
    }
}

async fn command(runtime: &AppRuntime, kind: CommandKind, payload: Value) -> Result<CommandResult> {
    runtime
        .dispatch(
            AppCommand::new(
                crate::interface::new_protocol_id("image-card-smoke"),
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

fn rejected(result: Result<CommandResult>) -> bool {
    // Runtime commands can reject either directly or through a failed wire
    // result. Both must be verified before comparing unchanged catalog bytes.
    result.map(|result| !result.ok).unwrap_or(true)
}

async fn import(runtime: &AppRuntime, bytes: &[u8]) -> Result<CommandResult> {
    command(
        runtime,
        CommandKind::SettingsWrite,
        json!({
            "action":"conversation_import_character_card", "session_id":SESSION,
            "file_base64": STANDARD.encode(bytes)
        }),
    )
    .await
}

fn chunk(output: &mut Vec<u8>, kind: &[u8; 4], data: &[u8]) {
    output.extend_from_slice(&(data.len() as u32).to_be_bytes());
    output.extend_from_slice(kind);
    output.extend_from_slice(data);
    let mut crc = crc32fast::Hasher::new();
    crc.update(kind);
    crc.update(data);
    output.extend_from_slice(&crc.finalize().to_be_bytes());
}

/// A complete 1x1 RGBA PNG, rather than a metadata-only mock container.
fn png(cards: &[(&str, Value)]) -> Result<Vec<u8>> {
    let mut bytes = b"\x89PNG\r\n\x1a\n".to_vec();
    chunk(
        &mut bytes,
        b"IHDR",
        &[0, 0, 0, 1, 0, 0, 0, 1, 8, 6, 0, 0, 0],
    );
    for (key, card) in cards {
        let mut text = key.as_bytes().to_vec();
        text.push(0);
        text.extend_from_slice(STANDARD.encode(serde_json::to_vec(card)?).as_bytes());
        chunk(&mut bytes, b"tEXt", &text);
    }
    let mut pixels = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::default());
    pixels.write_all(&[0, 32, 64, 128, 255])?;
    chunk(&mut bytes, b"IDAT", &pixels.finish()?);
    chunk(&mut bytes, b"IEND", &[]);
    Ok(bytes)
}

pub async fn run(
    runtime: &AppRuntime,
    root: &std::path::Path,
    config: &RuntimeConfig,
) -> Result<Value> {
    let catalog_path = root.join("Data/Runtime/Stardust/conversations.json");
    let mut settings = config.stardust.clone();
    settings.card_import_enabled = true;
    succeeded(
        command(
            runtime,
            CommandKind::SettingsWrite,
            json!({
                "action":"save_stardust_config", "stardust": settings
            }),
        )
        .await?,
    )?;
    let v2 = json!({"spec":"chara_card_v2","spec_version":"2.0","data":{"name":"V2 fallback"}});
    let v3 = json!({"spec":"chara_card_v3","spec_version":"3.0","data":{
        "name":"星旅人", "character_version":"fixture-1", "description":"IMAGE_CARD_REFERENCE",
        "system_prompt":"IMAGE_MAIN {{char}}", "post_history_instructions":"IMAGE_POST {{original}}",
        "assets":[{"type":"icon","uri":"https://invalid.example/DO_NOT_FETCH_ASSET","name":"main","ext":"png"}],
        "extensions":{"script":"DO_NOT_EXECUTE_IMAGE_SCRIPT"}
    }});
    let bytes = png(&[("chara", v2), ("ccv3", v3.clone())])?;
    let imported: ConversationSession =
        serde_json::from_value(succeeded(import(runtime, &bytes).await?)?)?;
    require(
        imported.imported_cards.len() == 1,
        "image did not yield exactly one card",
    )?;
    let card = imported.imported_cards[0].clone();
    require(card.name == "星旅人", "ccv3 did not override V2 fallback")?;
    require(
        card.system_prompt == "IMAGE_MAIN {{char}}"
            && card.post_history_instructions == "IMAGE_POST {{original}}",
        "prompt text changed",
    )?;
    require(
        !card.reviewed
            && !card.prompt_instructions_reviewed
            && imported.active_character_id != card.id,
        "import enabled unreviewed data",
    )?;
    require(
        card.quarantined_fields
            .iter()
            .any(|field| field == "assets"),
        "ignored assets were hidden",
    )?;
    let before = std::fs::read(&catalog_path)?;
    let mut broken = bytes.clone();
    broken[29] ^= 1; // IHDR CRC corruption.
    let mut unknown = v3.clone();
    unknown["spec_version"] = json!("99.0");
    for invalid in [png(&[])?, broken, png(&[("ccv3", unknown)])?] {
        require(
            rejected(import(runtime, &invalid).await),
            "invalid image was accepted",
        )?;
        require(
            std::fs::read(&catalog_path)? == before,
            "failed image import mutated catalog",
        )?;
    }
    let ambiguous = command(
        runtime,
        CommandKind::SettingsWrite,
        json!({
            "action":"conversation_import_character_card","session_id":SESSION,
            "card":v3,"file_base64":STANDARD.encode(&bytes)
        }),
    )
    .await;
    require(
        rejected(ambiguous) && std::fs::read(&catalog_path)? == before,
        "ambiguous envelope changed catalog",
    )?;
    succeeded(command(runtime, CommandKind::SettingsWrite, json!({
        "action":"conversation_review_character_card", "session_id":SESSION,"card_id":card.id,
        "approved":true,"prompt_instructions_reviewed":true,
        "expected_system_prompt":card.system_prompt,
        "expected_post_history_instructions":card.post_history_instructions
    })).await?)?;
    let readback = succeeded(
        command(
            runtime,
            CommandKind::SettingsRead,
            json!({
                "scope":"conversation_session", "session_id":SESSION
            }),
        )
        .await?,
    )?;
    let restored = JsonConversationStore::open(&catalog_path)?.get_or_create(SESSION)?;
    require(
        serde_json::to_value(&restored)? == readback,
        "reopen lost reviewed image card",
    )?;
    require(
        restored.imported_cards[0].reviewed
            && restored.imported_cards[0].prompt_instructions_reviewed,
        "explicit review was not persisted",
    )?;
    let mut replacement = v3.clone();
    replacement["data"]["system_prompt"] = json!("REPLACEMENT_MAIN");
    let replaced: ConversationSession = serde_json::from_value(succeeded(
        import(runtime, &png(&[("ccv3", replacement)])?).await?,
    )?)?;
    require(
        replaced.imported_cards.len() == 1 && replaced.imported_cards[0].id == card.id,
        "reimport duplicated identity",
    )?;
    require(
        !replaced.imported_cards[0].reviewed
            && !replaced.imported_cards[0].prompt_instructions_reviewed,
        "reimport retained approval",
    )?;
    let reopened_replacement =
        JsonConversationStore::open(&catalog_path)?.get_or_create(SESSION)?;
    require(
        reopened_replacement == replaced,
        "restart restored obsolete approval or card content",
    )?;
    let before_stale_review = std::fs::read(&catalog_path)?;
    let stale_review = command(
        runtime,
        CommandKind::SettingsWrite,
        json!({
            "action":"conversation_review_character_card", "session_id":SESSION,"card_id":card.id,
            "approved":true,"prompt_instructions_reviewed":true,
            "expected_system_prompt":card.system_prompt,
            "expected_post_history_instructions":card.post_history_instructions
        }),
    )
    .await;
    require(
        rejected(stale_review) && std::fs::read(&catalog_path)? == before_stale_review,
        "obsolete image prompt preview approved replacement",
    )?;
    let saved = std::fs::read_to_string(&catalog_path)?;
    require(
        !saved.contains("DO_NOT_FETCH_ASSET")
            && !saved.contains("DO_NOT_EXECUTE_IMAGE_SCRIPT")
            && !saved.contains(&STANDARD.encode(&bytes)),
        "source image or unsupported source contents persisted",
    )?;
    settings.card_import_enabled = false;
    succeeded(
        command(
            runtime,
            CommandKind::SettingsWrite,
            json!({
                "action":"save_stardust_config", "stardust":settings
            }),
        )
        .await?,
    )?;
    let before_disabled = std::fs::read(&catalog_path)?;
    require(
        rejected(import(runtime, &bytes).await) && std::fs::read(&catalog_path)? == before_disabled,
        "disabled import changed catalog",
    )?;
    // Restore the caller's configuration for the remaining orchestration fixture.
    succeeded(
        command(
            runtime,
            CommandKind::SettingsWrite,
            json!({
                "action":"save_stardust_config", "stardust":config.stardust
            }),
        )
        .await?,
    )?;
    Ok(
        json!({"container":"complete 1x1 PNG with dual V2/V3 metadata","runtime_command_path":true,
        "v3_preferred":true,"prompts_preserved":true,"import_inactive":true,"explicit_review_persisted":true,
        "reimport_clears_reviews":true,"stale_preview_rejected":true,"invalid_imports_atomic":true,"import_switch_enforced":true,
        "image_and_unsupported_source_not_persisted":true,"restart_equivalent":true}),
    )
}
