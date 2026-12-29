//! `AppRuntime` command dispatch for all `theater_*` read/write IPC scopes.

use super::*;

fn dispatch_theater_get_mind_history(
    theater: &TheaterManager,
    payload: &Value,
) -> Result<Value> {
    let session_id = payload
        .get("sessionId")
        .or_else(|| payload.get("session_id"))
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim();
    if session_id.is_empty() {
        return Err(AppError::Parse(
            "theater_get_mind_history requires non-empty 'sessionId'".into(),
        ));
    }
    let leaf_id = payload
        .get("leafId")
        .or_else(|| payload.get("leaf_id"))
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty());
    let actor_id = payload
        .get("actorId")
        .or_else(|| payload.get("actor_id"))
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty());
    let director_mode = payload
        .get("directorMode")
        .or_else(|| payload.get("director_mode"))
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let cursor = payload
        .get("cursor")
        .and_then(Value::as_u64)
        .unwrap_or(0) as usize;
    let limit = payload
        .get("limit")
        .and_then(Value::as_u64)
        .unwrap_or(30) as usize;

    let page = theater.get_mind_history(
        session_id,
        leaf_id,
        actor_id,
        director_mode,
        cursor,
        limit,
    )?;
    serde_json::to_value(page).map_err(AppError::from)
}

fn dispatch_theater_review_mind_change(
    theater: &TheaterManager,
    payload: &Value,
) -> Result<Value> {
    let session_id = payload
        .get("sessionId")
        .or_else(|| payload.get("session_id"))
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim();
    if session_id.is_empty() {
        return Err(AppError::Parse(
            "theater_review_mind_change requires non-empty 'sessionId'".into(),
        ));
    }
    let leaf_id = payload
        .get("leafId")
        .or_else(|| payload.get("leaf_id"))
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty());
    let actor_id = payload
        .get("actorId")
        .or_else(|| payload.get("actor_id"))
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim();
    if actor_id.is_empty() {
        return Err(AppError::Parse(
            "theater_review_mind_change requires non-empty 'actorId'".into(),
        ));
    }
    let expected_revision = payload
        .get("expectedRevision")
        .or_else(|| payload.get("expected_revision"))
        .and_then(Value::as_u64)
        .ok_or_else(|| {
            AppError::Parse(
                "theater_review_mind_change requires numeric 'expectedRevision'".into(),
            )
        })?;
    let target_id = payload
        .get("targetId")
        .or_else(|| payload.get("target_id"))
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim();
    if target_id.is_empty() {
        return Err(AppError::Parse(
            "theater_review_mind_change requires non-empty 'targetId'".into(),
        ));
    }
    let raw_review_action = payload
        .get("reviewAction")
        .or_else(|| payload.get("review_action"))
        .cloned()
        .ok_or_else(|| {
            AppError::Parse(
                "theater_review_mind_change requires 'reviewAction' or 'review_action'".into(),
            )
        })?;
    let review_action: TheaterMindReviewAction = serde_json::from_value(raw_review_action)
        .map_err(|e| AppError::Parse(format!("Invalid theater_review_mind_change reviewAction: {e}")))?;
    let edited_text = payload
        .get("editedText")
        .or_else(|| payload.get("edited_text"))
        .and_then(Value::as_str)
        .map(ToOwned::to_owned);
    let reason = payload
        .get("reason")
        .and_then(Value::as_str)
        .map(ToOwned::to_owned);

    let result = theater.review_mind_change(
        session_id,
        leaf_id,
        actor_id,
        expected_revision,
        target_id,
        review_action,
        edited_text,
        reason,
    )?;
    serde_json::to_value(result).map_err(AppError::from)
}

pub(in crate::runtime) fn dispatch_theater_read_with_manager(
    theater: &TheaterManager,
    scope: &str,
    payload: &Value,
) -> Option<Result<Value>> {
    match scope {
        "theater_state" => {
            let slim = payload.get("slim").and_then(Value::as_bool).unwrap_or(false);
            let active_card_id = payload
                .get("activeCardId")
                .or_else(|| payload.get("active_card_id"))
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty());
            Some(theater.snapshot_with_options(slim, active_card_id))
        }
        "theater_card" => {
            let card_id = payload
                .get("cardId")
                .or_else(|| payload.get("card_id"))
                .and_then(Value::as_str)
                .unwrap_or("")
                .trim();
            if card_id.is_empty() {
                return Some(Err(AppError::Parse(
                    "theater_card requires non-empty 'cardId'".into(),
                )));
            }
            Some(theater.get_card_payload(card_id))
        }
        "theater_preset" => {
            let preset_id = payload
                .get("presetId")
                .or_else(|| payload.get("preset_id"))
                .and_then(Value::as_str)
                .unwrap_or("")
                .trim();
            if preset_id.is_empty() {
                return Some(Err(AppError::Parse(
                    "theater_preset requires non-empty 'presetId'".into(),
                )));
            }
            Some(theater.get_preset_payload(preset_id))
        }
        "theater_worldbook" => {
            let worldbook_id = payload
                .get("worldbookId")
                .or_else(|| payload.get("worldbook_id"))
                .and_then(Value::as_str)
                .unwrap_or("")
                .trim();
            if worldbook_id.is_empty() {
                return Some(Err(AppError::Parse(
                    "theater_worldbook requires non-empty 'worldbookId'".into(),
                )));
            }
            Some(theater.get_worldbook_payload(worldbook_id))
        }
        "theater_session" => {
            let session_id = payload
                .get("session_id")
                .or_else(|| payload.get("sessionId"))
                .and_then(Value::as_str)
                .unwrap_or("")
                .trim();
            if session_id.is_empty() {
                return Some(Err(AppError::Parse(
                    "theater_session requires non-empty 'session_id'".into(),
                )));
            }
            Some(theater.get_session_payload(session_id))
        }
        "theater_preset_storage" => {
            let preset_id = payload
                .get("preset_id")
                .or_else(|| payload.get("presetId"))
                .and_then(Value::as_str)
                .unwrap_or("")
                .trim();
            Some(
                theater
                    .get_preset_storage(preset_id)
                    .map(|entries| json!({ "presetId": preset_id, "entries": entries })),
            )
        }
        "theater_card_gallery_files" => {
            let card_id = payload
                .get("card_id")
                .or_else(|| payload.get("cardId"))
                .and_then(Value::as_str)
                .unwrap_or("")
                .trim();
            if card_id.is_empty() {
                return Some(Err(AppError::Parse(
                    "theater_card_gallery_files requires non-empty 'card_id'".into(),
                )));
            }
            Some(
                theater
                    .list_card_gallery_files(card_id)
                    .and_then(|scan| serde_json::to_value(scan).map_err(AppError::from)),
            )
        }
        "theater_discover_update_sources" => {
            let items = theater.discover_update_sources();
            Some(Ok(json!({ "items": items })))
        }
        "theater_tts_voices" => {
            let mut payload = crate::infra::providers::tts_kokoro_zh::kokoro_zh_voices_payload();
            if let Some(obj) = payload.as_object_mut() {
                obj.insert(
                    "indexTts25".into(),
                    crate::infra::providers::tts_indextts25::indextts25_voices_section(),
                );
            }
            Some(Ok(payload))
        }
        "theater_sync_status" => Some(theater.load_sync_config().map(|cfg| {
            json!({
                "ok": true,
                "deviceId": cfg.device_id,
                "config": cfg.to_public_json(),
                "localCounts": theater.sync_local_counts(),
            })
        })),
        "theater_get_mind_history" => {
            Some(dispatch_theater_get_mind_history(theater, payload))
        }
        "theater_get_card_world_laws" => {
            let card_id = payload
                .get("cardId")
                .or_else(|| payload.get("card_id"))
                .and_then(Value::as_str)
                .unwrap_or("")
                .trim();
            if card_id.is_empty() {
                return Some(Err(AppError::Parse(
                    "theater_get_card_world_laws requires non-empty 'card_id'".into(),
                )));
            }
            let session_id = payload
                .get("sessionId")
                .or_else(|| payload.get("session_id"))
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty());
            let budget_tier = payload
                .get("budgetTier")
                .or_else(|| payload.get("budget_tier"))
                .and_then(Value::as_str)
                .and_then(TheaterBudgetTier::from_str_opt);
            Some(theater.get_card_world_laws_with_options(card_id, session_id, budget_tier))
        }
        "theater_get_resource_ledger" => {
            let session_id = payload
                .get("sessionId")
                .or_else(|| payload.get("session_id"))
                .and_then(Value::as_str)
                .unwrap_or("")
                .trim();
            if session_id.is_empty() {
                return Some(Err(AppError::Parse(
                    "theater_get_resource_ledger requires non-empty 'session_id'".into(),
                )));
            }
            Some(theater.get_resource_ledger(session_id))
        }
        _ => None,
    }
}

impl crate::runtime::AppRuntime {
    pub(in crate::runtime) fn dispatch_theater_read(
        &self,
        scope: &str,
        command: &AppCommand,
    ) -> Option<Result<Value>> {
        dispatch_theater_read_with_manager(&self.theater, scope, &command.payload)
    }

    pub(in crate::runtime) async fn dispatch_theater_write(
        &self,
        action: &str,
        command: &AppCommand,
    ) -> Option<Result<Value>> {
        match action {
            "theater_import_card" => {
                let b64 = command
                    .payload
                    .get("content_base64")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .trim();
                if b64.is_empty() {
                    return Some(Err(AppError::Parse(
                        "theater_import_card requires 'content_base64'".into(),
                    )));
                }
                let decoded = match base64::engine::general_purpose::STANDARD.decode(b64) {
                    Ok(bytes) => bytes,
                    Err(e) => {
                        return Some(Err(AppError::Parse(format!(
                            "Invalid base64 card payload: {e}"
                        ))))
                    }
                };
                Some(
                    self.theater
                        .import_card_bytes(&decoded)
                        .and_then(|card| serde_json::to_value(card).map_err(AppError::from)),
                )
            }
            "theater_delete_card" => {
                let card_id = command
                    .payload
                    .get("card_id")
                    .and_then(Value::as_str)
                    .unwrap_or("");
                Some(
                    self.theater
                        .delete_card(card_id)
                        .map(|deleted| json!({ "deleted": deleted })),
                )
            }
            "theater_create_session" => {
                let card_id = command
                    .payload
                    .get("card_id")
                    .and_then(Value::as_str)
                    .unwrap_or(BUILTIN_ELAINA_CARD_ID);
                let title = command.payload.get("title").and_then(Value::as_str);
                let greeting_index = command
                    .payload
                    .get("greeting_index")
                    .and_then(Value::as_u64)
                    .map(|n| n as usize);
                Some(
                    self.theater
                        .create_session(card_id, title, greeting_index)
                        .and_then(|session| serialize_session_for_ipc(&session)),
                )
            }
            "theater_update_card_voice" => {
                let card_id = command
                    .payload
                    .get("card_id")
                    .and_then(Value::as_str)
                    .unwrap_or("");
                let voice_binding = command
                    .payload
                    .get("voice_binding")
                    .filter(|v| !v.is_null())
                    .map(|v| serde_json::from_value::<VoiceBinding>(v.clone()))
                    .transpose()
                    .map_err(|e| AppError::Parse(format!("Invalid voice_binding payload: {e}")));
                match voice_binding {
                    Ok(binding) => Some(
                        self.theater
                            .update_card_voice_binding(card_id, binding)
                            .and_then(|card| serde_json::to_value(card).map_err(AppError::from)),
                    ),
                    Err(e) => Some(Err(e)),
                }
            }
            "theater_set_card_preset_pref" => {
                let card_id = command
                    .payload
                    .get("cardId")
                    .or_else(|| command.payload.get("card_id"))
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .trim();
                let preset_id = command
                    .payload
                    .get("presetId")
                    .or_else(|| command.payload.get("preset_id"))
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .filter(|s| !s.is_empty());
                Some(
                    self.theater
                        .set_card_preset_pref(card_id, preset_id)
                        .map(|prefs| {
                            json!({
                                "ok": true,
                                "cardId": card_id,
                                "presetId": preset_id,
                                "cardPresetPrefs": prefs,
                            })
                        }),
                )
            }
            "theater_set_card_persona_pref" => {
                let card_id = command
                    .payload
                    .get("cardId")
                    .or_else(|| command.payload.get("card_id"))
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .trim();
                let persona_id = command
                    .payload
                    .get("personaId")
                    .or_else(|| command.payload.get("persona_id"))
                    .and_then(Value::as_str)
                    .map(ToOwned::to_owned);
                let user_name_override = command
                    .payload
                    .get("userNameOverride")
                    .or_else(|| command.payload.get("user_name_override"))
                    .and_then(Value::as_str)
                    .map(ToOwned::to_owned);
                let clear = command
                    .payload
                    .get("clear")
                    .and_then(Value::as_bool)
                    .unwrap_or(false);
                let apply_to_session_id = command
                    .payload
                    .get("applyToSessionId")
                    .or_else(|| command.payload.get("apply_to_session_id"))
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .filter(|s| !s.is_empty());
                Some(self.theater.set_card_persona_pref(
                    card_id,
                    persona_id,
                    user_name_override,
                    clear,
                    apply_to_session_id,
                ))
            }
            "theater_update_world_inference" => {
                let session_id = command
                    .payload
                    .get("sessionId")
                    .or_else(|| command.payload.get("session_id"))
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .trim();
                let enabled = match command.payload.get("enabled").and_then(Value::as_bool) {
                    Some(v) => v,
                    None => {
                        return Some(Err(AppError::Parse(
                            "theater_update_world_inference requires boolean 'enabled'".into(),
                        )));
                    }
                };
                Some(self.theater.update_world_inference(session_id, enabled))
            }
            "theater_set_card_world_rules" => {
                let card_id = command
                    .payload
                    .get("cardId")
                    .or_else(|| command.payload.get("card_id"))
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .trim();
                let rules_res = match command.payload.get("rules") {
                    Some(val) if !val.is_null() => {
                        serde_json::from_value::<Vec<WorldCuratedRule>>(val.clone()).map_err(|e| {
                            AppError::Parse(format!("Invalid world curated rules payload: {e}"))
                        })
                    }
                    _ => Ok(Vec::new()),
                };
                match rules_res {
                    Ok(rules) => Some(self.theater.set_card_world_rules(card_id, rules)),
                    Err(e) => Some(Err(e)),
                }
            }
            "theater_get_card_world_laws" => {
                let card_id = command
                    .payload
                    .get("cardId")
                    .or_else(|| command.payload.get("card_id"))
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .trim();
                if card_id.is_empty() {
                    return Some(Err(AppError::Parse(
                        "theater_get_card_world_laws requires non-empty 'card_id'".into(),
                    )));
                }
                let session_id = command
                    .payload
                    .get("sessionId")
                    .or_else(|| command.payload.get("session_id"))
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .filter(|s| !s.is_empty());
                let budget_tier = command
                    .payload
                    .get("budgetTier")
                    .or_else(|| command.payload.get("budget_tier"))
                    .and_then(Value::as_str)
                    .and_then(TheaterBudgetTier::from_str_opt);
                Some(
                    self.theater
                        .get_card_world_laws_with_options(card_id, session_id, budget_tier),
                )
            }
            "theater_distill_card_world_laws" => {
                let card_id = command
                    .payload
                    .get("cardId")
                    .or_else(|| command.payload.get("card_id"))
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .trim();
                if card_id.is_empty() {
                    return Some(Err(AppError::Parse(
                        "theater_distill_card_world_laws requires non-empty 'card_id'".into(),
                    )));
                }
                let session_id = command
                    .payload
                    .get("sessionId")
                    .or_else(|| command.payload.get("session_id"))
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .filter(|s| !s.is_empty());
                let force_refresh = command
                    .payload
                    .get("forceRefresh")
                    .or_else(|| command.payload.get("force_refresh"))
                    .and_then(Value::as_bool)
                    .unwrap_or(false);
                let budget_tier = command
                    .payload
                    .get("budgetTier")
                    .or_else(|| command.payload.get("budget_tier"))
                    .and_then(Value::as_str)
                    .and_then(TheaterBudgetTier::from_str_opt);
                let config = self.current_runtime_config();
                Some(
                    self.theater
                        .distill_card_world_laws_with_tier(
                            card_id,
                            session_id,
                            force_refresh,
                            budget_tier,
                            &config,
                        )
                        .await,
                )
            }
            "theater_save_card_world_laws" => {
                let card_id = command
                    .payload
                    .get("cardId")
                    .or_else(|| command.payload.get("card_id"))
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .trim();
                if card_id.is_empty() {
                    return Some(Err(AppError::Parse(
                        "theater_save_card_world_laws requires non-empty 'card_id'".into(),
                    )));
                }
                let laws_res = match command.payload.get("laws") {
                    Some(val) if !val.is_null() => {
                        serde_json::from_value::<Vec<crate::domain::stage::WorldLawItem>>(
                            val.clone(),
                        )
                        .map_err(|e| {
                            AppError::Parse(format!("Invalid theater_save_card_world_laws payload: {e}"))
                        })
                    }
                    _ => Ok(Vec::new()),
                };
                match laws_res {
                    Ok(laws) => Some(self.theater.save_card_world_laws(card_id, laws)),
                    Err(e) => Some(Err(e)),
                }
            }
            "theater_get_resource_ledger" => {
                let session_id = command
                    .payload
                    .get("sessionId")
                    .or_else(|| command.payload.get("session_id"))
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .trim();
                if session_id.is_empty() {
                    return Some(Err(AppError::Parse(
                        "theater_get_resource_ledger requires non-empty 'session_id'".into(),
                    )));
                }
                Some(self.theater.get_resource_ledger(session_id))
            }
            "theater_apply_ledger_op" => {
                let session_id = command
                    .payload
                    .get("sessionId")
                    .or_else(|| command.payload.get("session_id"))
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .trim();
                if session_id.is_empty() {
                    return Some(Err(AppError::Parse(
                        "theater_apply_ledger_op requires non-empty 'session_id'".into(),
                    )));
                }
                let receipt_id = command
                    .payload
                    .get("receiptId")
                    .or_else(|| command.payload.get("receipt_id"))
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .trim()
                    .to_string();
                if receipt_id.is_empty() {
                    return Some(Err(AppError::Parse(
                        "theater_apply_ledger_op requires non-empty 'receipt_id'".into(),
                    )));
                }
                let raw_op = match command.payload.get("op") {
                    Some(val) if !val.is_null() => val.clone(),
                    _ => {
                        return Some(Err(AppError::Parse(
                            "theater_apply_ledger_op requires 'op'".into(),
                        )));
                    }
                };
                let parsed_op = serde_json::from_value::<crate::domain::stage::LedgerOp>(raw_op)
                    .map_err(|e| {
                        AppError::Parse(format!("Invalid theater_apply_ledger_op 'op' payload: {e}"))
                    });
                let note = command
                    .payload
                    .get("note")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .trim()
                    .to_string();
                match parsed_op {
                    Ok(op) => Some(self.theater.apply_ledger_op(session_id, receipt_id, op, note)),
                    Err(e) => Some(Err(e)),
                }
            }
            "theater_upsert_resource_account" => {
                let session_id = command
                    .payload
                    .get("sessionId")
                    .or_else(|| command.payload.get("session_id"))
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .trim();
                if session_id.is_empty() {
                    return Some(Err(AppError::Parse(
                        "theater_upsert_resource_account requires non-empty 'sessionId'".into(),
                    )));
                }
                let label = command
                    .payload
                    .get("label")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .trim()
                    .to_string();
                if label.is_empty() {
                    return Some(Err(AppError::Parse(
                        "theater_upsert_resource_account requires non-empty 'label'".into(),
                    )));
                }
                let unit = command
                    .payload
                    .get("unit")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .trim()
                    .to_string();
                if unit.is_empty() {
                    return Some(Err(AppError::Parse(
                        "theater_upsert_resource_account requires non-empty 'unit'".into(),
                    )));
                }
                let account_id = command
                    .payload
                    .get("accountId")
                    .or_else(|| command.payload.get("account_id"))
                    .or_else(|| command.payload.get("id"))
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(ToOwned::to_owned)
                    .unwrap_or_else(|| new_protocol_id("acct"));
                let scale = command
                    .payload
                    .get("scale")
                    .and_then(Value::as_u64)
                    .map(|v| (v as u8).min(6))
                    .unwrap_or(0);
                let balance = match command.payload.get("balance") {
                    Some(Value::Object(_)) => {
                        match serde_json::from_value::<crate::domain::stage::LedgerQuantityState>(
                            command.payload["balance"].clone(),
                        ) {
                            Ok(q) => q,
                            Err(e) => {
                                return Some(Err(AppError::Parse(format!(
                                    "Invalid balance payload: {e}"
                                ))));
                            }
                        }
                    }
                    Some(Value::Number(num)) => {
                        let amount = if let Some(i) = num.as_i64() {
                            i
                        } else if let Some(f) = num.as_f64() {
                            let factor = 10_f64.powi(scale as i32);
                            (f * factor).round() as i64
                        } else {
                            return Some(Err(AppError::Parse("Invalid numeric balance".into())));
                        };
                        crate::domain::stage::LedgerQuantityState::Known { amount, scale }
                    }
                    Some(Value::Null) | None => {
                        crate::domain::stage::LedgerQuantityState::Unknown
                    }
                    _ => {
                        return Some(Err(AppError::Parse(
                            "Invalid 'balance' type (expected number or quantity object)".into(),
                        )));
                    }
                };
                let shortage_threshold = command
                    .payload
                    .get("shortageThreshold")
                    .or_else(|| command.payload.get("shortage_threshold"))
                    .and_then(Value::as_i64);
                let owner_actor_id = command
                    .payload
                    .get("ownerActorId")
                    .or_else(|| command.payload.get("owner_actor_id"))
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .filter(|s| !s.is_empty());
                let receipt_id = command
                    .payload
                    .get("receiptId")
                    .or_else(|| command.payload.get("receipt_id"))
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(ToOwned::to_owned)
                    .unwrap_or_else(|| new_protocol_id("upsert_acct"));
                let note = match owner_actor_id {
                    Some(actor) => format!("账户「{label}」（归属：{actor}）"),
                    None => format!("账户「{label}」"),
                };
                let op = crate::domain::stage::LedgerOp::UpsertResource {
                    id: account_id.clone(),
                    label,
                    unit,
                    scale,
                    owner: crate::domain::stage::LedgerOwner::TheaterManaged,
                    balance,
                    shortage_threshold,
                };
                Some(self.theater.apply_ledger_op(session_id, receipt_id, op, note).map(
                    |mut val| {
                        let account = val
                            .pointer("/summary/resources")
                            .and_then(Value::as_array)
                            .and_then(|arr| {
                                arr.iter().find(|r| {
                                    r.get("id")
                                        .and_then(Value::as_str)
                                        .is_some_and(|id| id.eq_ignore_ascii_case(&account_id))
                                })
                            })
                            .cloned()
                            .unwrap_or(Value::Null);
                        let applied = val
                            .get("appliedNew")
                            .and_then(Value::as_bool)
                            .unwrap_or(false);
                        if let Some(obj) = val.as_object_mut() {
                            obj.insert("ok".into(), Value::Bool(true));
                            obj.insert("applied".into(), Value::Bool(applied));
                            obj.insert("account".into(), account);
                        }
                        val
                    },
                ))
            }
            "theater_upsert_obligation" => {
                let session_id = command
                    .payload
                    .get("sessionId")
                    .or_else(|| command.payload.get("session_id"))
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .trim();
                if session_id.is_empty() {
                    return Some(Err(AppError::Parse(
                        "theater_upsert_obligation requires non-empty 'sessionId'".into(),
                    )));
                }
                let receipt_id = command
                    .payload
                    .get("receiptId")
                    .or_else(|| command.payload.get("receipt_id"))
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(ToOwned::to_owned)
                    .unwrap_or_else(|| new_protocol_id("upsert_ob"));
                let note = command
                    .payload
                    .get("note")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .trim()
                    .to_string();
                let mut raw_op = command
                    .payload
                    .get("op")
                    .cloned()
                    .unwrap_or_else(|| command.payload.clone());
                if let Some(obj) = raw_op.as_object_mut() {
                    obj.insert("op".into(), Value::String("upsert_obligation".into()));
                    if !obj.contains_key("id") {
                        obj.insert("id".into(), Value::String(new_protocol_id("ob")));
                    }
                }
                let parsed_op = serde_json::from_value::<crate::domain::stage::LedgerOp>(raw_op)
                    .map_err(|e| {
                        AppError::Parse(format!("Invalid theater_upsert_obligation payload: {e}"))
                    });
                match parsed_op {
                    Ok(op) => Some(self.theater.apply_ledger_op(session_id, receipt_id, op, note).map(
                        |mut val| {
                            if let Some(obj) = val.as_object_mut() {
                                obj.insert("ok".into(), Value::Bool(true));
                            }
                            val
                        },
                    )),
                    Err(e) => Some(Err(e)),
                }
            }
            "theater_set_card_render_mode" => {
                let card_id = command
                    .payload
                    .get("card_id")
                    .and_then(Value::as_str)
                    .unwrap_or("");
                let parsed_mode = command
                    .payload
                    .get("render_mode")
                    .cloned()
                    .ok_or_else(|| AppError::Parse("Missing render_mode payload".into()))
                    .and_then(|v| {
                        serde_json::from_value::<TheaterRenderMode>(v)
                            .map_err(|e| AppError::Parse(format!("Invalid render_mode payload: {e}")))
                    });
                match parsed_mode {
                    Ok(mode) => Some(self.theater.set_card_render_mode(card_id, mode).map(
                        |prefs| {
                            json!({
                                "cardId": card_id,
                                "renderMode": mode,
                                "cardRenderModePrefs": prefs,
                            })
                        },
                    )),
                    Err(e) => Some(Err(e)),
                }
            }
            "theater_set_card_gallery_dir" => {
                let card_id = command
                    .payload
                    .get("card_id")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .trim();
                let dir_path = command
                    .payload
                    .get("dir_path")
                    .and_then(Value::as_str)
                    .map(ToOwned::to_owned);
                Some(
                    self.theater
                        .set_card_gallery_dir(card_id, dir_path)
                        .and_then(|scan| serde_json::to_value(scan).map_err(AppError::from)),
                )
            }
            "theater_open_card_gallery_dir" => {
                let card_id = command
                    .payload
                    .get("card_id")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .trim();
                Some(
                    self.theater
                        .open_card_gallery_dir(card_id)
                        .map(|dir| json!({ "directory": dir })),
                )
            }
            "theater_download_card_gallery_images" => {
                let card_id = command
                    .payload
                    .get("card_id")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .trim()
                    .to_string();
                let urls: Vec<String> = command
                    .payload
                    .get("urls")
                    .and_then(Value::as_array)
                    .map(|arr| {
                        arr.iter()
                            .filter_map(Value::as_str)
                            .map(ToOwned::to_owned)
                            .collect()
                    })
                    .unwrap_or_default();
                if card_id.is_empty() {
                    return Some(Err(AppError::Parse(
                        "theater_download_card_gallery_images requires non-empty 'card_id'".into(),
                    )));
                }
                Some(
                    self.theater
                        .download_card_gallery_images(&card_id, urls)
                        .await
                        .and_then(|rep| serde_json::to_value(rep).map_err(AppError::from)),
                )
            }
            "theater_set_typography_guide" => {
                let enabled = command
                    .payload
                    .get("enabled")
                    .and_then(Value::as_bool)
                    .unwrap_or(false);
                Some(
                    self.theater
                        .set_typography_guide(enabled)
                        .map(|v| json!({ "injectTypographyGuide": v })),
                )
            }
            "theater_audio_lease" => {
                let mode = command
                    .payload
                    .get("mode")
                    .and_then(Value::as_str)
                    .unwrap_or("acquire");
                if mode == "release" {
                    let token = command
                        .payload
                        .get("token")
                        .and_then(Value::as_u64)
                        .unwrap_or(0);
                    let released = self.theater.release_audio_lease(token);
                    Some(Ok(json!({ "released": released, "activeSurface": self.theater.audio_lease.active_surface() })))
                } else {
                    let token = self.theater.acquire_audio_lease();
                    Some(Ok(json!({ "token": token, "activeSurface": self.theater.audio_lease.active_surface() })))
                }
            }
            "theater_delete_session" => {
                let session_id = command
                    .payload
                    .get("session_id")
                    .and_then(Value::as_str)
                    .unwrap_or("");
                Some(
                    self.theater
                        .delete_session(session_id)
                        .map(|deleted| json!({ "deleted": deleted })),
                )
            }
            "theater_update_settings" => {
                let session_id = command
                    .payload
                    .get("session_id")
                    .and_then(Value::as_str)
                    .unwrap_or("");
                let memory_scope = command
                    .payload
                    .get("memory_scope")
                    .and_then(|v| serde_json::from_value::<MemoryScope>(v.clone()).ok());
                let flowback_opt_in = command
                    .payload
                    .get("flowback_opt_in")
                    .and_then(Value::as_bool);
                let preset_id = command
                    .payload
                    .get("preset_id")
                    .map(|v| v.as_str().map(ToOwned::to_owned));
                let worldbook_ids = command
                    .payload
                    .get("worldbook_ids")
                    .and_then(|v| serde_json::from_value::<Vec<String>>(v.clone()).ok());
                let provider_override = command
                    .payload
                    .get("provider_override")
                    .map(|v| v.as_str().map(ToOwned::to_owned));
                let model_override = command
                    .payload
                    .get("model_override")
                    .map(|v| v.as_str().map(ToOwned::to_owned));
                let persona_id = command
                    .payload
                    .get("persona_id")
                    .map(|v| v.as_str().map(ToOwned::to_owned));
                let user_name_override = command
                    .payload
                    .get("user_name_override")
                    .map(|v| v.as_str().map(ToOwned::to_owned));
                let author_note = command
                    .payload
                    .get("author_note")
                    .and_then(Value::as_str)
                    .map(ToOwned::to_owned);
                let author_note_depth = command
                    .payload
                    .get("author_note_depth")
                    .and_then(Value::as_u64)
                    .map(|d| d as usize);
                let author_note_role = command
                    .payload
                    .get("author_note_role")
                    .and_then(|v| serde_json::from_value::<PromptRole>(v.clone()).ok());
                let scene_constraints = command
                    .payload
                    .get("scene_constraints")
                    .or_else(|| command.payload.get("sceneConstraints"))
                    .and_then(|v| serde_json::from_value::<Vec<String>>(v.clone()).ok());
                let story_summary = command
                    .payload
                    .get("story_summary")
                    .and_then(Value::as_str)
                    .map(ToOwned::to_owned);
                let compaction = command
                    .payload
                    .get("compaction")
                    .and_then(|v| serde_json::from_value::<TheaterCompactionSettings>(v.clone()).ok());
                let stream_output = command
                    .payload
                    .get("stream_output")
                    .and_then(Value::as_bool);
                let drawing = command
                    .payload
                    .get("drawing")
                    .and_then(|v| serde_json::from_value::<TheaterDrawingConfig>(v.clone()).ok());
                let play_mode = command
                    .payload
                    .get("playMode")
                    .or_else(|| command.payload.get("play_mode"))
                    .and_then(Value::as_str)
                    .and_then(TheaterPlayMode::from_str_opt);
                let budget_tier = command
                    .payload
                    .get("budgetTier")
                    .or_else(|| command.payload.get("budget_tier"))
                    .and_then(Value::as_str)
                    .and_then(TheaterBudgetTier::from_str_opt);
                let title = command
                    .payload
                    .get("title")
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(ToOwned::to_owned);
                let has_narrative_meta = persona_id.is_some()
                    || user_name_override.is_some()
                    || author_note.is_some()
                    || author_note_depth.is_some()
                    || author_note_role.is_some()
                    || story_summary.is_some();
                let res = self
                    .theater
                    .update_session_settings(
                        session_id,
                        memory_scope,
                        flowback_opt_in,
                        preset_id,
                        worldbook_ids,
                        provider_override,
                        model_override,
                    )
                    .and_then(|session| {
                        if let Some(new_title) = title {
                            self.theater.rename_session(session_id, &new_title)
                        } else {
                            Ok(session)
                        }
                    })
                    .and_then(|session| {
                        if has_narrative_meta {
                            self.theater.update_session_narrative_meta(
                                session_id,
                                persona_id,
                                user_name_override,
                                author_note,
                                author_note_depth,
                                author_note_role,
                                story_summary,
                            )
                        } else {
                            Ok(session)
                        }
                    })
                    .and_then(|session| {
                        if let Some(constraints) = scene_constraints {
                            self.theater
                                .update_session_scene_constraints(session_id, constraints)
                        } else {
                            Ok(session)
                        }
                    })
                    .and_then(|session| {
                        if let Some(comp) = compaction {
                            self.theater.update_session_compaction(session_id, comp)
                        } else {
                            Ok(session)
                        }
                    })
                    .and_then(|session| {
                        if let Some(so) = stream_output {
                            self.theater.update_session_stream_output(session_id, so)
                        } else {
                            Ok(session)
                        }
                    })
                    .and_then(|session| {
                        if let Some(dr) = drawing {
                            self.theater.update_session_drawing(session_id, dr)
                        } else {
                            Ok(session)
                        }
                    })
                    .and_then(|session| {
                        if play_mode.is_some() || budget_tier.is_some() {
                            self.theater.update_session_play_mode_and_budget(
                                session_id,
                                play_mode,
                                budget_tier,
                            )
                        } else {
                            Ok(session)
                        }
                    })
                    .and_then(|session| serialize_session_for_ipc(&session));
                Some(res)
            }
            "theater_save_persona" => {
                let raw = command.payload.get("persona").cloned().unwrap_or(Value::Null);
                Some(
                    serde_json::from_value::<UserPersona>(raw)
                        .map_err(|e| AppError::Parse(format!("无效的玩家人设格式: {e}")))
                        .and_then(|persona| self.theater.save_persona(persona))
                        .and_then(|saved| serde_json::to_value(saved).map_err(AppError::from)),
                )
            }
            "theater_delete_persona" => {
                let persona_id = command
                    .payload
                    .get("persona_id")
                    .and_then(Value::as_str)
                    .unwrap_or("");
                Some(
                    self.theater
                        .delete_persona(persona_id)
                        .map(|deleted| json!({ "deleted": deleted })),
                )
            }
            "theater_set_default_persona" => {
                let persona_id = command
                    .payload
                    .get("persona_id")
                    .and_then(Value::as_str)
                    .unwrap_or("");
                Some(
                    self.theater
                        .set_default_persona(persona_id)
                        .map(|id| json!({ "defaultPersonaId": id })),
                )
            }
            "theater_summarize_session" => {
                let session_id = command
                    .payload
                    .get("session_id")
                    .and_then(Value::as_str)
                    .unwrap_or("");
                let config = self.current_runtime_config();
                Some(self.theater.summarize_session(session_id, &config).await)
            }
            "theater_update_persona_analyzer" => {
                let session_id = command
                    .payload
                    .get("sessionId")
                    .or_else(|| command.payload.get("session_id"))
                    .and_then(Value::as_str)
                    .unwrap_or("");
                let enabled = command.payload.get("enabled").and_then(Value::as_bool);
                let init_default = command
                    .payload
                    .get("initDefault")
                    .or_else(|| command.payload.get("init_default"))
                    .and_then(Value::as_bool)
                    .unwrap_or(false);
                let template_id = command
                    .payload
                    .get("templateId")
                    .or_else(|| command.payload.get("template_id"))
                    .and_then(Value::as_str);
                let import_ruby_json = command
                    .payload
                    .get("importRubyJson")
                    .or_else(|| command.payload.get("import_ruby_json"))
                    .and_then(Value::as_str);
                let parsed_cfg = command
                    .payload
                    .get("config")
                    .filter(|v| !v.is_null())
                    .map(|v| {
                        serde_json::from_value::<TheaterPersonaAnalyzerConfig>(v.clone())
                            .map_err(|e| AppError::Parse(format!("Invalid persona analyzer config: {e}")))
                    })
                    .transpose();
                match parsed_cfg {
                    Ok(cfg) => Some(
                        self.theater
                            .update_persona_analyzer(
                                session_id,
                                enabled,
                                cfg,
                                init_default,
                                template_id,
                                import_ruby_json,
                            )
                            .and_then(|session| {
                                Ok(json!({ "ok": true, "session": serialize_session_for_ipc(&session)? }))
                            }),
                    ),
                    Err(err) => Some(Err(err)),
                }
            }
            "theater_run_persona_analyzer" => {
                let session_id = command
                    .payload
                    .get("sessionId")
                    .or_else(|| command.payload.get("session_id"))
                    .and_then(Value::as_str)
                    .unwrap_or("");
                let task_id = command
                    .payload
                    .get("taskId")
                    .or_else(|| command.payload.get("task_id"))
                    .and_then(Value::as_str);
                let config = self.current_runtime_config();
                Some(
                    self.theater
                        .run_persona_analyzer(session_id, task_id, &config, &self.event_bus)
                        .await,
                )
            }
            "theater_ruby_read" => {
                let session_id = command
                    .payload
                    .get("sessionId")
                    .or_else(|| command.payload.get("session_id"))
                    .and_then(Value::as_str)
                    .unwrap_or("");
                let node_id = command
                    .payload
                    .get("nodeId")
                    .or_else(|| command.payload.get("node_id"))
                    .and_then(Value::as_str);
                let key = command
                    .payload
                    .get("key")
                    .and_then(Value::as_str)
                    .unwrap_or("");
                Some(self.theater.ruby_read(session_id, node_id, key).await)
            }
            "theater_ruby_run" => {
                let session_id = command
                    .payload
                    .get("sessionId")
                    .or_else(|| command.payload.get("session_id"))
                    .and_then(Value::as_str)
                    .unwrap_or("");
                let node_id = command
                    .payload
                    .get("nodeId")
                    .or_else(|| command.payload.get("node_id"))
                    .and_then(Value::as_str);
                let task = command
                    .payload
                    .get("task")
                    .and_then(Value::as_str)
                    .unwrap_or("");
                let config = self.current_runtime_config();
                Some(
                    self.theater
                        .ruby_run_single_task(session_id, node_id, task, &config, &self.event_bus)
                        .await,
                )
            }
            "theater_cancel_persona_analyzer" | "theater_cancel_sidecar" => {
                let session_id = command
                    .payload
                    .get("sessionId")
                    .or_else(|| command.payload.get("session_id"))
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .trim();
                let cancelled = self.theater.cancel_persona_analyzer(session_id);
                if cancelled {
                    persona_analyzer::emit_persona_analyzer_event(
                        &self.event_bus,
                        session_id,
                        "cancelled",
                        None,
                        Some(sidecar_llm::SIDECAR_CANCELLED_ERR_MARKER),
                    );
                }
                Some(Ok(json!({
                    "ok": true,
                    "cancelled": cancelled,
                    "sessionId": session_id,
                })))
            }
            "theater_get_mind_history" => Some(dispatch_theater_get_mind_history(
                &self.theater,
                &command.payload,
            )),
            "theater_review_mind_change" => Some(dispatch_theater_review_mind_change(
                &self.theater,
                &command.payload,
            )),
            "theater_update_universal_status" => {
                let session_id = command
                    .payload
                    .get("sessionId")
                    .or_else(|| command.payload.get("session_id"))
                    .and_then(Value::as_str)
                    .unwrap_or("");
                let cfg_obj = command.payload.get("config").and_then(Value::as_object);
                let enabled = command
                    .payload
                    .get("enabled")
                    .or_else(|| cfg_obj.and_then(|c| c.get("enabled")))
                    .and_then(Value::as_bool);
                let parsed_theme = command
                    .payload
                    .get("theme")
                    .or_else(|| cfg_obj.and_then(|c| c.get("theme")))
                    .filter(|v| !v.is_null())
                    .map(|v| {
                        serde_json::from_value::<TheaterUniversalTheme>(v.clone())
                            .map_err(|e| AppError::Parse(format!("Invalid universal status theme: {e}")))
                    })
                    .transpose();
                let parsed_mode = command
                    .payload
                    .get("updateMode")
                    .or_else(|| command.payload.get("update_mode"))
                    .or_else(|| cfg_obj.and_then(|c| c.get("updateMode").or_else(|| c.get("update_mode"))))
                    .filter(|v| !v.is_null())
                    .map(|v| {
                        serde_json::from_value::<TheaterUniversalStatusUpdateMode>(v.clone())
                            .map_err(|e| AppError::Parse(format!("Invalid universal status updateMode: {e}")))
                    })
                    .transpose();
                let provider_override = command
                    .payload
                    .get("providerOverride")
                    .or_else(|| command.payload.get("provider_override"))
                    .or_else(|| cfg_obj.and_then(|c| c.get("providerOverride").or_else(|| c.get("provider_override"))))
                    .map(|v| v.as_str().map(ToOwned::to_owned));
                let model_override = command
                    .payload
                    .get("modelOverride")
                    .or_else(|| command.payload.get("model_override"))
                    .or_else(|| cfg_obj.and_then(|c| c.get("modelOverride").or_else(|| c.get("model_override"))))
                    .map(|v| v.as_str().map(ToOwned::to_owned));
                let inject_d2_projection = command
                    .payload
                    .get("injectD2Projection")
                    .or_else(|| command.payload.get("inject_d2_projection"))
                    .or_else(|| cfg_obj.and_then(|c| c.get("injectD2Projection").or_else(|| c.get("inject_d2_projection"))))
                    .and_then(Value::as_bool);
                let custom_map_image_path = command
                    .payload
                    .get("customMapImagePath")
                    .or_else(|| command.payload.get("custom_map_image_path"))
                    .or_else(|| cfg_obj.and_then(|c| c.get("customMapImagePath").or_else(|| c.get("custom_map_image_path"))))
                    .map(|v| v.as_str().map(ToOwned::to_owned));
                let parsed_perspective_mode = command
                    .payload
                    .get("perspectiveMode")
                    .or_else(|| command.payload.get("perspective_mode"))
                    .or_else(|| {
                        cfg_obj.and_then(|c| {
                            c.get("perspectiveMode")
                                .or_else(|| c.get("perspective_mode"))
                        })
                    })
                    .filter(|v| !v.is_null())
                    .map(|v| {
                        serde_json::from_value::<TheaterNarrativePerspectiveMode>(v.clone())
                            .map_err(|e| {
                                AppError::Parse(format!(
                                    "Invalid universal status perspectiveMode: {e}"
                                ))
                            })
                    })
                    .transpose();
                let parsed_state = command
                    .payload
                    .get("stateOverride")
                    .or_else(|| command.payload.get("state_override"))
                    .or_else(|| command.payload.get("worldState"))
                    .or_else(|| command.payload.get("world_state"))
                    .filter(|v| !v.is_null())
                    .map(|v| {
                        serde_json::from_value::<TheaterUniversalWorldState>(v.clone())
                            .map_err(|e| AppError::Parse(format!("Invalid universal worldState payload: {e}")))
                    })
                    .transpose();
                let target_node_id = command
                    .payload
                    .get("nodeId")
                    .or_else(|| command.payload.get("node_id"))
                    .or_else(|| command.payload.get("targetNodeId"))
                    .or_else(|| command.payload.get("target_node_id"))
                    .and_then(Value::as_str);
                match (parsed_theme, parsed_mode, parsed_perspective_mode, parsed_state) {
                    (Ok(theme), Ok(update_mode), Ok(perspective_mode), Ok(state_override)) => Some(
                        self.theater
                            .update_universal_status_with_map_image(
                                session_id,
                                enabled,
                                theme,
                                update_mode,
                                provider_override,
                                model_override,
                                inject_d2_projection,
                                custom_map_image_path,
                                perspective_mode,
                                state_override,
                                target_node_id,
                            )
                            .and_then(|session| {
                                Ok(json!({ "ok": true, "session": serialize_session_for_ipc(&session)? }))
                            }),
                    ),
                    (Err(e), _, _, _) | (_, Err(e), _, _) | (_, _, Err(e), _) | (_, _, _, Err(e)) => {
                        Some(Err(e))
                    }
                }
            }
            "theater_run_universal_status" => {
                let session_id = command
                    .payload
                    .get("sessionId")
                    .or_else(|| command.payload.get("session_id"))
                    .and_then(Value::as_str)
                    .unwrap_or("");
                let node_id = command
                    .payload
                    .get("nodeId")
                    .or_else(|| command.payload.get("node_id"))
                    .or_else(|| command.payload.get("targetNodeId"))
                    .or_else(|| command.payload.get("target_node_id"))
                    .and_then(Value::as_str);
                let config = self.current_runtime_config();
                Some(
                    self.theater
                        .run_universal_status_for_node(session_id, node_id, &config, &self.event_bus)
                        .await,
                )
            }
            "theater_update_persona_dossier_entry" => {
                let session_id = command
                    .payload
                    .get("sessionId")
                    .or_else(|| command.payload.get("session_id"))
                    .and_then(Value::as_str)
                    .unwrap_or("");
                let entry_id = command
                    .payload
                    .get("entryId")
                    .or_else(|| command.payload.get("entry_id"))
                    .and_then(Value::as_str)
                    .unwrap_or("");
                let title = command
                    .payload
                    .get("title")
                    .and_then(Value::as_str)
                    .map(ToOwned::to_owned);
                let content = command
                    .payload
                    .get("content")
                    .and_then(Value::as_str)
                    .map(ToOwned::to_owned);
                let group = command
                    .payload
                    .get("group")
                    .and_then(Value::as_str)
                    .map(ToOwned::to_owned);
                let enabled = command.payload.get("enabled").and_then(Value::as_bool);
                let constant = command.payload.get("constant").and_then(Value::as_bool);
                let extra_keys = command
                    .payload
                    .get("extraKeys")
                    .or_else(|| command.payload.get("extra_keys"))
                    .and_then(Value::as_array)
                    .map(|arr| {
                        arr.iter()
                            .filter_map(Value::as_str)
                            .map(ToOwned::to_owned)
                            .collect::<Vec<_>>()
                    });
                let delete = command
                    .payload
                    .get("delete")
                    .and_then(Value::as_bool)
                    .unwrap_or(false);
                Some(
                    self.theater
                        .update_persona_dossier_entry(
                            session_id,
                            entry_id,
                            title,
                            content,
                            group,
                            enabled,
                            constant,
                            extra_keys,
                            delete,
                        )
                        .and_then(|session| {
                            Ok(json!({ "ok": true, "session": serialize_session_for_ipc(&session)? }))
                        }),
                )
            }
            "theater_archive_batch" => {
                let session_id = command
                    .payload
                    .get("session_id")
                    .and_then(Value::as_str)
                    .unwrap_or("");
                let batch_size = command
                    .payload
                    .get("batch_size")
                    .and_then(Value::as_u64)
                    .map(|v| v as usize);
                let keep_recent = command
                    .payload
                    .get("keep_recent")
                    .and_then(Value::as_u64)
                    .map(|v| v as usize);
                let config = self.current_runtime_config();
                Some(
                    self.theater
                        .archive_batch(session_id, batch_size, keep_recent, &config)
                        .await,
                )
            }
            "theater_consolidate_chronicles" => {
                let session_id = command
                    .payload
                    .get("session_id")
                    .and_then(Value::as_str)
                    .unwrap_or("");
                let config = self.current_runtime_config();
                Some(
                    self.theater
                        .consolidate_chronicles(session_id, &config)
                        .await,
                )
            }
            "theater_update_chronicle" => {
                let session_id = command
                    .payload
                    .get("session_id")
                    .and_then(Value::as_str)
                    .unwrap_or("");
                let chronicle_id = command
                    .payload
                    .get("chronicle_id")
                    .and_then(Value::as_str)
                    .unwrap_or("");
                let title = command
                    .payload
                    .get("title")
                    .and_then(Value::as_str)
                    .map(ToOwned::to_owned);
                let content = command
                    .payload
                    .get("content")
                    .and_then(Value::as_str)
                    .map(ToOwned::to_owned);
                let hide_covered_turns = command
                    .payload
                    .get("hide_covered_turns")
                    .and_then(Value::as_bool);
                let enabled = command.payload.get("enabled").and_then(Value::as_bool);
                Some(
                    self.theater
                        .update_chronicle(
                            session_id,
                            chronicle_id,
                            title,
                            content,
                            hide_covered_turns,
                            enabled,
                        )
                        .and_then(|s| serialize_session_for_ipc(&s)),
                )
            }
            "theater_delete_chronicle" => {
                let session_id = command
                    .payload
                    .get("session_id")
                    .and_then(Value::as_str)
                    .unwrap_or("");
                let chronicle_id = command
                    .payload
                    .get("chronicle_id")
                    .and_then(Value::as_str)
                    .unwrap_or("");
                Some(
                    self.theater
                        .delete_chronicle(session_id, chronicle_id)
                        .and_then(|s| serialize_session_for_ipc(&s)),
                )
            }
            "theater_promote_chronicle_to_worldbook" => {
                let session_id = command
                    .payload
                    .get("session_id")
                    .and_then(Value::as_str)
                    .unwrap_or("");
                let chronicle_id = command
                    .payload
                    .get("chronicle_id")
                    .and_then(Value::as_str)
                    .unwrap_or("");
                let entry_name = command
                    .payload
                    .get("entry_name")
                    .and_then(Value::as_str)
                    .map(ToOwned::to_owned);
                let keys = command
                    .payload
                    .get("keys")
                    .and_then(Value::as_array)
                    .map(|arr| {
                        arr.iter()
                            .filter_map(Value::as_str)
                            .map(ToOwned::to_owned)
                            .collect::<Vec<_>>()
                    });
                Some(self.theater.promote_chronicle_to_worldbook(
                    session_id,
                    chronicle_id,
                    entry_name,
                    keys,
                ))
            }
            "theater_set_preset_storage" => {
                let preset_id = command
                    .payload
                    .get("preset_id")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .trim();
                let entries: BTreeMap<String, String> = command
                    .payload
                    .get("entries")
                    .and_then(|v| serde_json::from_value(v.clone()).ok())
                    .unwrap_or_default();
                Some(
                    self.theater
                        .set_preset_storage(preset_id, entries)
                        .map(|saved| json!({ "presetId": preset_id, "entries": saved })),
                )
            }
            "theater_save_preset" => {
                let Some(val) = command.payload.get("preset") else {
                    return Some(Err(AppError::Parse("theater_save_preset requires 'preset'".into())));
                };
                match serde_json::from_value::<TheaterPreset>(val.clone()) {
                    Ok(preset) => Some(
                        self.theater
                            .save_preset(preset)
                            .map(|p| serialize_preset_for_ipc(&p, false)),
                    ),
                    Err(e) => Some(Err(AppError::Parse(format!("Invalid preset payload: {e}")))),
                }
            }
            "theater_delete_preset" => {
                let preset_id = command
                    .payload
                    .get("preset_id")
                    .and_then(Value::as_str)
                    .unwrap_or("");
                Some(
                    self.theater
                        .delete_preset(preset_id)
                        .map(|deleted| json!({ "deleted": deleted })),
                )
            }
            "theater_set_active_preset" => {
                let preset_id = command
                    .payload
                    .get("preset_id")
                    .and_then(Value::as_str)
                    .unwrap_or("");
                Some(
                    self.theater
                        .set_active_preset(preset_id)
                        .map(|id| json!({ "activePresetId": id })),
                )
            }
            "theater_import_preset" => {
                let raw_json = command
                    .payload
                    .get("content_json")
                    .and_then(Value::as_str)
                    .unwrap_or("");
                let fallback_name = command.payload.get("name").and_then(Value::as_str);
                Some(
                    self.theater
                        .import_preset_json(raw_json, fallback_name)
                        .map(|p| serialize_preset_for_ipc(&p, false)),
                )
            }
            "theater_save_worldbook" => {
                let Some(val) = command.payload.get("worldbook") else {
                    return Some(Err(AppError::Parse(
                        "theater_save_worldbook requires 'worldbook'".into(),
                    )));
                };
                match serde_json::from_value::<Worldbook>(val.clone()) {
                    Ok(wb) => Some(
                        self.theater
                            .save_worldbook(wb)
                            .map(|w| serialize_worldbook_for_ipc(&w, false)),
                    ),
                    Err(e) => Some(Err(AppError::Parse(format!(
                        "Invalid worldbook payload: {e}"
                    )))),
                }
            }
            "theater_delete_worldbook" => {
                let wb_id = command
                    .payload
                    .get("worldbook_id")
                    .and_then(Value::as_str)
                    .unwrap_or("");
                Some(
                    self.theater
                        .delete_worldbook(wb_id)
                        .map(|deleted| json!({ "deleted": deleted })),
                )
            }
            "theater_import_worldbook" => {
                let raw_json = command
                    .payload
                    .get("content_json")
                    .and_then(Value::as_str)
                    .unwrap_or("");
                let fallback_name = command.payload.get("name").and_then(Value::as_str);
                Some(
                    self.theater
                        .import_worldbook_json(raw_json, fallback_name)
                        .map(|w| serialize_worldbook_for_ipc(&w, false)),
                )
            }
            "theater_export_worldbook" => {
                let wb_id = command
                    .payload
                    .get("worldbook_id")
                    .and_then(Value::as_str)
                    .unwrap_or("");
                Some(
                    self.theater
                        .export_worldbook_json(wb_id)
                        .map(|content_json| json!({ "contentJson": content_json })),
                )
            }
            "theater_export_preset_json" => {
                let preset_id = command
                    .payload
                    .get("presetId")
                    .or_else(|| command.payload.get("preset_id"))
                    .and_then(Value::as_str)
                    .unwrap_or("");
                Some(
                    self.theater
                        .export_preset_st_json(preset_id)
                        .map(|(filename, content_json)| {
                            json!({
                                "ok": true,
                                "filename": filename,
                                "json": content_json,
                            })
                        }),
                )
            }
            "theater_test_worldbook" => {
                let wb_id = command
                    .payload
                    .get("worldbook_id")
                    .and_then(Value::as_str)
                    .unwrap_or("");
                let sample_text = command
                    .payload
                    .get("sample_text")
                    .and_then(Value::as_str)
                    .unwrap_or("");
                Some(
                    self.theater
                        .test_worldbook(wb_id, sample_text)
                        .and_then(|hits| serde_json::to_value(hits).map_err(AppError::from)),
                )
            }
            "theater_update_card_lorebook" => {
                let card_id = command
                    .payload
                    .get("card_id")
                    .and_then(Value::as_str)
                    .unwrap_or("");
                let entries = command
                    .payload
                    .get("entries")
                    .and_then(|v| serde_json::from_value::<Vec<LorebookEntry>>(v.clone()).ok())
                    .unwrap_or_default();
                Some(
                    self.theater
                        .update_card_lorebook(card_id, entries)
                        .and_then(|card| serde_json::to_value(card).map_err(AppError::from)),
                )
            }
            "theater_update_card_regex" => {
                let card_id = command
                    .payload
                    .get("card_id")
                    .and_then(Value::as_str)
                    .unwrap_or("");
                let scripts = command
                    .payload
                    .get("scripts")
                    .and_then(|v| serde_json::from_value::<Vec<RegexScript>>(v.clone()).ok())
                    .unwrap_or_default();
                Some(
                    self.theater
                        .update_card_regex_scripts(card_id, scripts)
                        .and_then(|card| serde_json::to_value(card).map_err(AppError::from)),
                )
            }
            "theater_save_regex_script" => {
                let Some(val) = command.payload.get("script") else {
                    return Some(Err(AppError::Parse(
                        "theater_save_regex_script requires 'script'".into(),
                    )));
                };
                match serde_json::from_value::<RegexScript>(val.clone()) {
                    Ok(script) => Some(
                        self.theater
                            .save_regex_script(script)
                            .and_then(|s| serde_json::to_value(s).map_err(AppError::from)),
                    ),
                    Err(e) => Some(Err(AppError::Parse(format!(
                        "Invalid regex script payload: {e}"
                    )))),
                }
            }
            "theater_delete_regex_script" => {
                let script_id = command
                    .payload
                    .get("script_id")
                    .and_then(Value::as_str)
                    .unwrap_or("");
                Some(
                    self.theater
                        .delete_regex_script(script_id)
                        .map(|deleted| json!({ "deleted": deleted })),
                )
            }
            "theater_preview_prompt" => {
                let session_id = command
                    .payload
                    .get("session_id")
                    .and_then(Value::as_str)
                    .unwrap_or("");
                let sample_text = command
                    .payload
                    .get("text")
                    .and_then(Value::as_str)
                    .unwrap_or("");
                let config = self.current_runtime_config();
                Some(
                    self.theater
                        .preview_prompt(
                            session_id,
                            sample_text,
                            &config,
                            self.local_embedder.clone(),
                            &self.repo,
                        )
                        .await
                        .and_then(|trace| serde_json::to_value(trace).map_err(AppError::from)),
                )
            }
            "theater_rewind" => {
                let session_id = command
                    .payload
                    .get("session_id")
                    .and_then(Value::as_str)
                    .unwrap_or("");
                let Some(keep_turns) = command.payload.get("keep_turns").and_then(Value::as_u64)
                else {
                    return Some(Err(AppError::Parse(
                        "theater_rewind requires integer 'keep_turns'".into(),
                    )));
                };
                Some(
                    self.theater
                        .rewind_to_turn(session_id, keep_turns as usize)
                        .and_then(|session| serialize_session_for_ipc(&session)),
                )
            }
            "theater_prepare_turn" => {
                let session_id = command
                    .payload
                    .get("session_id")
                    .and_then(Value::as_str)
                    .unwrap_or("");
                let mode = command
                    .payload
                    .get("mode")
                    .and_then(Value::as_str)
                    .unwrap_or("normal");
                let text = command
                    .payload
                    .get("text")
                    .and_then(Value::as_str)
                    .unwrap_or("");
                let explicit_parent = command
                    .payload
                    .get("parent_node_id")
                    .map(|v| v.as_str());
                let node_id = command
                    .payload
                    .get("node_id")
                    .and_then(Value::as_str);
                let guided_instruction = command
                    .payload
                    .get("guided_instruction")
                    .or_else(|| command.payload.get("guidedInstruction"))
                    .and_then(Value::as_str);
                let attachments: Option<Vec<String>> = command
                    .payload
                    .get("attachments")
                    .and_then(Value::as_array)
                    .map(|arr| {
                        arr.iter()
                            .filter_map(Value::as_str)
                            .map(ToOwned::to_owned)
                            .collect::<Vec<_>>()
                    })
                    .filter(|v| !v.is_empty());
                let extra_d0_injections: Option<Vec<String>> = command
                    .payload
                    .get("extra_d0_injections")
                    .or_else(|| command.payload.get("extraD0Injections"))
                    .and_then(Value::as_array)
                    .map(|arr| {
                        arr.iter()
                            .filter_map(Value::as_str)
                            .map(ToOwned::to_owned)
                            .collect::<Vec<_>>()
                    })
                    .filter(|v| !v.is_empty());
                let config = self.current_runtime_config();
                Some(
                    self.theater
                        .prepare_turn_request_with_extras(
                            session_id,
                            mode,
                            text,
                            explicit_parent,
                            node_id,
                            guided_instruction,
                            attachments,
                            extra_d0_injections,
                            &config,
                            self.local_embedder.clone(),
                            &self.repo,
                        )
                        .await,
                )
            }
            "theater_finalize_turn" => {
                let pending_token = command
                    .payload
                    .get("pending_token")
                    .and_then(Value::as_str)
                    .unwrap_or("");
                let processed_text = command
                    .payload
                    .get("processed_text")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string();
                let storage_mutations: BTreeMap<String, Option<String>> = command
                    .payload
                    .get("storage_mutations")
                    .and_then(|v| serde_json::from_value(v.clone()).ok())
                    .unwrap_or_default();
                let extra_script_ms = command
                    .payload
                    .get("script_ms")
                    .or_else(|| command.payload.get("scriptMs"))
                    .and_then(Value::as_u64);
                let config = self.current_runtime_config();
                Some(self.theater.finalize_pending_turn_with_script_ms(
                    pending_token,
                    processed_text,
                    &storage_mutations,
                    extra_script_ms,
                    &config,
                    &self.repo,
                    &self.event_bus,
                ))
            }
            "theater_cancel_turn" => {
                let session_id = command
                    .payload
                    .get("session_id")
                    .and_then(Value::as_str)
                    .unwrap_or("");
                let cancelled = self.theater.cancel_turn(session_id);
                Some(Ok(json!({ "cancelled": cancelled })))
            }
            "theater_send_turn" => {
                let session_id = command
                    .payload
                    .get("session_id")
                    .and_then(Value::as_str)
                    .unwrap_or("");
                let text = command
                    .payload
                    .get("text")
                    .and_then(Value::as_str)
                    .unwrap_or("");
                let explicit_parent = command
                    .payload
                    .get("parent_node_id")
                    .map(|v| v.as_str());
                let guided_instruction = command
                    .payload
                    .get("guided_instruction")
                    .or_else(|| command.payload.get("guidedInstruction"))
                    .and_then(Value::as_str);
                let attachments: Option<Vec<String>> = command
                    .payload
                    .get("attachments")
                    .and_then(Value::as_array)
                    .map(|arr| {
                        arr.iter()
                            .filter_map(Value::as_str)
                            .map(ToOwned::to_owned)
                            .collect::<Vec<_>>()
                    })
                    .filter(|v| !v.is_empty());
                let extra_d0_injections: Option<Vec<String>> = command
                    .payload
                    .get("extra_d0_injections")
                    .or_else(|| command.payload.get("extraD0Injections"))
                    .and_then(Value::as_array)
                    .map(|arr| {
                        arr.iter()
                            .filter_map(Value::as_str)
                            .map(ToOwned::to_owned)
                            .collect::<Vec<_>>()
                    })
                    .filter(|v| !v.is_empty());
                let request_override = parse_prepared_request_override(&command.payload);
                let config = self.current_runtime_config();
                Some(
                    self.theater
                        .send_turn_with_extras(
                            session_id,
                            text,
                            explicit_parent,
                            guided_instruction,
                            request_override,
                            attachments,
                            extra_d0_injections,
                            &config,
                            self.local_embedder.clone(),
                            &self.repo,
                            &self.event_bus,
                        )
                        .await,
                )
            }
            "theater_impersonate" => {
                let session_id = command
                    .payload
                    .get("session_id")
                    .and_then(Value::as_str)
                    .unwrap_or("");
                let hint = command.payload.get("hint").and_then(Value::as_str);
                let config = self.current_runtime_config();
                Some(
                    self.theater
                        .impersonate_reply(
                            session_id,
                            hint,
                            &config,
                            self.local_embedder.clone(),
                            &self.repo,
                        )
                        .await,
                )
            }
            "theater_generate_sparks" => {
                let session_id = command
                    .payload
                    .get("session_id")
                    .and_then(Value::as_str)
                    .unwrap_or("");
                let node_id = command.payload.get("node_id").and_then(Value::as_str);
                let style_hint = command.payload.get("style_hint").and_then(Value::as_str);
                let config = self.current_runtime_config();
                Some(
                    self.theater
                        .generate_sparks(session_id, node_id, style_hint, &config)
                        .await,
                )
            }
            "theater_update_memory_tables" => {
                let session_id = command
                    .payload
                    .get("session_id")
                    .and_then(Value::as_str)
                    .unwrap_or("");
                let tables = command
                    .payload
                    .get("tables")
                    .and_then(|v| serde_json::from_value::<Vec<TheaterMemoryTable>>(v.clone()).ok());
                let enabled = command.payload.get("enabled").and_then(Value::as_bool);
                let auto_extract = command.payload.get("auto_extract").and_then(Value::as_bool);
                let update_mode = command
                    .payload
                    .get("update_mode")
                    .and_then(|v| serde_json::from_value::<TheaterMemoryTableUpdateMode>(v.clone()).ok());
                let init_default = command
                    .payload
                    .get("init_default")
                    .and_then(Value::as_bool)
                    .unwrap_or(false);
                let upgrade_template = command
                    .payload
                    .get("upgrade_template")
                    .and_then(Value::as_bool)
                    .unwrap_or(false);
                Some(
                    self.theater
                        .update_memory_tables(
                            session_id,
                            tables,
                            enabled,
                            auto_extract,
                            update_mode,
                            init_default,
                            upgrade_template,
                        )
                        .and_then(|s| serialize_session_for_ipc(&s)),
                )
            }
            "theater_refresh_memory_tables" => {
                let session_id = command
                    .payload
                    .get("session_id")
                    .and_then(Value::as_str)
                    .unwrap_or("");
                let config = self.current_runtime_config();
                Some(self.theater.refresh_memory_tables(session_id, &config).await)
            }
            "theater_save_card" => {
                let parsed_card = command
                    .payload
                    .get("card")
                    .cloned()
                    .ok_or_else(|| AppError::Parse("Missing card payload".into()))
                    .and_then(|v| {
                        serde_json::from_value::<CharacterCard>(v)
                            .map_err(|e| AppError::Parse(format!("Invalid card payload: {e}")))
                    });
                let avatar_base64 = command
                    .payload
                    .get("avatar_base64")
                    .and_then(Value::as_str);
                match parsed_card {
                    Ok(card) => Some(
                        self.theater
                            .save_authored_card(card, avatar_base64)
                            .and_then(|c| serde_json::to_value(c).map_err(AppError::from)),
                    ),
                    Err(e) => Some(Err(e)),
                }
            }
            "theater_duplicate_card" => {
                let card_id = command
                    .payload
                    .get("card_id")
                    .and_then(Value::as_str)
                    .unwrap_or("");
                let new_name = command.payload.get("new_name").and_then(Value::as_str);
                Some(
                    self.theater
                        .duplicate_card(card_id, new_name)
                        .and_then(|c| serde_json::to_value(c).map_err(AppError::from)),
                )
            }
            "theater_lint_card" => {
                let parsed_card = command
                    .payload
                    .get("card")
                    .cloned()
                    .ok_or_else(|| AppError::Parse("Missing card payload".into()))
                    .and_then(|v| {
                        serde_json::from_value::<CharacterCard>(v)
                            .map_err(|e| AppError::Parse(format!("Invalid card payload: {e}")))
                    });
                match parsed_card {
                    Ok(card) => Some(
                        serde_json::to_value(lint_character_card(&card)).map_err(AppError::from),
                    ),
                    Err(e) => Some(Err(e)),
                }
            }
            "theater_export_card" => {
                let parsed_card = command
                    .payload
                    .get("card")
                    .cloned()
                    .ok_or_else(|| AppError::Parse("Missing card payload".into()))
                    .and_then(|v| {
                        serde_json::from_value::<CharacterCard>(v)
                            .map_err(|e| AppError::Parse(format!("Invalid card payload: {e}")))
                    });
                let format = command
                    .payload
                    .get("format")
                    .and_then(Value::as_str)
                    .unwrap_or("png");
                match parsed_card {
                    Ok(card) => Some(self.theater.export_authored_card(&card, format)),
                    Err(e) => Some(Err(e)),
                }
            }
            "theater_copilot_chat" => {
                let parsed_card = command
                    .payload
                    .get("card")
                    .cloned()
                    .ok_or_else(|| AppError::Parse("Missing card payload".into()))
                    .and_then(|v| {
                        serde_json::from_value::<CharacterCard>(v)
                            .map_err(|e| AppError::Parse(format!("Invalid card payload: {e}")))
                    });
                let message = command
                    .payload
                    .get("message")
                    .and_then(Value::as_str)
                    .unwrap_or("");
                let material_excerpt = command
                    .payload
                    .get("material_excerpt")
                    .and_then(Value::as_str);
                let provider_override = command
                    .payload
                    .get("provider_override")
                    .and_then(Value::as_str);
                let model_override = command
                    .payload
                    .get("model_override")
                    .and_then(Value::as_str);
                let history: Vec<(String, String)> = command
                    .payload
                    .get("history")
                    .and_then(Value::as_array)
                    .map(|arr| {
                        arr.iter()
                            .filter_map(|item| {
                                let role = item.get("role")?.as_str()?.to_string();
                                let content = item.get("content")?.as_str()?.to_string();
                                Some((role, content))
                            })
                            .collect()
                    })
                    .unwrap_or_default();
                let config = self.current_runtime_config();
                match parsed_card {
                    Ok(card) => Some(
                        self.theater
                            .card_copilot_chat(
                                &card,
                                &history,
                                message,
                                material_excerpt,
                                provider_override,
                                model_override,
                                &config,
                            )
                            .await,
                    ),
                    Err(e) => Some(Err(e)),
                }
            }
            "theater_generate_card_cover" => {
                let card_id = command
                    .payload
                    .get("card_id")
                    .and_then(Value::as_str)
                    .unwrap_or("");
                let prompt = command
                    .payload
                    .get("prompt")
                    .and_then(Value::as_str)
                    .unwrap_or("");
                let provider_override = command.payload.get("provider").and_then(Value::as_str);
                let model_override = command.payload.get("model").and_then(Value::as_str);
                let comfy_workflow_id = command
                    .payload
                    .get("comfy_workflow_id")
                    .and_then(Value::as_str);
                let session_id = command.payload.get("session_id").and_then(Value::as_str);
                let config = self.current_runtime_config();
                Some(
                    self.theater
                        .generate_card_cover(
                            card_id,
                            prompt,
                            &config,
                            provider_override,
                            model_override,
                            comfy_workflow_id,
                            session_id,
                        )
                        .await,
                )
            }
            "theater_export_card_workspace" => {
                let parsed_card = command
                    .payload
                    .get("card")
                    .cloned()
                    .ok_or_else(|| AppError::Parse("Missing card payload".into()))
                    .and_then(|v| {
                        serde_json::from_value::<CharacterCard>(v)
                            .map_err(|e| AppError::Parse(format!("Invalid card payload: {e}")))
                    });
                let directory = command
                    .payload
                    .get("directory")
                    .and_then(Value::as_str)
                    .unwrap_or("");
                match parsed_card {
                    Ok(card) => Some(self.theater.export_card_workspace(&card, directory)),
                    Err(e) => Some(Err(e)),
                }
            }
            "theater_import_card_workspace" => {
                let directory = command
                    .payload
                    .get("directory")
                    .and_then(Value::as_str)
                    .unwrap_or("");
                let card_id = command.payload.get("card_id").and_then(Value::as_str);
                Some(
                    self.theater
                        .import_card_workspace(directory, card_id)
                        .and_then(|c| serde_json::to_value(c).map_err(AppError::from)),
                )
            }
            "theater_discover_update_sources" => {
                let items = self.theater.discover_update_sources();
                Some(Ok(json!({ "items": items })))
            }
            "theater_save_subscription" => {
                let parsed = command
                    .payload
                    .get("subscription")
                    .cloned()
                    .ok_or_else(|| AppError::Parse("Missing subscription payload".into()))
                    .and_then(|v| {
                        serde_json::from_value::<TheaterAssetSubscription>(v)
                            .map_err(|e| AppError::Parse(format!("Invalid subscription: {e}")))
                    });
                Some(parsed.and_then(|sub| {
                    self.theater
                        .save_subscription(sub)
                        .and_then(|saved| serde_json::to_value(saved).map_err(AppError::from))
                }))
            }
            "theater_delete_subscription" => {
                let sub_id = command
                    .payload
                    .get("subscription_id")
                    .and_then(Value::as_str)
                    .unwrap_or("");
                Some(
                    self.theater
                        .delete_subscription(sub_id)
                        .map(|deleted| json!({ "deleted": deleted })),
                )
            }
            "theater_check_subscription" => {
                let sub_id = command
                    .payload
                    .get("subscription_id")
                    .and_then(Value::as_str);
                Some(
                    self.theater
                        .check_subscriptions(sub_id)
                        .await
                        .and_then(|list| serde_json::to_value(list).map_err(AppError::from)),
                )
            }
            "theater_apply_subscription" => {
                let sub_id = command
                    .payload
                    .get("subscription_id")
                    .and_then(Value::as_str)
                    .unwrap_or("");
                let selected_kinds = command
                    .payload
                    .get("selected_kinds")
                    .and_then(|v| serde_json::from_value::<Vec<AssetKind>>(v.clone()).ok());
                let merge_policy = command
                    .payload
                    .get("merge_policy")
                    .and_then(|v| serde_json::from_value::<PresetMergePolicy>(v.clone()).ok());
                Some(
                    self.theater
                        .apply_subscription(sub_id, selected_kinds, merge_policy)
                        .await,
                )
            }
            "theater_list_asset_backups" => {
                let kind = command
                    .payload
                    .get("asset_kind")
                    .and_then(|v| serde_json::from_value::<AssetKind>(v.clone()).ok())
                    .unwrap_or(AssetKind::Card);
                let target_id = command
                    .payload
                    .get("target_id")
                    .and_then(Value::as_str)
                    .unwrap_or("");
                let list = self.theater.list_backups_for_asset(kind, target_id);
                Some(serde_json::to_value(list).map_err(AppError::from))
            }
            "theater_rollback_asset" => {
                let kind = command
                    .payload
                    .get("asset_kind")
                    .and_then(|v| serde_json::from_value::<AssetKind>(v.clone()).ok())
                    .unwrap_or(AssetKind::Card);
                let target_id = command
                    .payload
                    .get("target_id")
                    .and_then(Value::as_str)
                    .unwrap_or("");
                let backup_id = command
                    .payload
                    .get("backup_id")
                    .and_then(Value::as_str)
                    .unwrap_or("");
                Some(self.theater.rollback_asset(kind, target_id, backup_id))
            }
            "theater_edit_node" => {
                let session_id = command
                    .payload
                    .get("session_id")
                    .and_then(Value::as_str)
                    .unwrap_or("");
                let node_id = command
                    .payload
                    .get("node_id")
                    .and_then(Value::as_str)
                    .unwrap_or("");
                let user_input = command
                    .payload
                    .get("user_input")
                    .and_then(Value::as_str)
                    .map(ToOwned::to_owned);
                let display_text = command
                    .payload
                    .get("display_text")
                    .and_then(Value::as_str)
                    .map(ToOwned::to_owned);
                let greeting_index = command
                    .payload
                    .get("greeting_index")
                    .and_then(Value::as_u64)
                    .map(|n| n as usize);
                Some(
                    self.theater
                        .edit_node(session_id, node_id, user_input, display_text, greeting_index)
                        .and_then(|session| serialize_session_for_ipc(&session)),
                )
            }
            "theater_select_node" => {
                let session_id = command
                    .payload
                    .get("session_id")
                    .and_then(Value::as_str)
                    .unwrap_or("");
                let node_id = command
                    .payload
                    .get("node_id")
                    .and_then(Value::as_str)
                    .unwrap_or("");
                let follow_latest = command
                    .payload
                    .get("follow_latest_descendant")
                    .and_then(Value::as_bool)
                    .unwrap_or(true);
                Some(
                    self.theater
                        .select_node(session_id, node_id, follow_latest)
                        .and_then(|session| serialize_session_for_ipc(&session)),
                )
            }
            "theater_delete_node" => {
                let session_id = command
                    .payload
                    .get("session_id")
                    .and_then(Value::as_str)
                    .unwrap_or("");
                let node_id = command
                    .payload
                    .get("node_id")
                    .and_then(Value::as_str)
                    .unwrap_or("");
                let mode = command
                    .payload
                    .get("mode")
                    .and_then(Value::as_str)
                    .unwrap_or("prune");
                Some(
                    self.theater
                        .delete_node_with_mode(session_id, node_id, mode)
                        .and_then(|session| serialize_session_for_ipc(&session)),
                )
            }
            "theater_regenerate_node" => {
                let session_id = command
                    .payload
                    .get("session_id")
                    .and_then(Value::as_str)
                    .unwrap_or("");
                let node_id = command
                    .payload
                    .get("node_id")
                    .and_then(Value::as_str)
                    .unwrap_or("");
                let guided_instruction = command
                    .payload
                    .get("guided_instruction")
                    .or_else(|| command.payload.get("guidedInstruction"))
                    .and_then(Value::as_str);
                let request_override = parse_prepared_request_override(&command.payload);
                let config = self.current_runtime_config();
                Some(
                    self.theater
                        .regenerate_node_with_override(
                            session_id,
                            node_id,
                            guided_instruction,
                            request_override,
                            &config,
                            self.local_embedder.clone(),
                            &self.repo,
                            &self.event_bus,
                        )
                        .await,
                )
            }
            "theater_continue_node" => {
                let session_id = command
                    .payload
                    .get("session_id")
                    .and_then(Value::as_str)
                    .unwrap_or("");
                let node_id = command
                    .payload
                    .get("node_id")
                    .and_then(Value::as_str)
                    .unwrap_or("");
                let guided_instruction = command
                    .payload
                    .get("guided_instruction")
                    .or_else(|| command.payload.get("guidedInstruction"))
                    .and_then(Value::as_str);
                let request_override = parse_prepared_request_override(&command.payload);
                let config = self.current_runtime_config();
                Some(
                    self.theater
                        .continue_node_with_override(
                            session_id,
                            node_id,
                            guided_instruction,
                            request_override,
                            &config,
                            self.local_embedder.clone(),
                            &self.repo,
                            &self.event_bus,
                        )
                        .await,
                )
            }
            "theater_save_model_profile" => {
                let raw = command.payload.get("profile").cloned().unwrap_or(Value::Null);
                Some(
                    serde_json::from_value::<TheaterModelProfile>(raw)
                        .map_err(|e| AppError::Parse(format!("无效的模型配置格式: {e}")))
                        .and_then(|profile| self.theater.save_model_profile(profile))
                        .and_then(|saved| serde_json::to_value(saved).map_err(AppError::from)),
                )
            }
            "theater_delete_model_profile" => {
                let profile_id = command
                    .payload
                    .get("profile_id")
                    .and_then(Value::as_str)
                    .unwrap_or("");
                Some(
                    self.theater
                        .delete_model_profile(profile_id)
                        .map(|removed| json!({ "removed": removed })),
                )
            }
            "theater_draft_cg_prompt" => {
                let session_id = command
                    .payload
                    .get("session_id")
                    .and_then(Value::as_str)
                    .unwrap_or("");
                let turn_id = command
                    .payload
                    .get("turn_id")
                    .and_then(Value::as_str)
                    .unwrap_or("");
                let prompt_template = command
                    .payload
                    .get("prompt_template")
                    .and_then(Value::as_str);
                let style_prefix = command
                    .payload
                    .get("style_prefix")
                    .and_then(Value::as_str);
                let custom_distill_prompt = command
                    .payload
                    .get("custom_distill_prompt")
                    .and_then(Value::as_str);
                let config = self.current_runtime_config();
                Some(
                    self.theater
                        .draft_cg_prompt_for_turn_with_overrides(
                            session_id,
                            turn_id,
                            &config,
                            prompt_template,
                            style_prefix,
                            custom_distill_prompt,
                        )
                        .await,
                )
            }
            "theater_update_stat_data" => {
                let session_id = command
                    .payload
                    .get("session_id")
                    .and_then(Value::as_str)
                    .unwrap_or("");
                let node_id = command.payload.get("node_id").and_then(Value::as_str);
                let stat_data = command
                    .payload
                    .get("stat_data")
                    .cloned()
                    .unwrap_or_else(|| json!({}));
                let merge = command
                    .payload
                    .get("merge")
                    .and_then(Value::as_bool)
                    .unwrap_or(false);
                Some(
                    self.theater
                        .update_node_stat_data(session_id, node_id, stat_data, merge)
                        .and_then(|s| serialize_session_for_ipc(&s)),
                )
            }
            "theater_flush_catalog" => {
                Some(
                    self.theater
                        .flush_catalog_now()
                        .map(|flushed| json!({ "flushed": flushed })),
                )
            }
            "theater_bridge_variables_batch" => {
                let session_id = command
                    .payload
                    .get("session_id")
                    .and_then(Value::as_str)
                    .unwrap_or("");
                let ops = command
                    .payload
                    .get("ops")
                    .cloned()
                    .ok_or_else(|| AppError::Parse("Missing ops payload".into()))
                    .and_then(|v| {
                        serde_json::from_value::<Vec<crate::runtime::theater_bridge::VariableBatchOp>>(v)
                            .map_err(|e| AppError::Parse(format!("Invalid variable batch ops: {e}")))
                    });
                match ops {
                    Ok(parsed_ops) => Some(self.theater.bridge_variables_batch(session_id, parsed_ops)),
                    Err(e) => Some(Err(e)),
                }
            }
            "theater_bridge_messages_batch" => {
                let session_id = command
                    .payload
                    .get("session_id")
                    .and_then(Value::as_str)
                    .unwrap_or("");
                let ops = command
                    .payload
                    .get("ops")
                    .cloned()
                    .ok_or_else(|| AppError::Parse("Missing ops payload".into()))
                    .and_then(|v| {
                        serde_json::from_value::<Vec<crate::runtime::theater_bridge::MessageBatchOp>>(v)
                            .map_err(|e| AppError::Parse(format!("Invalid message batch ops: {e}")))
                    });
                match ops {
                    Ok(parsed_ops) => Some(self.theater.bridge_messages_batch(session_id, parsed_ops)),
                    Err(e) => Some(Err(e)),
                }
            }
            "theater_bridge_lorebook_batch" => {
                let session_id = command
                    .payload
                    .get("session_id")
                    .and_then(Value::as_str)
                    .unwrap_or("");
                let ops = command
                    .payload
                    .get("ops")
                    .cloned()
                    .ok_or_else(|| AppError::Parse("Missing ops payload".into()))
                    .and_then(|v| {
                        serde_json::from_value::<Vec<crate::runtime::theater_bridge::LorebookBatchOp>>(v)
                            .map_err(|e| AppError::Parse(format!("Invalid lorebook batch ops: {e}")))
                    });
                match ops {
                    Ok(parsed_ops) => Some(self.theater.bridge_lorebook_batch(session_id, parsed_ops)),
                    Err(e) => Some(Err(e)),
                }
            }
            "theater_bridge_generate_raw" => {
                let session_id = command
                    .payload
                    .get("session_id")
                    .and_then(Value::as_str)
                    .unwrap_or("");
                let req = command
                    .payload
                    .get("options")
                    .cloned()
                    .unwrap_or_else(|| json!({}));
                let parsed = serde_json::from_value::<
                    crate::runtime::theater_bridge::BridgeGenerateRawRequest,
                >(req)
                .map_err(|e| AppError::Parse(format!("Invalid generateRaw options: {e}")));
                let config = self.current_runtime_config();
                match parsed {
                    Ok(opts) => Some(
                        self.theater
                            .bridge_generate_raw(session_id, opts, &config)
                            .await,
                    ),
                    Err(e) => Some(Err(e)),
                }
            }
            "theater_bridge_update_preset" => {
                let session_id = command
                    .payload
                    .get("session_id")
                    .and_then(Value::as_str)
                    .unwrap_or("");
                let preset_name = command
                    .payload
                    .get("preset_name")
                    .and_then(Value::as_str);
                let payload = command
                    .payload
                    .get("preset")
                    .cloned()
                    .unwrap_or_else(|| json!({}));
                Some(
                    self.theater
                        .bridge_update_preset(session_id, preset_name, &payload),
                )
            }
            "theater_bridge_update_regexes" => {
                let session_id = command
                    .payload
                    .get("session_id")
                    .and_then(Value::as_str)
                    .unwrap_or("");
                let regexes = command
                    .payload
                    .get("regexes")
                    .and_then(Value::as_array)
                    .cloned()
                    .unwrap_or_default();
                Some(self.theater.bridge_update_regexes(session_id, &regexes))
            }
            "theater_slash_execute" => {
                let session_id = command
                    .payload
                    .get("session_id")
                    .and_then(Value::as_str)
                    .unwrap_or("");
                let raw_cmd = command
                    .payload
                    .get("command")
                    .and_then(Value::as_str)
                    .unwrap_or("");
                let execute_generation = command
                    .payload
                    .get("execute_generation")
                    .and_then(Value::as_bool)
                    .unwrap_or(false);
                let config = self.current_runtime_config();
                Some(
                    self.theater
                        .execute_slash_command(
                            session_id,
                            raw_cmd,
                            execute_generation,
                            &config,
                            self.local_embedder.clone(),
                            &self.repo,
                            &self.event_bus,
                        )
                        .await,
                )
            }
            "theater_generate_cg" => {
                let session_id = command
                    .payload
                    .get("session_id")
                    .and_then(Value::as_str)
                    .unwrap_or("");
                let turn_id = command
                    .payload
                    .get("turn_id")
                    .and_then(Value::as_str)
                    .unwrap_or("");
                let opts = TheaterGenerateCgOptions {
                    prompt: command
                        .payload
                        .get("prompt")
                        .and_then(Value::as_str)
                        .map(ToOwned::to_owned),
                    negative_prompt: command
                        .payload
                        .get("negative_prompt")
                        .and_then(Value::as_str)
                        .map(ToOwned::to_owned),
                    force: command
                        .payload
                        .get("force")
                        .and_then(Value::as_bool)
                        .unwrap_or(false),
                    size: command
                        .payload
                        .get("size")
                        .and_then(Value::as_str)
                        .map(ToOwned::to_owned),
                    quality: command
                        .payload
                        .get("quality")
                        .and_then(Value::as_str)
                        .map(ToOwned::to_owned),
                    provider: command
                        .payload
                        .get("provider")
                        .and_then(Value::as_str)
                        .map(ToOwned::to_owned),
                    model: command
                        .payload
                        .get("model")
                        .and_then(Value::as_str)
                        .map(ToOwned::to_owned),
                    comfy_workflow_id: command
                        .payload
                        .get("comfy_workflow_id")
                        .and_then(Value::as_str)
                        .map(ToOwned::to_owned),
                    use_card_reference: command
                        .payload
                        .get("use_card_reference")
                        .and_then(Value::as_bool),
                };
                let config = self.current_runtime_config();
                Some(
                    self.theater
                        .generate_cg_for_turn(session_id, turn_id, &config, opts)
                        .await,
                )
            }
            "theater_list_comfy_workflows" => Some(self.theater.list_comfy_workflows()),
            "theater_import_comfy_workflow" => {
                let name = command
                    .payload
                    .get("name")
                    .and_then(Value::as_str)
                    .unwrap_or("");
                let description = command.payload.get("description").and_then(Value::as_str);
                let raw_json = command.payload.get("raw_json").and_then(Value::as_str);
                let starter_template = command
                    .payload
                    .get("starter_template")
                    .and_then(Value::as_str);
                let workflow_id = command.payload.get("workflow_id").and_then(Value::as_str);
                let auto_map = command
                    .payload
                    .get("auto_map")
                    .and_then(Value::as_bool)
                    .unwrap_or(true);
                Some(self.theater.import_comfy_workflow(
                    name,
                    description,
                    raw_json,
                    starter_template,
                    workflow_id,
                    auto_map,
                ))
            }
            "theater_delete_comfy_workflow" => {
                let workflow_id = command
                    .payload
                    .get("workflow_id")
                    .and_then(Value::as_str)
                    .unwrap_or("");
                Some(
                    self.theater
                        .delete_comfy_workflow(workflow_id)
                        .map(|deleted| json!({ "deleted": deleted })),
                )
            }
            "theater_probe_comfyui" => {
                let provider = command.payload.get("provider").and_then(Value::as_str);
                let base_url = command.payload.get("base_url").and_then(Value::as_str);
                let config = self.current_runtime_config();
                Some(self.theater.probe_comfyui(&config, provider, base_url).await)
            }
            "theater_list_chatu8_presets" => Some(self.theater.list_chatu8_presets()),
            "theater_import_chatu8_preset" => {
                let raw_json = command
                    .payload
                    .get("raw_json")
                    .and_then(Value::as_str)
                    .unwrap_or("");
                let name_override = command.payload.get("name").and_then(Value::as_str);
                let explicit_id = command.payload.get("preset_id").and_then(Value::as_str);
                Some(
                    self.theater
                        .import_chatu8_preset(raw_json, name_override, explicit_id),
                )
            }
            "theater_delete_chatu8_preset" => {
                let preset_id = command
                    .payload
                    .get("preset_id")
                    .and_then(Value::as_str)
                    .unwrap_or("");
                Some(
                    self.theater
                        .delete_chatu8_preset(preset_id)
                        .map(|deleted| json!({ "deleted": deleted })),
                )
            }
            "theater_extract_visual_dna" => {
                let session_id = command
                    .payload
                    .get("session_id")
                    .and_then(Value::as_str)
                    .unwrap_or("");
                let config = self.current_runtime_config();
                Some(
                    self.theater
                        .extract_visual_dna_for_session(session_id, &config)
                        .await,
                )
            }
            "theater_plan_inline_illustrations" => {
                let session_id = command
                    .payload
                    .get("session_id")
                    .and_then(Value::as_str)
                    .unwrap_or("");
                let turn_id = command
                    .payload
                    .get("turn_id")
                    .and_then(Value::as_str)
                    .unwrap_or("");
                let preset_id = command.payload.get("preset_id").and_then(Value::as_str);
                let image_count = command
                    .payload
                    .get("image_count")
                    .and_then(Value::as_u64)
                    .map(|n| n as u32);
                let user_requirement = command
                    .payload
                    .get("user_requirement")
                    .and_then(Value::as_str);
                let config = self.current_runtime_config();
                Some(
                    self.theater
                        .plan_inline_illustrations_for_turn(
                            session_id,
                            turn_id,
                            &config,
                            preset_id,
                            image_count,
                            user_requirement,
                        )
                        .await,
                )
            }
            "theater_render_inline_illustration" => {
                let session_id = command
                    .payload
                    .get("session_id")
                    .and_then(Value::as_str)
                    .unwrap_or("");
                let turn_id = command
                    .payload
                    .get("turn_id")
                    .and_then(Value::as_str)
                    .unwrap_or("");
                let illustration_id = command
                    .payload
                    .get("illustration_id")
                    .and_then(Value::as_str)
                    .unwrap_or("");
                let config = self.current_runtime_config();
                if illustration_id.is_empty() || illustration_id == "*" {
                    Some(
                        self.theater
                            .render_all_inline_illustrations(
                                session_id,
                                turn_id,
                                &config,
                                &self.event_bus,
                            )
                            .await,
                    )
                } else {
                    let opts = TheaterGenerateCgOptions {
                        prompt: command
                            .payload
                            .get("prompt")
                            .and_then(Value::as_str)
                            .map(ToOwned::to_owned),
                        negative_prompt: command
                            .payload
                            .get("negative_prompt")
                            .and_then(Value::as_str)
                            .map(ToOwned::to_owned),
                        force: command
                            .payload
                            .get("force")
                            .and_then(Value::as_bool)
                            .unwrap_or(false),
                        size: command
                            .payload
                            .get("size")
                            .and_then(Value::as_str)
                            .map(ToOwned::to_owned),
                        quality: command
                            .payload
                            .get("quality")
                            .and_then(Value::as_str)
                            .map(ToOwned::to_owned),
                        provider: command
                            .payload
                            .get("provider")
                            .and_then(Value::as_str)
                            .map(ToOwned::to_owned),
                        model: command
                            .payload
                            .get("model")
                            .and_then(Value::as_str)
                            .map(ToOwned::to_owned),
                        comfy_workflow_id: command
                            .payload
                            .get("comfy_workflow_id")
                            .and_then(Value::as_str)
                            .map(ToOwned::to_owned),
                        use_card_reference: command
                            .payload
                            .get("use_card_reference")
                            .and_then(Value::as_bool),
                    };
                    Some(
                        self.theater
                            .render_inline_illustration(
                                session_id,
                                turn_id,
                                illustration_id,
                                &config,
                                opts,
                                None,
                            )
                            .await,
                    )
                }
            }
            "theater_delete_inline_illustration" => {
                let session_id = command
                    .payload
                    .get("session_id")
                    .and_then(Value::as_str)
                    .unwrap_or("");
                let turn_id = command
                    .payload
                    .get("turn_id")
                    .and_then(Value::as_str)
                    .unwrap_or("");
                let illustration_id = command
                    .payload
                    .get("illustration_id")
                    .and_then(Value::as_str)
                    .unwrap_or("");
                Some(
                    self.theater
                        .delete_inline_illustration(session_id, turn_id, illustration_id)
                        .and_then(|s| serialize_session_for_ipc(&s)),
                )
            }
            "theater_fork_session" => {
                let session_id = command
                    .payload
                    .get("session_id")
                    .or_else(|| command.payload.get("sessionId"))
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .trim();
                let node_id = command
                    .payload
                    .get("node_id")
                    .or_else(|| command.payload.get("nodeId"))
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .trim();
                let new_title = command
                    .payload
                    .get("new_title")
                    .or_else(|| command.payload.get("newTitle"))
                    .or_else(|| command.payload.get("title"))
                    .and_then(Value::as_str)
                    .map(ToOwned::to_owned);
                if session_id.is_empty() || node_id.is_empty() {
                    return Some(Err(AppError::Parse(
                        "theater_fork_session requires non-empty 'session_id' and 'node_id'".into(),
                    )));
                }
                Some(
                    self.theater
                        .fork_session_at_node(session_id, node_id, new_title)
                        .and_then(|session| serialize_session_for_ipc(&session)),
                )
            }
            "theater_export_jsonl" => {
                let session_id = command
                    .payload
                    .get("session_id")
                    .or_else(|| command.payload.get("sessionId"))
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .trim();
                if session_id.is_empty() {
                    return Some(Err(AppError::Parse(
                        "theater_export_jsonl requires non-empty 'session_id'".into(),
                    )));
                }
                Some(self.theater.export_session_jsonl(session_id))
            }
            "theater_import_jsonl" => {
                let card_id = command
                    .payload
                    .get("card_id")
                    .or_else(|| command.payload.get("cardId"))
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .trim();
                let jsonl_content = command
                    .payload
                    .get("jsonl_content")
                    .or_else(|| command.payload.get("jsonlContent"))
                    .or_else(|| command.payload.get("content"))
                    .and_then(Value::as_str)
                    .unwrap_or("");
                let title = command
                    .payload
                    .get("title")
                    .and_then(Value::as_str)
                    .map(ToOwned::to_owned);
                if card_id.is_empty() || jsonl_content.trim().is_empty() {
                    return Some(Err(AppError::Parse(
                        "theater_import_jsonl requires non-empty 'card_id' and 'jsonl_content'"
                            .into(),
                    )));
                }
                Some(
                    self.theater
                        .import_session_jsonl(card_id, jsonl_content, title)
                        .and_then(|session| serialize_session_for_ipc(&session)),
                )
            }
            "theater_export_light_novel" => {
                let session_id = command
                    .payload
                    .get("session_id")
                    .or_else(|| command.payload.get("sessionId"))
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .trim();
                let format = command
                    .payload
                    .get("format")
                    .and_then(Value::as_str)
                    .unwrap_or("markdown")
                    .trim();
                if session_id.is_empty() {
                    return Some(Err(AppError::Parse(
                        "theater_export_light_novel requires non-empty 'session_id'".into(),
                    )));
                }
                Some(self.theater.export_session_light_novel(session_id, format))
            }
            "theater_update_session_cast" => {
                let session_id = command
                    .payload
                    .get("session_id")
                    .or_else(|| command.payload.get("sessionId"))
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .trim();
                if session_id.is_empty() {
                    return Some(Err(AppError::Parse(
                        "theater_update_session_cast requires non-empty 'session_id'".into(),
                    )));
                }
                let guest_card_ids = command
                    .payload
                    .get("guest_card_ids")
                    .or_else(|| command.payload.get("guestCardIds"))
                    .and_then(|v| serde_json::from_value::<Vec<String>>(v.clone()).ok());
                let speaker_voice_map = command
                    .payload
                    .get("speaker_voice_map")
                    .or_else(|| command.payload.get("speakerVoiceMap"))
                    .and_then(|v| serde_json::from_value::<BTreeMap<String, String>>(v.clone()).ok());
                Some(
                    self.theater
                        .update_session_cast(session_id, guest_card_ids, speaker_voice_map)
                        .and_then(|session| serialize_session_for_ipc(&session)),
                )
            }
            "theater_colab_get_state"
            | "theater_colab_save_config"
            | "theater_colab_refresh_accounts"
            | "theater_colab_start_grab"
            | "theater_colab_cancel_grab"
            | "theater_colab_attach_session"
            | "theater_colab_stop" => {
                #[cfg(any(target_os = "android", target_os = "ios"))]
                {
                    let _ = command;
                    return Some(Err(AppError::Unsupported(
                        "Colab ComfyUI 本地 CLI/SSH 隧道仅支持桌面端平台".into(),
                    )));
                }
                #[cfg(not(any(target_os = "android", target_os = "ios")))]
                match action {
                    "theater_colab_get_state" => Some(Ok(json!({
                        "config": self.theater.colab_comfy.get_config(),
                        "status": self.theater.colab_comfy.snapshot(),
                    }))),
                    "theater_colab_save_config" => {
                        let raw = command.payload.get("config").cloned().unwrap_or(Value::Null);
                        let clear_hf_token = command
                            .payload
                            .get("clear_hf_token")
                            .or_else(|| command.payload.get("clearHfToken"))
                            .or_else(|| raw.get("clear_hf_token"))
                            .or_else(|| raw.get("clearHfToken"))
                            .and_then(Value::as_bool)
                            .unwrap_or(false);
                        let parsed = serde_json::from_value::<ColabComfyConfig>(raw)
                            .map_err(|e| AppError::Parse(format!("Colab 配置格式无效：{e}")));
                        Some(parsed.and_then(|cfg| {
                            let saved = self
                                .theater
                                .colab_comfy
                                .save_config_with_options(cfg, clear_hf_token)?;
                            Ok(json!({
                                "config": saved,
                                "status": self.theater.colab_comfy.snapshot(),
                            }))
                        }))
                    }
                    "theater_colab_refresh_accounts" => {
                        let usages = self.theater.colab_comfy.refresh_accounts().await;
                        Some(Ok(json!({
                            "accountUsages": usages,
                            "status": self.theater.colab_comfy.snapshot(),
                        })))
                    }
                    "theater_colab_start_grab" => Some(
                        self.theater
                            .colab_comfy
                            .start_grab(self.event_bus.clone())
                            .map(|status| json!({ "status": status })),
                    ),
                    "theater_colab_cancel_grab" => {
                        self.theater.colab_comfy.cancel_grab(&self.event_bus);
                        Some(Ok(json!({
                            "status": self.theater.colab_comfy.snapshot(),
                        })))
                    }
                    "theater_colab_attach_session" => {
                        let command_name = command
                            .payload
                            .get("command")
                            .and_then(Value::as_str)
                            .unwrap_or("colab")
                            .to_string();
                        let account_name = command
                            .payload
                            .get("account")
                            .and_then(Value::as_str)
                            .unwrap_or(&command_name)
                            .to_string();
                        let session_name = command
                            .payload
                            .get("session_name")
                            .and_then(Value::as_str)
                            .unwrap_or("")
                            .trim()
                            .to_string();
                        let gpu_hint = command
                            .payload
                            .get("gpu")
                            .and_then(Value::as_str)
                            .map(ToOwned::to_owned);
                        if session_name.is_empty() {
                            Some(Err(AppError::Config("请指定要挂载的 Colab 会话名称".into())))
                        } else {
                            Some(
                                self.theater
                                    .colab_comfy
                                    .attach_session(
                                        command_name,
                                        account_name,
                                        session_name,
                                        gpu_hint,
                                        self.event_bus.clone(),
                                    )
                                    .map(|status| json!({ "status": status })),
                            )
                        }
                    }
                    "theater_colab_stop" => {
                        let stop_remote_vm = command
                            .payload
                            .get("stop_remote_vm")
                            .and_then(Value::as_bool)
                            .unwrap_or(true);
                        let explicit_command = command.payload.get("command").and_then(Value::as_str);
                        let explicit_session = command.payload.get("session_name").and_then(Value::as_str);
                        Some(
                            self.theater
                                .colab_comfy
                                .stop_instance(
                                    stop_remote_vm,
                                    explicit_command,
                                    explicit_session,
                                    &self.event_bus,
                                )
                                .await
                                .map(|status| json!({ "status": status })),
                        )
                    }
                    _ => unreachable!(),
                }
            }
            "theater_sync_config" => {
                let raw_patch = command
                    .payload
                    .get("patch")
                    .or_else(|| command.payload.get("config"))
                    .cloned()
                    .unwrap_or_else(|| command.payload.clone());
                let patch = match serde_json::from_value::<TheaterSyncConfigPatch>(raw_patch) {
                    Ok(p) => p,
                    Err(e) => {
                        return Some(Err(AppError::Parse(format!(
                            "Invalid theater_sync_config payload: {e}"
                        ))))
                    }
                };
                Some(self.theater.save_sync_config(patch).map(|cfg| {
                    json!({
                        "ok": true,
                        "deviceId": cfg.device_id,
                        "config": cfg.to_public_json(),
                        "localCounts": self.theater.sync_local_counts(),
                    })
                }))
            }
            "theater_sync_now" => {
                let saved = match self.theater.load_sync_config() {
                    Ok(c) => c,
                    Err(e) => return Some(Err(e)),
                };
                let target = command
                    .payload
                    .get("target")
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .unwrap_or("lan")
                    .to_ascii_lowercase();
                let include_avatars = command
                    .payload
                    .get("includeAvatars")
                    .or_else(|| command.payload.get("include_avatars"))
                    .and_then(Value::as_bool)
                    .unwrap_or(true);
                let include_api_keys = command
                    .payload
                    .get("includeApiKeys")
                    .or_else(|| command.payload.get("include_api_keys"))
                    .and_then(Value::as_bool)
                    .unwrap_or(saved.sync_api_keys);

                let result = match target.as_str() {
                    "lan" => {
                        let lan_url = command
                            .payload
                            .get("lanUrl")
                            .or_else(|| command.payload.get("lan_url"))
                            .and_then(Value::as_str)
                            .map(str::trim)
                            .filter(|s| !s.is_empty())
                            .map(ToOwned::to_owned)
                            .unwrap_or(saved.lan_url);
                        let token = command
                            .payload
                            .get("pairingToken")
                            .or_else(|| command.payload.get("pairing_token"))
                            .or_else(|| command.payload.get("lanToken"))
                            .or_else(|| command.payload.get("lan_token"))
                            .and_then(Value::as_str)
                            .map(str::trim)
                            .filter(|s| !s.is_empty())
                            .map(ToOwned::to_owned)
                            .unwrap_or(saved.lan_token);
                        self.theater
                            .sync_with_lan_peer(&lan_url, &token, include_avatars, include_api_keys)
                            .await
                    }
                    "webdav" => {
                        let webdav_url = command
                            .payload
                            .get("webdavUrl")
                            .or_else(|| command.payload.get("webdav_url"))
                            .and_then(Value::as_str)
                            .map(str::trim)
                            .filter(|s| !s.is_empty())
                            .map(ToOwned::to_owned)
                            .unwrap_or(saved.webdav_url);
                        let username = command
                            .payload
                            .get("webdavUsername")
                            .or_else(|| command.payload.get("webdav_username"))
                            .and_then(Value::as_str)
                            .map(str::trim)
                            .filter(|s| !s.is_empty())
                            .map(ToOwned::to_owned)
                            .unwrap_or(saved.webdav_username);
                        let password = command
                            .payload
                            .get("webdavPassword")
                            .or_else(|| command.payload.get("webdav_password"))
                            .and_then(Value::as_str)
                            .filter(|s| !s.is_empty())
                            .map(ToOwned::to_owned)
                            .unwrap_or(saved.webdav_password);
                        self.theater
                            .sync_with_webdav(
                                &webdav_url,
                                &username,
                                &password,
                                include_avatars,
                                include_api_keys,
                            )
                            .await
                    }
                    other => Err(AppError::Parse(format!(
                        "Unsupported theater_sync_now target '{other}' (expected 'lan' or 'webdav')"
                    ))),
                };

                // If API keys were synced into Config/setting.yaml, refresh in-memory RuntimeConfig.
                if include_api_keys && result.is_ok() {
                    let cfg_dir = self.theater.project_root.join("Config");
                    if let Ok(mut reloaded) =
                        crate::infra::loader::config::load_runtime_config(&cfg_dir)
                    {
                        reloaded.resolve();
                        if let Ok(mut guard) = self.config.write() {
                            *guard = reloaded;
                        }
                    }
                }

                Some(result.and_then(|report| serde_json::to_value(report).map_err(AppError::from)))
            }
            _ => None,
        }
    }

    /// Synchronously stop any active managed Colab VM on desktop app exit (bounded 7s timeout)
    /// when `stop_vm_on_app_exit` is enabled so cloud Compute Units are not leaked after exit.
    pub fn stop_colab_on_app_exit(&self) {
        if let Some(outcome) = self
            .theater
            .colab_comfy
            .stop_active_vm_synchronously_for_exit(std::time::Duration::from_secs(7))
        {
            tracing::info!("Colab app-exit stop hook finished: {outcome}");
        }
    }
}
