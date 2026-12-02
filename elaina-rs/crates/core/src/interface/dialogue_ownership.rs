//! Business routing is validated before any mutable companion effect.
use super::{validate_route_id, AppCommand, CommandKind};
use crate::{AppError, Result};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BusinessOwner {
    Lumos,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OwnedDialogueRoute {
    pub owner: BusinessOwner,
    pub session_id: Option<String>,
}

pub fn resolve_dialogue_owner(command: &AppCommand) -> Result<Option<OwnedDialogueRoute>> {
    if !matches!(
        command.kind,
        CommandKind::DialogueSendText
            | CommandKind::DialogueSendAudio
            | CommandKind::DialogueInterrupt
            | CommandKind::DialogueCustomAgent
    ) {
        return Ok(None);
    }
    let context = command.payload.get("turn_context");
    if command.payload.get("rp").is_some()
        || context.and_then(|v| v.get("rp")).is_some()
        || context.and_then(|v| v.get("mode")).is_some()
        || command.payload.get("surface_mode").and_then(|v| v.as_str()) == Some("roleplay")
    {
        return Err(AppError::Unsupported(
            "Retired dialogue contract is unsupported".into(),
        ));
    }
    let owner = match command.target.as_str() {
        "engine.dialogue" => BusinessOwner::Lumos,
        target => {
            return Err(AppError::Unsupported(format!(
                "Dialogue target '{target}' is not supported"
            )))
        }
    };
    for value in [
        command.payload.get("owner"),
        context.and_then(|v| v.get("owner")),
    ]
    .into_iter()
    .flatten()
    {
        if value.as_str() != Some("lumos") {
            return Err(AppError::Parse(
                "Dialogue owner contradicts its target".into(),
            ));
        }
    }
    if context.and_then(|v| v.get("conversation")).is_some() {
        return Err(AppError::Parse(
            "Lumos does not accept retired conversation context".into(),
        ));
    }
    let session_id = command
        .payload
        .get("session_id")
        .map(|v| {
            v.as_str()
                .ok_or_else(|| AppError::Parse("Dialogue session_id must be a string".into()))
        })
        .transpose()?;
    if let Some(session) = session_id {
        validate_route_id("dialogue session_id", session)?;
    }
    let has_room_scope = command.payload.get("conversation_id").is_some()
        || command.payload.get("participant_id").is_some();
    if has_room_scope {
        return Err(AppError::Parse(
            "Lumos does not accept retired room history scope".into(),
        ));
    }
    Ok(Some(OwnedDialogueRoute {
        owner,
        session_id: session_id.map(str::to_owned),
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    fn command(target: &str, payload: serde_json::Value) -> AppCommand {
        AppCommand::new(
            "cmd_test",
            "ui.frontend",
            target,
            CommandKind::DialogueSendText,
        )
        .with_payload(payload)
    }

    #[test]
    fn malformed_and_retired_routes_fail_before_side_effects() {
        for payload in [
            serde_json::json!({"turn_context":{"rp":{}}}),
            serde_json::json!({"owner":"stardust"}),
            serde_json::json!({"session_id":3}),
            serde_json::json!({"text":"x","session_id":"same","turn_context":{"conversation":{"sessionId":"same"}}}),
        ] {
            assert!(resolve_dialogue_owner(&command("engine.dialogue", payload)).is_err());
        }
        assert!(resolve_dialogue_owner(&command(
            "engine.stardust.conversation",
            serde_json::json!({"text":"x","session_id":"same"})
        ))
        .is_err());
        let ok = resolve_dialogue_owner(&command(
            "engine.dialogue",
            serde_json::json!({"text":"hi","session_id":"default"}),
        ))
        .unwrap()
        .unwrap();
        assert_eq!(ok.owner, BusinessOwner::Lumos);
        assert_eq!(ok.session_id.as_deref(), Some("default"));
    }
}
