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
                    let prompt_instructions_reviewed = prompt_instruction_review(&command.payload)?;
                    let expected_prompts = prompt_instruction_snapshot(
                        &command.payload,
                        prompt_instructions_reviewed,
                    )?;
                    serde_json::to_value(
                        self.stardust
                            .conversations
                            .review_character_card_prompts_checked(
                                session_id,
                                card_id,
                                approved,
                                prompt_instructions_reviewed,
                                expected_prompts,
                            )?,
                    )
                    .map_err(AppError::from)
                }))
            }
            _ => None,
        };
        result
    }
}

fn prompt_instruction_review(payload: &serde_json::Value) -> Result<Option<bool>> {
    let parse = |key: &str| match payload.get(key) {
        None | Some(serde_json::Value::Null) => Ok(None),
        Some(serde_json::Value::Bool(value)) => Ok(Some(*value)),
        Some(_) => Err(AppError::Parse(format!(
            "Character card review field '{key}' must be a boolean"
        ))),
    };
    let canonical = parse("prompt_instructions_reviewed")?;
    let alias = parse("promptInstructionsReviewed")?;
    if canonical.is_some() && alias.is_some() && canonical != alias {
        return Err(AppError::Parse(
            "Character prompt review fields disagree".into(),
        ));
    }
    Ok(canonical.or(alias))
}

fn prompt_instruction_snapshot(
    payload: &serde_json::Value,
    reviewed: Option<bool>,
) -> Result<Option<(&str, &str)>> {
    if reviewed != Some(true) {
        return Ok(None);
    }
    let expected = |key: &str| {
        payload
            .get(key)
            .and_then(serde_json::Value::as_str)
            .ok_or_else(|| {
                AppError::Parse(format!(
                    "Approving character prompt instructions requires the previewed '{key}' string"
                ))
            })
    };
    Ok(Some((
        expected("expected_system_prompt")?,
        expected("expected_post_history_instructions")?,
    )))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn character_prompt_review_payload_requires_an_explicit_boolean() {
        for payload in [
            serde_json::json!({"approved": true}),
            serde_json::json!({"prompt_instructions_reviewed": null}),
        ] {
            assert_eq!(prompt_instruction_review(&payload).unwrap(), None);
        }
        for field in ["prompt_instructions_reviewed", "promptInstructionsReviewed"] {
            for value in [false, true] {
                assert_eq!(
                    prompt_instruction_review(&serde_json::json!({field: value})).unwrap(),
                    Some(value)
                );
            }
            for value in [
                serde_json::json!("true"),
                serde_json::json!(1),
                serde_json::json!({"approved": true}),
            ] {
                assert!(prompt_instruction_review(&serde_json::json!({field: value})).is_err());
            }
        }
        assert!(prompt_instruction_review(&serde_json::json!({
            "prompt_instructions_reviewed": false,
            "promptInstructionsReviewed": true
        }))
        .is_err());
    }

    #[test]
    fn character_prompt_approval_payload_requires_both_exact_preview_strings() {
        let valid = serde_json::json!({
            "expected_system_prompt": " Main {{char}}\n",
            "expected_post_history_instructions": "Post {{original}}  "
        });
        assert_eq!(
            prompt_instruction_snapshot(&valid, Some(true)).unwrap(),
            Some((" Main {{char}}\n", "Post {{original}}  "))
        );
        assert!(prompt_instruction_snapshot(&serde_json::json!({}), Some(true)).is_err());
        for field in [
            "expected_system_prompt",
            "expected_post_history_instructions",
        ] {
            let mut missing = valid.clone();
            missing.as_object_mut().unwrap().remove(field);
            assert!(prompt_instruction_snapshot(&missing, Some(true)).is_err());
            for value in [
                serde_json::Value::Null,
                serde_json::json!(true),
                serde_json::json!(1),
                serde_json::json!({"text": "prompt"}),
            ] {
                let mut malformed = valid.clone();
                malformed[field] = value;
                assert!(prompt_instruction_snapshot(&malformed, Some(true)).is_err());
            }
        }
        let empty = serde_json::json!({
            "expected_system_prompt": "",
            "expected_post_history_instructions": ""
        });
        assert_eq!(
            prompt_instruction_snapshot(&empty, Some(true)).unwrap(),
            Some(("", ""))
        );
        for reviewed in [None, Some(false)] {
            for payload in [
                serde_json::json!({}),
                serde_json::json!({"expected_system_prompt": false}),
            ] {
                assert_eq!(
                    prompt_instruction_snapshot(&payload, reviewed).unwrap(),
                    None
                );
            }
        }
    }
}
