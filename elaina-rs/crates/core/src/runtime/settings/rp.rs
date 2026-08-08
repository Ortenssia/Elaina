use crate::domain::rp::RpDirectorSettings;
use crate::interface::command::AppCommand;
use crate::{AppError, Result};

use super::super::helpers::payload_str;

impl super::super::AppRuntime {
    pub(super) fn dispatch_rp_read(
        &self,
        scope: &str,
        command: &AppCommand,
    ) -> Option<Result<serde_json::Value>> {
        (scope == "rp_session").then(|| {
            let session_id = command
                .payload
                .get("session_id")
                .and_then(serde_json::Value::as_str)
                .unwrap_or("default");
            serde_json::to_value(self.rp_session_store.get_or_create(session_id)?)
                .map_err(AppError::from)
        })
    }

    pub(super) async fn dispatch_rp_write(
        &self,
        action: &str,
        command: &AppCommand,
    ) -> Option<Result<serde_json::Value>> {
        let result = match action {
            "rp_update_director" => {
                let session_id = payload_str(command, "session_id");
                let director = command
                    .payload
                    .get("director")
                    .cloned()
                    .ok_or_else(|| AppError::Parse("Missing RP director".into()))
                    .and_then(|value| {
                        serde_json::from_value::<RpDirectorSettings>(value).map_err(AppError::from)
                    });
                Some(session_id.and_then(|session_id| {
                    director.and_then(|director| {
                        serde_json::to_value(
                            self.rp_session_store
                                .update_director(session_id, director)?,
                        )
                        .map_err(AppError::from)
                    })
                }))
            }
            "rp_select_alternative" => {
                Some(payload_str(command, "session_id").and_then(|session_id| {
                    payload_str(command, "alternative_id").and_then(|alternative_id| {
                        serde_json::to_value(
                            self.rp_session_store
                                .select_alternative(session_id, alternative_id)?,
                        )
                        .map_err(AppError::from)
                    })
                }))
            }
            "rp_create_branch" => Some(payload_str(command, "session_id").and_then(|session_id| {
                let fork_turn_id = command
                    .payload
                    .get("fork_turn_id")
                    .and_then(serde_json::Value::as_str);
                serde_json::to_value(
                    self.rp_session_store
                        .create_branch(session_id, fork_turn_id)?,
                )
                .map_err(AppError::from)
            })),
            "rp_import_character_card" => {
                Some(payload_str(command, "session_id").and_then(|session_id| {
                    if !self.config.companion.rp.card_import_enabled {
                        return Err(AppError::PermissionDenied(
                            "Character Card import is disabled by companion.rp.cardImportEnabled"
                                .into(),
                        ));
                    }
                    let card = command.payload.get("card").ok_or_else(|| {
                        AppError::Parse("Missing Character Card V2 payload".into())
                    })?;
                    serde_json::to_value(
                        self.rp_session_store
                            .import_character_card(session_id, card)?,
                    )
                    .map_err(AppError::from)
                }))
            }
            "rp_review_character_card" => {
                Some(payload_str(command, "session_id").and_then(|session_id| {
                    let card_id = payload_str(command, "card_id")?;
                    let approved = command
                        .payload
                        .get("approved")
                        .and_then(serde_json::Value::as_bool)
                        .unwrap_or(false);
                    serde_json::to_value(
                        self.rp_session_store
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
