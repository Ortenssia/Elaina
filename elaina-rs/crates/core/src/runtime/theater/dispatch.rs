//! `AppRuntime` command dispatch for all `theater_*` read/write IPC scopes.

use super::*;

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
            Some(
                theater
                    .get_session(session_id)
                    .and_then(|s| serde_json::to_value(s).map_err(AppError::from)),
            )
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
                        .and_then(|session| serde_json::to_value(session).map_err(AppError::from)),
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
                    .and_then(|session| serde_json::to_value(session).map_err(AppError::from));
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
                                import_ruby_json,
                            )
                            .map(|session| json!({ "ok": true, "session": session })),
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
                        .map(|session| json!({ "ok": true, "session": session })),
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
                        .and_then(|s| serde_json::to_value(s).map_err(AppError::from)),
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
                        .and_then(|s| serde_json::to_value(s).map_err(AppError::from)),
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
                            .and_then(|p| serde_json::to_value(p).map_err(AppError::from)),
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
                        .and_then(|p| serde_json::to_value(p).map_err(AppError::from)),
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
                            .and_then(|w| serde_json::to_value(w).map_err(AppError::from)),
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
                        .and_then(|w| serde_json::to_value(w).map_err(AppError::from)),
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
                        .and_then(|session| serde_json::to_value(session).map_err(AppError::from)),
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
                    .and_then(Value::as_str);
                let config = self.current_runtime_config();
                Some(
                    self.theater
                        .prepare_turn_request(
                            session_id,
                            mode,
                            text,
                            explicit_parent,
                            node_id,
                            guided_instruction,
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
                let config = self.current_runtime_config();
                Some(self.theater.finalize_pending_turn(
                    pending_token,
                    processed_text,
                    &storage_mutations,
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
                    .and_then(Value::as_str);
                let request_override = parse_prepared_request_override(&command.payload);
                let config = self.current_runtime_config();
                Some(
                    self.theater
                        .send_turn_with_override(
                            session_id,
                            text,
                            explicit_parent,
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
                        .and_then(|s| serde_json::to_value(s).map_err(AppError::from)),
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
                let config = self.current_runtime_config();
                Some(
                    self.theater
                        .generate_card_cover(card_id, prompt, &config)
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
                        .and_then(|session| serde_json::to_value(session).map_err(AppError::from)),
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
                        .and_then(|session| serde_json::to_value(session).map_err(AppError::from)),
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
                        .and_then(|session| serde_json::to_value(session).map_err(AppError::from)),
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
                let request_override = parse_prepared_request_override(&command.payload);
                let config = self.current_runtime_config();
                Some(
                    self.theater
                        .regenerate_node_with_override(
                            session_id,
                            node_id,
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
                let request_override = parse_prepared_request_override(&command.payload);
                let config = self.current_runtime_config();
                Some(
                    self.theater
                        .continue_node_with_override(
                            session_id,
                            node_id,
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
                let config = self.current_runtime_config();
                Some(
                    self.theater
                        .draft_cg_prompt_for_turn(session_id, turn_id, &config)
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
                        .and_then(|s| serde_json::to_value(s).map_err(AppError::from)),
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
            _ => None,
        }
    }
}
