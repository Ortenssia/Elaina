//! Business routing is validated before any mutable companion effect.
use super::{validate_route_id, AppCommand, CommandKind};
use crate::{AppError, Result};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BusinessOwner {
    Lumos,
    Stardust,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StardustSubsystem {
    Conversation,
    Activity,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OwnedDialogueRoute {
    pub owner: BusinessOwner,
    pub subsystem: Option<StardustSubsystem>,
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
            "Retired dialogue contract; use Stardust conversation ownership".into(),
        ));
    }
    let owner = match command.target.as_str() {
        "engine.dialogue" => BusinessOwner::Lumos,
        "engine.stardust.conversation" => BusinessOwner::Stardust,
        target => {
            return Err(AppError::Unsupported(format!(
                "Dialogue target '{target}' is not supported"
            )))
        }
    };
    let owner_name = match owner {
        BusinessOwner::Lumos => "lumos",
        BusinessOwner::Stardust => "stardust",
    };
    for value in [
        command.payload.get("owner"),
        context.and_then(|v| v.get("owner")),
    ]
    .into_iter()
    .flatten()
    {
        if value.as_str() != Some(owner_name) {
            return Err(AppError::Parse(
                "Dialogue owner contradicts its target".into(),
            ));
        }
    }
    let conversation = context.and_then(|v| v.get("conversation"));
    if owner == BusinessOwner::Lumos && conversation.is_some() {
        return Err(AppError::Parse(
            "Lumos does not accept platform conversation context".into(),
        ));
    }
    let mut subsystem =
        (owner == BusinessOwner::Stardust).then_some(StardustSubsystem::Conversation);
    let mut supplied_subsystem = None;
    for value in [
        command.payload.get("subsystem"),
        context.and_then(|v| v.get("subsystem")),
    ]
    .into_iter()
    .flatten()
    {
        let parsed = match value.as_str() {
            Some("conversation") => StardustSubsystem::Conversation,
            Some("activity")
                if matches!(
                    command.kind,
                    CommandKind::DialogueCustomAgent | CommandKind::DialogueInterrupt
                ) =>
            {
                StardustSubsystem::Activity
            }
            _ => {
                return Err(AppError::Parse(
                    "Dialogue subsystem contradicts its target".into(),
                ))
            }
        };
        if owner != BusinessOwner::Stardust
            || supplied_subsystem.is_some_and(|existing| existing != parsed)
        {
            return Err(AppError::Parse(
                "Dialogue subsystem contradicts its target".into(),
            ));
        }
        supplied_subsystem = Some(parsed);
        subsystem = Some(parsed);
    }
    let session_id = command
        .payload
        .get("session_id")
        .map(|v| {
            v.as_str()
                .ok_or_else(|| AppError::Parse("Dialogue session_id must be a string".into()))
        })
        .transpose()?;
    let context_session = conversation
        .and_then(|v| v.get("sessionId"))
        .and_then(|v| v.as_str());
    if let (Some(transport), Some(context)) = (session_id, context_session) {
        if transport != context {
            return Err(AppError::Parse(
                "Conversation session routes must agree".into(),
            ));
        }
    }
    if let Some(session) = session_id {
        validate_route_id("dialogue session_id", session)?;
    }
    if let Some(session) = context_session {
        validate_route_id("conversation sessionId", session)?;
    }
    let has_room_scope = command.payload.get("conversation_id").is_some()
        || command.payload.get("participant_id").is_some();
    if has_room_scope && owner == BusinessOwner::Lumos {
        return Err(AppError::Parse(
            "Lumos does not accept platform room history".into(),
        ));
    }
    if subsystem == Some(StardustSubsystem::Activity)
        && (session_id.is_none() || conversation.is_some() || has_room_scope)
    {
        return Err(AppError::Parse(
            "Stardust Activity requires an explicit instance session without conversation or room scope".into(),
        ));
    }
    if owner == BusinessOwner::Stardust
        && command.kind == CommandKind::DialogueSendText
        && (conversation.is_none() || session_id.is_none() || context_session.is_none())
    {
        return Err(AppError::Parse(
            "Stardust conversation requires explicit matching session routes".into(),
        ));
    }
    if owner == BusinessOwner::Stardust && command.kind == CommandKind::DialogueSendAudio {
        return Err(AppError::Unsupported(
            "Stardust conversation audio input is not supported".into(),
        ));
    }
    if owner == BusinessOwner::Stardust && command.kind == CommandKind::DialogueInterrupt {
        if session_id.is_none() {
            return Err(AppError::Parse(
                "Stardust interruption requires session_id".into(),
            ));
        }
        let turn = command
            .payload
            .get("turn_id")
            .and_then(|v| v.as_str())
            .ok_or_else(|| AppError::Parse("Stardust interruption requires turn_id".into()))?;
        validate_route_id("interruption turn_id", turn)?;
    }
    Ok(Some(OwnedDialogueRoute {
        owner,
        subsystem,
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
    fn platform_route_cannot_fall_through_to_lumos() {
        let payload = serde_json::json!({"text":"x","session_id":"same","turn_context":{"conversation":{"sessionId":"same"}}});
        assert!(resolve_dialogue_owner(&command("engine.dialogue", payload.clone())).is_err());
        assert_eq!(
            resolve_dialogue_owner(&command("engine.stardust.conversation", payload))
                .unwrap()
                .unwrap()
                .owner,
            BusinessOwner::Stardust
        );
    }
    #[test]
    fn malformed_and_retired_routes_fail_before_side_effects() {
        for payload in [
            serde_json::json!({"turn_context":{"rp":{}}}),
            serde_json::json!({"owner":"stardust"}),
            serde_json::json!({"session_id":3}),
        ] {
            assert!(resolve_dialogue_owner(&command("engine.dialogue", payload)).is_err());
        }
        assert!(resolve_dialogue_owner(&command(
            "engine.stardust.conversation",
            serde_json::json!({"session_id":"a","turn_context":{"conversation":{"sessionId":"b"}}})
        ))
        .is_err());
    }

    #[test]
    fn activity_custom_and_interrupt_have_distinct_explicit_ownership() {
        for kind in [
            CommandKind::DialogueCustomAgent,
            CommandKind::DialogueInterrupt,
        ] {
            let mut command = command(
                "engine.stardust.conversation",
                serde_json::json!({
                    "owner":"stardust", "subsystem":"activity", "session_id":"instance_one", "turn_id":"turn_one"
                }),
            );
            command.kind = kind;
            let route = resolve_dialogue_owner(&command).unwrap().unwrap();
            assert_eq!(route.subsystem, Some(StardustSubsystem::Activity));
            assert_eq!(route.session_id.as_deref(), Some("instance_one"));
            for invalid in [
                serde_json::json!({"subsystem":"activity"}),
                serde_json::json!({"subsystem":"activity", "session_id":"instance_one", "turn_context":{"conversation":{"sessionId":"instance_one"}}}),
                serde_json::json!({"subsystem":"activity", "session_id":"instance_one", "conversation_id":"room", "participant_id":"participant"}),
                serde_json::json!({"subsystem":"activity", "session_id":"instance_one", "turn_context":{"subsystem":"conversation"}}),
            ] {
                command.payload = invalid;
                assert!(resolve_dialogue_owner(&command).is_err());
            }
        }
        assert!(resolve_dialogue_owner(&command("engine.stardust.conversation", serde_json::json!({
            "subsystem":"activity", "session_id":"instance_one", "turn_context":{"conversation":{"sessionId":"instance_one"}}
        }))).is_err());
    }
}
