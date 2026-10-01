use crate::interface::command::AppCommand;
use crate::{AppError, Result};

use super::super::helpers::payload_str;

impl super::super::AppRuntime {
    pub(super) fn dispatch_conversation_read(
        &self,
        scope: &str,
        command: &AppCommand,
    ) -> Option<Result<serde_json::Value>> {
        (scope == "conversation_session").then(|| {
            let session_id = command
                .payload
                .get("session_id")
                .and_then(serde_json::Value::as_str)
                .unwrap_or("stardust.default");
            serde_json::to_value(self.stardust.conversations.get_or_create(session_id)?)
                .map_err(AppError::from)
        })
    }

    pub(super) async fn dispatch_conversation_write(
        &self,
        action: &str,
        command: &AppCommand,
    ) -> Option<Result<serde_json::Value>> {
        let result = match action {
            "conversation_select_alternative" => {
                Some(payload_str(command, "session_id").and_then(|session_id| {
                    payload_str(command, "alternative_id").and_then(|alternative_id| {
                        serde_json::to_value(
                            self.stardust
                                .conversations
                                .select_alternative(session_id, alternative_id)?,
                        )
                        .map_err(AppError::from)
                    })
                }))
            }
            "conversation_create_branch" => {
                Some(payload_str(command, "session_id").and_then(|session_id| {
                    let fork_turn_id = command
                        .payload
                        .get("fork_turn_id")
                        .and_then(serde_json::Value::as_str);
                    serde_json::to_value(
                        self.stardust
                            .conversations
                            .create_branch(session_id, fork_turn_id)?,
                    )
                    .map_err(AppError::from)
                }))
            }
            "conversation_import_character_card" => {
                Some(payload_str(command, "session_id").and_then(|session_id| {
                    if !self.current_runtime_config().stardust.card_import_enabled {
                        return Err(AppError::PermissionDenied(
                            "Character Card import is disabled by stardust.cardImportEnabled"
                                .into(),
                        ));
                    }
                    let card = command.payload.get("card").ok_or_else(|| {
                        AppError::Parse("Missing Character Card V2 payload".into())
                    })?;
                    serde_json::to_value(
                        self.stardust
                            .conversations
                            .import_character_card(session_id, card)?,
                    )
                    .map_err(AppError::from)
                }))
            }
            "conversation_review_character_card" => {
                Some(payload_str(command, "session_id").and_then(|session_id| {
                    let card_id = payload_str(command, "card_id")?;
                    let approved = command
                        .payload
                        .get("approved")
                        .and_then(serde_json::Value::as_bool)
                        .unwrap_or(false);
                    serde_json::to_value(
                        self.stardust
                            .conversations
                            .review_character_card(session_id, card_id, approved)?,
                    )
                    .map_err(AppError::from)
                }))
            }
            _ => None,
        };
        result
    }
}
