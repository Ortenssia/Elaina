use crate::infra::loader::character_card::{
    decode_character_card_file, MAX_CHARACTER_CARD_FILE_BYTES,
};
use crate::interface::command::AppCommand;
use crate::{AppError, Result};
use base64::Engine;
use std::borrow::Cow;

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
                    let card = character_card_import_payload(&command.payload)?;
                    serde_json::to_value(
                        self.stardust
                            .conversations
                            .import_character_card(session_id, card.as_ref())?,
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

fn character_card_import_payload(
    payload: &serde_json::Value,
) -> Result<Cow<'_, serde_json::Value>> {
    match (payload.get("card"), payload.get("file_base64")) {
        (Some(card), None) if card.is_object() => Ok(Cow::Borrowed(card)),
        (Some(_), None) => Err(AppError::Parse(
            "Character card JSON payload must be an object".into(),
        )),
        (None, Some(file)) => {
            let encoded = file.as_str().ok_or_else(|| {
                AppError::Parse("Character card file_base64 must be a string".into())
            })?;
            // Reject large encoded input before allocating the decoded buffer.
            // The final decoded check covers a partially filled base64 quartet.
            const MAX_ENCODED_BYTES: usize = (MAX_CHARACTER_CARD_FILE_BYTES + 2) / 3 * 4;
            if encoded.len() > MAX_ENCODED_BYTES {
                return Err(AppError::Parse(
                    "Character card file exceeds the 16 MiB limit".into(),
                ));
            }
            let bytes = base64::engine::general_purpose::STANDARD
                .decode(encoded)
                .map_err(|_| {
                    AppError::Parse(
                        "Character card file_base64 must contain strict standard base64".into(),
                    )
                })?;
            if bytes.len() > MAX_CHARACTER_CARD_FILE_BYTES {
                return Err(AppError::Parse(
                    "Character card file exceeds the 16 MiB limit".into(),
                ));
            }
            decode_character_card_file(&bytes)
                .map(Cow::Owned)
                .map_err(|error| AppError::Parse(error.to_string()))
        }
        _ => Err(AppError::Parse(
            "Character card import requires exactly one of card or file_base64".into(),
        )),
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
    fn character_card_import_accepts_one_authoritative_json_or_file_source() {
        let card = serde_json::json!({
            "spec": "chara_card_v3", "spec_version": "3.0", "data": {"name": "Nova"}
        });
        assert_eq!(
            character_card_import_payload(&serde_json::json!({"card":card})).unwrap(),
            Cow::Borrowed(&card)
        );
        let encoded =
            base64::engine::general_purpose::STANDARD.encode(serde_json::to_vec(&card).unwrap());
        assert_eq!(
            character_card_import_payload(&serde_json::json!({"file_base64":encoded})).unwrap(),
            Cow::Borrowed(&card)
        );
        for payload in [
            serde_json::json!({}),
            serde_json::json!({"path":"ignored.png"}),
            serde_json::json!({"card":card,"file_base64":encoded}),
            serde_json::json!({"card":card,"file_base64":null}),
            serde_json::json!({"card":null,"file_base64":encoded}),
        ] {
            assert!(character_card_import_payload(&payload).is_err());
        }
    }

    #[test]
    fn character_card_import_rejects_wrong_types_invalid_base64_and_missing_metadata() {
        for value in [
            serde_json::Value::Null,
            serde_json::json!(true),
            serde_json::json!(1),
            serde_json::json!([]),
            serde_json::json!("{}"),
        ] {
            assert!(character_card_import_payload(&serde_json::json!({"card":value})).is_err());
        }
        for value in [
            serde_json::Value::Null,
            serde_json::json!(true),
            serde_json::json!(1),
            serde_json::json!([]),
            serde_json::json!({}),
        ] {
            assert!(
                character_card_import_payload(&serde_json::json!({"file_base64":value})).is_err()
            );
        }
        for encoded in [
            "!invalid",
            "e30",
            "e30=\n",
            "data:application/json;base64,e30=",
            "_w==",
        ] {
            let error = character_card_import_payload(&serde_json::json!({"file_base64":encoded}))
                .unwrap_err();
            assert!(error.to_string().contains("strict standard base64"));
        }
        let plain =
            base64::engine::general_purpose::STANDARD.encode(b"ordinary content, not a card");
        assert!(character_card_import_payload(&serde_json::json!({"file_base64":plain})).is_err());
    }

    #[test]
    fn character_card_import_enforces_encoded_and_decoded_file_limits() {
        let too_long = "A".repeat((MAX_CHARACTER_CARD_FILE_BYTES + 2) / 3 * 4 + 4);
        let error = character_card_import_payload(&serde_json::json!({"file_base64":too_long}))
            .unwrap_err();
        assert!(error.to_string().contains("16 MiB"));
        let bytes = vec![0; MAX_CHARACTER_CARD_FILE_BYTES + 1];
        let encoded = base64::engine::general_purpose::STANDARD.encode(&bytes);
        assert!(encoded.len() <= (MAX_CHARACTER_CARD_FILE_BYTES + 2) / 3 * 4);
        let error =
            character_card_import_payload(&serde_json::json!({"file_base64":encoded})).unwrap_err();
        assert!(error.to_string().contains("16 MiB"));
    }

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
