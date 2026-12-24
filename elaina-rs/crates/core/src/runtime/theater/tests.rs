use super::*;
use crate::domain::stage::BUILTIN_PERSONA_TRAVELER_ID;

#[test]
fn theater_manager_seeds_companion_enforces_firewall_and_supports_rewind() {
    let root = std::env::temp_dir().join(format!(
        "elaina_theater_test_{}",
        crate::interface::new_protocol_id("t")
    ));
    let mgr = TheaterManager::new(&root);

    // Built-in Elaina preset exists by default.
    let snap = mgr.snapshot().unwrap();
    assert_eq!(snap["cards"][0]["id"], BUILTIN_ELAINA_CARD_ID);

    // Import an external JSON Chara Card v2/v3 with CBS macros + alternate greetings -> strictly Isolated.
    let card_json = serde_json::json!({
        "spec": "chara_card_v3",
        "data": {
            "name": "Fran",
            "description": "Stardust Witch guiding {{user}}.",
            "first_mes": "*smiles softly* 好久不见，{{char}}一直在等{{user}}。",
            "alternate_greetings": ["*waves gently* 第二条开场白，{{user}}。"],
            "mes_example": "<START>\n{{char}}: 保持优雅。",
            "post_history_instructions": "Keep {{char}} mentor-like for {{user}}."
        }
    })
    .to_string();
    let card = mgr.import_card_bytes(card_json.as_bytes()).unwrap();
    assert_eq!(card.memory_scope, MemoryScope::Isolated);

    let session = mgr.create_session(&card.id, None, None).unwrap();
    assert_eq!(session.turns.len(), 1);
    assert_eq!(session.memory_scope, MemoryScope::Isolated);
    let opening = &session.turns[0].beats[0];
    assert!(opening.display_text.contains("Fran一直在等旅人"));
    assert!(!opening.speech_text.contains('*'));
    assert!(opening.speech_text.contains("好久不见"));

    let alt_session = mgr.create_session(&card.id, None, Some(1)).unwrap();
    assert!(alt_session.turns[0].beats[0].display_text.contains("第二条开场白"));

    let cbs = CbsContext {
        char_name: &card.name,
        user_name: "旅人",
        session_id: &session.id,
        turn_index: 1,
    };
    let mut local_vars = BTreeMap::new();
    let mut global_vars = BTreeMap::new();
    let mut cbs_state = CbsRuntimeState {
        local_vars: &mut local_vars,
        global_vars: &mut global_vars,
        last_user_message: "",
        last_char_message: "",
        stat_data: None,
        generation_type: "normal",
        model_name: "",
    };
    let preset = default_direct_narrative_preset();
    let assembled = assemble_theater_prompt(
        PromptAssemblyInput {
            preset: &preset,
            card: &card,
            history: &[],
            current_user_text: "你好",
            lore_hits: &[],
            companion_facts: &[],
            stage_state_note: "",
            voice_lang: "ja",
            regex_scripts: &[],
            user_persona_name: "旅人",
            user_persona_description: "",
            story_summary: "",
            author_note: "",
            author_note_depth: 4,
            author_note_role: PromptRole::System,
            prune_old_status_blocks: true,
            keep_recent_status_turns: 2,
            hidden_archived_turns: 0,
            history_window_anchor_node_id: None,
            sink_green_light_to_tail: false,
            stat_data: None,
            all_lorebook_entries: &[],
            all_lorebook_book_names: &[],
            guided_instruction: None,
            memory_tables: &[],
            memory_table_enabled: false,
            memory_table_auto_extract: false,
            recalled_memories: &[],
            inject_typography_guide: false,
        },
        &cbs,
        &mut cbs_state,
    );
    let joined: String = assembled
        .trace
        .messages
        .iter()
        .map(|m| m.content.as_str())
        .collect::<Vec<_>>()
        .join("\n");
    assert!(joined.contains("保持优雅"));
    assert!(joined.contains("Keep Fran mentor-like for 旅人."));

    let updated_card = mgr
        .update_card_voice_binding(
            &card.id,
            Some(VoiceBinding {
                provider: Some("gpt-sovits-v5turbo".into()),
                model: "Fran".into(),
                language: "ja".into(),
                speaker: None,
                style: None,
                ref_audio_path: Some("Data/Theater/fran_ref.wav".into()),
            }),
        )
        .unwrap();
    assert_eq!(
        updated_card.voice_binding.as_ref().unwrap().model,
        "Fran"
    );

    // Memory Firewall blocks sharing companion memory for external imported cards.
    let err = mgr
        .update_session_settings(
            &session.id,
            Some(MemoryScope::CompanionShared),
            None,
            None,
            None,
            None,
            None,
        )
        .unwrap_err();
    assert!(err.to_string().contains("记忆防火墙"));

    // Rewind to 0 turns works cleanly.
    let rewound = mgr.rewind_to_turn(&session.id, 0).unwrap();
    assert_eq!(rewound.turns.len(), 0);

    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn parses_valid_ndjson_with_sparks_and_falls_back_on_plain_prose() {
    let ndjson = format!(
        "{{\"type\":\"stage_beat\",\"schemaId\":\"{STAGE_BEAT_SCHEMA_ID}\",\"sequence\":1,\"surface\":\"theater\",\"speakerId\":\"伊蕾娜\",\"displayText\":\"红茶还热着呢。\",\"speechText\":\"紅茶はまだ温かいわよ。\",\"speechLanguage\":\"ja\",\"emotion\":\"gentle\",\"pauseAfterMs\":250,\"finalBeat\":true}}\n{{\"type\":\"sparks\",\"actions\":[\"端起茶杯\",\"问她旅途见闻\"]}}"
    );
    let (beats, sparks) = parse_theater_output(&ndjson, "伊蕾娜", "ja");
    assert_eq!(beats.len(), 1);
    assert_eq!(beats[0].display_text, "红茶还热着呢。");
    assert_eq!(sparks, vec!["端起茶杯", "问她旅途见闻"]);

    let (fallback_beats, fallback_sparks) =
        parse_theater_output("雨滴落在屋檐上，她转过头来微笑。", "伊蕾娜", "ja");
    assert_eq!(fallback_beats.len(), 1);
    assert!(fallback_beats[0].display_text.contains("雨滴"));
    assert_eq!(fallback_sparks.len(), 3);
}

#[test]
fn story_tree_supports_edit_branch_select_and_prune() {
    let root = std::env::temp_dir().join(format!(
        "elaina_theater_tree_test_{}",
        crate::interface::new_protocol_id("t")
    ));
    let mgr = TheaterManager::new(&root);
    let session = mgr.create_session(BUILTIN_ELAINA_CARD_ID, None, None).unwrap();
    assert_eq!(session.story_nodes.len(), 1);
    let root_id = session.story_nodes[0].id.clone();

    // In-place edit updates both story_nodes and active turns.
    let edited = mgr
        .edit_node(&session.id, &root_id, None, Some("改写后的开场白内容。".into()), None)
        .unwrap();
    assert_eq!(edited.turns[0].beats[0].display_text, "改写后的开场白内容。");

    // Append two sibling branches under root directly to verify tree switching & pruning.
    {
        let mut catalog = mgr.lock_catalog();
        let s = catalog.sessions.iter_mut().find(|s| s.id == session.id).unwrap();
        let mk_node = |id: &str, prompt: &str, reply: &str| TheaterStoryNode {
            id: id.into(),
            parent_id: Some(root_id.clone()),
            user_input: Some(prompt.into()),
            stage_turn: TheaterTurn {
                id: id.into(),
                role: "stage".into(),
                user_input: None,
                beats: vec![StageBeat {
                    schema_id: STAGE_BEAT_SCHEMA_ID.into(),
                    sequence: 1,
                    surface: StageSurface::Theater,
                    speaker_id: "伊蕾娜".into(),
                    display_text: reply.into(),
                    speech_text: reply.into(),
                    speech_language: "ja".into(),
                    emotion: "gentle".into(),
                    motion: "none".into(),
                    posture: None,
                    pause_after_ms: 200,
                    presence_level: PresenceLevel::L3Dialogue,
                    camera: None,
                    scene_directive: None,
                    final_beat: true,
                }],
                suggested_actions: Vec::new(),
                background_path: None,
                cg_path: None,
                thinking_text: None,
                metrics: None,
                stat_data: None,
                raw_output: None,
                extra: serde_json::Map::new(),
                created_at: Utc::now().to_rfc3339(),
            },
            stat_data: None,
            memory_tables: None,
            variables: None,
            lorebook_state: None,
            extra: serde_json::Map::new(),
            created_at: Utc::now().to_rfc3339(),
        };
        s.story_nodes.push(mk_node("branch_a", "向左走", "走向钟楼。"));
        s.story_nodes.push(mk_node("branch_b", "向右走", "走向港湾。"));
        s.active_leaf_id = Some("branch_b".into());
        s.rebuild_active_turns();
        mgr.save_catalog(&catalog).unwrap();
    }

    let switched = mgr.select_node(&session.id, "branch_a", true).unwrap();
    assert_eq!(switched.active_leaf_id.as_deref(), Some("branch_a"));
    assert_eq!(switched.turns.last().unwrap().beats[0].display_text, "走向钟楼。");

    let pruned = mgr.delete_node(&session.id, "branch_a").unwrap();
    assert_eq!(pruned.story_nodes.len(), 2);
    assert_eq!(pruned.active_leaf_id.as_deref(), Some("branch_b"));

    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn codex_presets_worldbooks_and_session_bindings_persist() {
    let root = std::env::temp_dir().join(format!(
        "elaina_theater_codex_test_{}",
        crate::interface::new_protocol_id("c")
    ));
    let mgr = TheaterManager::new(&root);

    let snap = mgr.snapshot().unwrap();
    assert!(snap["presets"].as_array().unwrap().len() >= 2);
    assert_eq!(snap["activePresetId"], BUILTIN_PRESET_DIRECT_ID);

    let preset_json = r#"{
        "name": "测试酒馆预设",
        "temperature": 1.1,
        "openai_max_tokens": 2000,
        "assistant_prefill": "（月光洒落）",
        "prompts": [
            {"identifier": "main", "name": "主规则", "role": "system", "content": "忠实演绎 {{char}}。"},
            {"identifier": "chatHistory", "name": "历史", "marker": true}
        ]
    }"#;
    let preset = mgr.import_preset_json(preset_json, None).unwrap();
    assert_eq!(preset.name, "测试酒馆预设");

    let wb_json = r#"{
        "name": "异界词典",
        "entries": {
            "0": {"uid": 0, "key": ["星尘胸针"], "comment": "星尘胸针", "content": "魔女的最高荣耀象征。", "position": 0}
        }
    }"#;
    let wb = mgr.import_worldbook_json(wb_json, None).unwrap();
    let hits = mgr.test_worldbook(&wb.id, "她摸了摸星尘胸针。").unwrap();
    assert_eq!(hits.len(), 1);
    assert_eq!(hits[0].entry_name, "星尘胸针");

    let session = mgr.create_session(BUILTIN_ELAINA_CARD_ID, None, None).unwrap();
    let updated = mgr
        .update_session_settings(
            &session.id,
            None,
            None,
            Some(Some(preset.id.clone())),
            Some(vec![wb.id.clone()]),
            Some(Some("deepseek".into())),
            Some(Some("deepseek-chat".into())),
        )
        .unwrap();
    assert_eq!(updated.preset_id.as_deref(), Some(preset.id.as_str()));
    assert_eq!(updated.worldbook_ids, vec![wb.id.clone()]);
    assert_eq!(updated.provider_override.as_deref(), Some("deepseek"));
    assert_eq!(updated.model_override.as_deref(), Some("deepseek-chat"));

    // Creating a second session for the same card must auto-inherit remembered worldbook bindings
    let inherited_session = mgr.create_session(BUILTIN_ELAINA_CARD_ID, None, None).unwrap();
    assert_eq!(inherited_session.worldbook_ids, vec![wb.id.clone()]);

    // Card declaring `extensions.world` must auto-mount matching external worldbook by name
    let linked_card_json = serde_json::json!({
        "spec": "chara_card_v2",
        "data": {
            "name": "港湾守望者",
            "first_mes": "海风吹过灯塔。",
            "extensions": {
                "world": "异界词典.json"
            }
        }
    })
    .to_string();
    let linked_card = mgr.import_card_bytes(linked_card_json.as_bytes()).unwrap();
    let linked_sess = mgr.create_session(&linked_card.id, None, None).unwrap();
    assert!(linked_sess.worldbook_ids.is_empty());
    {
        let guard = mgr.lock_catalog();
        let active_wbs = collect_active_worldbooks(&guard, &linked_sess, Some(&linked_card));
        assert!(
            active_wbs.iter().any(|w| w.id == wb.id),
            "dedicated external worldbook matching card extensions.world must auto-mount"
        );
    }

    // Verify per-model profile persistence, preset override precedence & custom pricing
    let saved_prof = mgr
        .save_model_profile(TheaterModelProfile {
            id: String::new(),
            provider: "deepseek".into(),
            model: "deepseek-chat".into(),
            display_name: Some("DeepSeek V3".into()),
            vendor_logo: Some("deepseek".into()),
            temperature: Some(1.25),
            top_p: None,
            top_k: None,
            frequency_penalty: None,
            presence_penalty: None,
            max_tokens: Some(4096),
            context_budget_chars: Some(48_000),
            thinking_mode: Some("disabled".into()),
            role_merge_strategy: None,
            prefill_mode: None,
            include_stream_usage: Some(true),
            price_input_per_m: Some(2.0),
            price_cached_input_per_m: Some(0.5),
            price_output_per_m: Some(8.0),
            price_currency: Some("CNY".into()),
            notes: "中转站自定义配置".into(),
            updated_at: String::new(),
        })
        .unwrap();
    let overridden = apply_model_profile_to_preset(&preset, &saved_prof);
    assert_eq!(overridden.sampling.max_tokens, Some(4096));
    assert_eq!(overridden.sampling.temperature, Some(1.25));
    assert_eq!(overridden.sampling.context_budget_chars, 48_000);
    assert_eq!(overridden.sampling.thinking_mode.as_deref(), Some("disabled"));

    // Verify OpenAI/DeepSeek usage normalization + cache hit ratio + custom profile pricing
    let metrics = build_theater_turn_metrics(
        Some(&json!({
            "prompt_tokens": 2000,
            "completion_tokens": 400,
            "prompt_tokens_details": { "cached_tokens": 1500 }
        })),
        4000,
        800,
        "deepseek",
        "deepseek-chat",
        620,
        8620,
        8000,
        Some(&saved_prof),
    );
    assert!(!metrics.usage_estimated);
    assert_eq!(metrics.cached_tokens, 1500);
    assert!((metrics.cache_hit_ratio - 0.75).abs() < 0.01);
    assert!((metrics.tps - 50.0).abs() < 0.5);
    assert!(metrics.estimated_cost_usd.unwrap_or(0.0) > 0.0);

    let reloaded = TheaterManager::new(&root);
    let reloaded_snap = reloaded.snapshot().unwrap();
    assert!(reloaded_snap["presets"]
        .as_array()
        .unwrap()
        .iter()
        .any(|p| p["id"] == preset.id));
    assert!(reloaded_snap["worldbooks"]
        .as_array()
        .unwrap()
        .iter()
        .any(|w| w["id"] == wb.id));
    assert!(reloaded_snap["modelProfiles"]
        .as_array()
        .unwrap()
        .iter()
        .any(|m| m["id"] == saved_prof.id));

    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn merge_continued_prose_deduplicates_seam_and_thinking_stays_out_of_history() {
    let merged = merge_continued_prose(
        "你下意识地轻哼了一声，顺着脚踝一路漫",
        "一路漫上小腿肚。\n[STATUS]\n堕落值:12\n[/STATUS]",
    );
    assert_eq!(
        merged,
        "你下意识地轻哼了一声，顺着脚踝一路漫上小腿肚。\n[STATUS]\n堕落值:12\n[/STATUS]"
    );

    let merged_status = merge_continued_prose("她轻轻眨了眨眼。", "[STATUS]\n好感:80\n[/STATUS]");
    assert_eq!(merged_status, "她轻轻眨了眨眼。\n\n[STATUS]\n好感:80\n[/STATUS]");

    let turn_with_cot = TheaterTurn {
        id: "turn_cot".into(),
        role: "stage".into(),
        user_input: None,
        beats: vec![StageBeat {
            schema_id: STAGE_BEAT_SCHEMA_ID.into(),
            sequence: 1,
            surface: StageSurface::Theater,
            speaker_id: "伊蕾娜".into(),
            display_text: "「茶已经沏好了。」".into(),
            speech_text: "茶已经沏好了。".into(),
            speech_language: "zh".into(),
            emotion: "gentle".into(),
            motion: "none".into(),
            posture: None,
            pause_after_ms: 200,
            presence_level: PresenceLevel::L3Dialogue,
            camera: None,
            scene_directive: None,
            final_beat: true,
        }],
        suggested_actions: Vec::new(),
        background_path: None,
        cg_path: None,
        thinking_text: Some("隐藏思考链：这一句要保持轻快语气。".into()),
        metrics: None,
        stat_data: None,
        raw_output: None,
        extra: serde_json::Map::new(),
        created_at: Utc::now().to_rfc3339(),
    };
    let pairs = turns_to_history_pairs(&[turn_with_cot]);
    assert_eq!(pairs.len(), 1);
    assert_eq!(pairs[0].assistant_text, "「茶已经沏好了。」");
    assert!(!pairs[0].assistant_text.contains("隐藏思考链"));
}

#[test]
fn user_persona_crud_and_session_notes_persist_across_reload() {
    let root = std::env::temp_dir().join(format!(
        "elaina_theater_persona_test_{}",
        crate::interface::new_protocol_id("p")
    ));
    let mgr = TheaterManager::new(&root);

    let snap = mgr.snapshot().unwrap();
    assert_eq!(snap["defaultPersonaId"], BUILTIN_PERSONA_TRAVELER_ID);

    let custom = mgr
        .save_persona(UserPersona {
            id: String::new(),
            name: "林澄".into(),
            description: "魔导机械系二年级生，性格沉稳。".into(),
            avatar_path: None,
            updated_at: String::new(),
        })
        .unwrap();
    mgr.set_default_persona(&custom.id).unwrap();

    let card_json = serde_json::json!({
        "spec": "chara_card_v2",
        "data": {
            "name": "陆星澜",
            "first_mes": "学长{{user}}，修魔导器的零件带齐了吗？"
        }
    })
    .to_string();
    let card = mgr.import_card_bytes(card_json.as_bytes()).unwrap();
    let session = mgr.create_session(&card.id, None, None).unwrap();
    assert!(session.turns[0].beats[0].display_text.contains("学长林澄"));
    assert_eq!(session.persona_id.as_deref(), Some(custom.id.as_str()));

    let updated = mgr
        .update_session_narrative_meta(
            &session.id,
            Some(Some(custom.id.clone())),
            None,
            Some("保持黄昏柔和氛围".into()),
            Some(3),
            Some(PromptRole::System),
            Some("二人已在旧教学楼修好恒温魔导器。".into()),
        )
        .unwrap();
    assert_eq!(updated.author_note, "保持黄昏柔和氛围");
    assert_eq!(updated.author_note_depth, 3);
    assert_eq!(updated.story_summary, "二人已在旧教学楼修好恒温魔导器。");

    // Switch to card-native identity mode with a per-session call-name override
    let native_updated = mgr
        .update_session_narrative_meta(
            &session.id,
            Some(Some(PERSONA_CARD_NATIVE_ID.into())),
            Some(Some("克莱因".into())),
            None,
            None,
            None,
            None,
        )
        .unwrap();
    assert_eq!(
        native_updated.persona_id.as_deref(),
        Some(PERSONA_CARD_NATIVE_ID)
    );
    assert_eq!(native_updated.user_name_override.as_deref(), Some("克莱因"));
    {
        let catalog_guard = mgr.lock_catalog();
        let effective = resolve_effective_persona(&catalog_guard, Some(&native_updated));
        assert_eq!(effective.id, PERSONA_CARD_NATIVE_ID);
        assert_eq!(effective.name, "克莱因");
        assert!(
            effective.description.is_empty(),
            "card-native mode must suppress external persona description"
        );
    }

    // Creating a second session for the same card must auto-inherit the card persona preference
    let second_session = mgr.create_session(&card.id, None, None).unwrap();
    assert_eq!(
        second_session.persona_id.as_deref(),
        Some(PERSONA_CARD_NATIVE_ID)
    );
    assert_eq!(second_session.user_name_override.as_deref(), Some("克莱因"));
    assert!(second_session.turns[0].beats[0]
        .display_text
        .contains("学长克莱因"));

    let renamed = mgr.rename_session(&session.id, "旧教学楼·恒温魔导器篇").unwrap();
    assert_eq!(renamed.title, "旧教学楼·恒温魔导器篇");

    let reloaded = TheaterManager::new(&root);
    let reloaded_session = reloaded.get_session(&session.id).unwrap();
    assert_eq!(reloaded_session.title, "旧教学楼·恒温魔导器篇");
    assert_eq!(reloaded_session.author_note, "保持黄昏柔和氛围");
    assert_eq!(reloaded_session.author_note_depth, 3);
    assert_eq!(reloaded_session.story_summary, "二人已在旧教学楼修好恒温魔导器。");
    assert_eq!(
        reloaded_session.persona_id.as_deref(),
        Some(PERSONA_CARD_NATIVE_ID)
    );
    assert_eq!(
        reloaded_session.user_name_override.as_deref(),
        Some("克莱因")
    );

    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn inherited_thinking_mode_does_not_leak_across_providers() {
    let mut config = RuntimeConfig::default();
    config.reason_primary.provider = "DeepSeek".into();
    config.reason_primary.model = "deepseek-v4-flash".into();
    config.reason_primary.thinking_mode = Some("disabled".into());

    assert_eq!(
        resolve_inherited_thinking_mode(&config, "DeepSeek", "deepseek-v4-flash"),
        Some("disabled")
    );
    assert_eq!(
        resolve_inherited_thinking_mode(&config, "Gemini", "gemini-4-argon"),
        None
    );
    assert_eq!(
        resolve_inherited_thinking_mode(&config, "DeepSeek", "deepseek-v4-pro"),
        None
    );
}

#[test]
fn non_streaming_fallback_only_triggers_when_streaming_unsupported() {
    assert!(should_fallback_to_non_streaming(&AppError::Unsupported(
        "stream disabled".into()
    )));
    assert!(should_fallback_to_non_streaming(&AppError::Api(
        "Streaming theater chat provider returned HTTP 400: stream is not supported".into()
    )));
    assert!(!should_fallback_to_non_streaming(&AppError::Api(
        "[timeout] Streaming theater chat timed out waiting for response headers after 30s"
            .into()
    )));
    assert!(!should_fallback_to_non_streaming(&AppError::Api(
        "Streaming theater chat provider returned HTTP 400: invalid thinkingBudget".into()
    )));
    assert!(!should_fallback_to_non_streaming(&AppError::Api(
        "Streaming theater chat provider returned HTTP 429: quota exceeded".into()
    )));

    assert!(should_retry_continue_without_prefill(&AppError::Api(
        "Streaming theater chat provider returned HTTP 400: conversation must end with a user message".into()
    )));
    assert!(!should_retry_continue_without_prefill(&AppError::Api(
        "[timeout] Streaming theater chat timed out waiting for response headers after 30s"
            .into()
    )));
}

#[test]
fn chronicles_respect_branch_isolation_hide_covered_turns_and_promote_to_worldbook() {
    let dir = std::env::temp_dir().join(format!(
        "elaina_theater_chronicle_test_{}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    let mgr = TheaterManager::new(&dir);
    let sess = mgr.create_session(BUILTIN_ELAINA_CARD_ID, None, None).unwrap();

    // Populate a branching tree: n1 -> n2 -> n3a (Branch A), and n1 -> n2b (Branch B)
    let make_node = |id: &str, parent: Option<&str>, prose: &str| TheaterStoryNode {
        id: id.into(),
        parent_id: parent.map(ToOwned::to_owned),
        user_input: Some(format!("input_{id}")),
        stage_turn: TheaterTurn {
            id: id.into(),
            role: "stage".into(),
            user_input: None,
            beats: vec![StageBeat {
                schema_id: "elaina.stage_beat.v1".into(),
                sequence: 1,
                surface: StageSurface::Theater,
                speaker_id: "伊蕾娜".into(),
                display_text: prose.into(),
                speech_text: prose.into(),
                speech_language: "zh".into(),
                emotion: "gentle".into(),
                motion: "none".into(),
                posture: None,
                presence_level: Default::default(),
                pause_after_ms: 0,
                camera: None,
                scene_directive: None,
                final_beat: true,
            }],
            suggested_actions: Vec::new(),
            background_path: None,
            cg_path: None,
            thinking_text: None,
            metrics: None,
            stat_data: None,
            raw_output: None,
            extra: serde_json::Map::new(),
            created_at: "2026-12-09T00:00:00Z".into(),
        },
        stat_data: None,
        memory_tables: None,
        variables: None,
        lorebook_state: None,
        extra: serde_json::Map::new(),
        created_at: "2026-12-09T00:00:00Z".into(),
    };

    let chron_a = TheaterChronicleEntry {
        id: "chron_branch_a".into(),
        title: "第 1–2 幕小结".into(),
        tier: "small".into(),
        covered_node_ids: vec!["n1".into(), "n2".into()],
        start_chapter: 1,
        end_chapter: 2,
        content: "伊蕾娜在雨夜修好了古钟。".into(),
        hide_covered_turns: true,
        enabled: true,
        created_at: "2026-12-09T00:01:00Z".into(),
    };

    {
        let mut cat = mgr.lock_catalog();
        let s = cat.sessions.iter_mut().find(|x| x.id == sess.id).unwrap();
        s.story_nodes = vec![
            make_node("n1", None, "第一幕原文"),
            make_node("n2", Some("n1"), "第二幕原文"),
            make_node("n3a", Some("n2"), "第三幕A分支"),
            make_node("n2b", Some("n1"), "第二幕B分支"),
        ];
        s.active_leaf_id = Some("n3a".into());
        s.chronicles.push(chron_a);
        mgr.save_catalog(&cat).unwrap();
    }

    let loaded = mgr.get_session(&sess.id).unwrap();
    // Branch A contains n1, n2, n3a -> chronicle active and hides n1 & n2 (keeping n3a visible!)
    let branch_a_ids = ["n1", "n2", "n3a"];
    let branch_a_set: std::collections::HashSet<&str> = branch_a_ids.iter().copied().collect();
    let active_a = loaded.active_chronicles_for_nodes(&branch_a_set);
    assert_eq!(active_a.len(), 1);
    let hidden_a = loaded.hidden_node_ids_for_stage_order(&branch_a_ids);
    assert!(hidden_a.contains("n1") && hidden_a.contains("n2") && !hidden_a.contains("n3a"));
    assert!(loaded.compose_branch_summary(&branch_a_set).contains("修好了古钟"));

    // Branch B contains n1, n2b (NOT n2) -> Branch A's chronicle MUST NOT leak!
    let branch_b_ids = ["n1", "n2b"];
    let branch_b_set: std::collections::HashSet<&str> = branch_b_ids.iter().copied().collect();
    assert!(loaded.active_chronicles_for_nodes(&branch_b_set).is_empty());
    assert!(loaded.hidden_node_ids_for_stage_order(&branch_b_ids).is_empty());

    // Promote chronicle to Worldbook & mount onto session
    let promoted = mgr
        .promote_chronicle_to_worldbook(&sess.id, "chron_branch_a", None, Some(vec!["古钟".into()]))
        .unwrap();
    let wb_id = promoted["worldbook"]["id"].as_str().unwrap();
    let reloaded = mgr.get_session(&sess.id).unwrap();
    assert!(reloaded.worldbook_ids.iter().any(|id| id == wb_id));

    // Update + delete chronicle restores covered turns
    let unhidden = mgr
        .update_chronicle(&sess.id, "chron_branch_a", None, None, Some(false), None)
        .unwrap();
    assert!(unhidden.hidden_node_ids_for_stage_order(&branch_a_ids).is_empty());
    let deleted = mgr.delete_chronicle(&sess.id, "chron_branch_a").unwrap();
    assert!(deleted.chronicles.is_empty());

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn card_render_mode_prefs_persist_and_cleanup_on_card_delete() {
    let root = std::env::temp_dir().join(format!(
        "elaina_theater_render_mode_test_{}",
        crate::interface::new_protocol_id("t")
    ));
    let mgr = TheaterManager::new(&root);

    // Import a custom external card so we can test persistence and deletion cleanup.
    let card_json = serde_json::json!({
        "spec": "chara_card_v2",
        "spec_version": "2.0",
        "data": {
            "name": "RenderModeTestCard",
            "description": "Plain text test card",
            "first_mes": "Hello adventurer."
        }
    });
    let card = mgr
        .import_card_bytes(card_json.to_string().as_bytes())
        .unwrap();

    // Default snapshot has no explicit override for the card (Auto).
    let snap0 = mgr.snapshot().unwrap();
    assert!(snap0["cardRenderModePrefs"].get(&card.id).is_none());

    // Persist TavernCompat override.
    let prefs1 = mgr
        .set_card_render_mode(&card.id, TheaterRenderMode::TavernCompat)
        .unwrap();
    assert_eq!(prefs1.get(&card.id), Some(&TheaterRenderMode::TavernCompat));

    // Reload from disk to verify persistence.
    let mgr_reloaded = TheaterManager::new(&root);
    let snap1 = mgr_reloaded.snapshot().unwrap();
    assert_eq!(
        snap1["cardRenderModePrefs"][&card.id].as_str(),
        Some("tavern_compat")
    );

    // Switch to Grimoire, then back to Auto (which clears the stored override).
    let prefs2 = mgr_reloaded
        .set_card_render_mode(&card.id, TheaterRenderMode::Grimoire)
        .unwrap();
    assert_eq!(prefs2.get(&card.id), Some(&TheaterRenderMode::Grimoire));
    let prefs3 = mgr_reloaded
        .set_card_render_mode(&card.id, TheaterRenderMode::Auto)
        .unwrap();
    assert!(!prefs3.contains_key(&card.id));

    // Re-set override and verify delete_card cleans it up.
    mgr_reloaded
        .set_card_render_mode(&card.id, TheaterRenderMode::TavernCompat)
        .unwrap();
    assert!(mgr_reloaded.delete_card(&card.id).unwrap());
    let snap2 = mgr_reloaded.snapshot().unwrap();
    assert!(snap2["cardRenderModePrefs"].get(&card.id).is_none());

    // Unknown card returns NotFound.
    let err = mgr_reloaded
        .set_card_render_mode("nonexistent_card_id", TheaterRenderMode::Grimoire)
        .unwrap_err();
    assert!(matches!(err, AppError::NotFound(_)));

    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn branch_switch_restores_memory_tables_variables_and_lorebook_state_without_leakage() {
    let root = std::env::temp_dir().join(format!(
        "elaina_theater_branch_mem_{}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&root);
    let mgr = TheaterManager::new(&root);
    let sess = mgr.create_session(BUILTIN_ELAINA_CARD_ID, None, None).unwrap();
    let root_id = sess.active_leaf_id.clone().unwrap();

    let mut tables_a = default_theater_memory_tables();
    tables_a[0].rows.push(vec!["黎明".into(), "钟楼".into(), "晴".into(), "寻找钥匙".into()]);
    let mut tables_b = default_theater_memory_tables();
    tables_b[0].rows.push(vec!["深夜".into(), "港湾".into(), "暴雨".into(), "登船逃离".into()]);

    let mut vars_a = BTreeMap::new();
    vars_a.insert("route".into(), "clocktower".into());
    let mut vars_b = BTreeMap::new();
    vars_b.insert("route".into(), "harbor".into());

    let mut lb_a = LorebookTemporalState::default();
    lb_a.entries.insert(
        "lore_bell".into(),
        crate::domain::stage::LorebookEntryTemporal {
            sticky_until_turn: 5,
            cooldown_until_turn: 7,
        },
    );

    {
        let mut catalog = mgr.lock_catalog();
        let s = catalog.sessions.iter_mut().find(|s| s.id == sess.id).unwrap();
        let mk_branch = |id: &str,
                         tables: Vec<TheaterMemoryTable>,
                         vars: BTreeMap<String, String>,
                         lb: Option<LorebookTemporalState>| TheaterStoryNode {
            id: id.into(),
            parent_id: Some(root_id.clone()),
            user_input: Some(format!("go_{id}")),
            stage_turn: TheaterTurn {
                id: id.into(),
                role: "stage".into(),
                user_input: None,
                beats: Vec::new(),
                suggested_actions: Vec::new(),
                background_path: None,
                cg_path: None,
                thinking_text: None,
                metrics: None,
                stat_data: None,
                raw_output: None,
                extra: serde_json::Map::new(),
                created_at: Utc::now().to_rfc3339(),
            },
            stat_data: None,
            memory_tables: Some(tables),
            variables: Some(vars),
            lorebook_state: lb,
            extra: serde_json::Map::new(),
            created_at: Utc::now().to_rfc3339(),
        };
        s.story_nodes.push(mk_branch("node_a", tables_a, vars_a, Some(lb_a)));
        s.story_nodes.push(mk_branch("node_b", tables_b, vars_b, None));
        s.active_leaf_id = Some("node_b".into());
        s.rebuild_active_turns();
    }

    let on_a = mgr.select_node(&sess.id, "node_a", true).unwrap();
    assert_eq!(on_a.memory_tables[0].rows[0][1], "钟楼");
    assert_eq!(on_a.variables.get("route").map(String::as_str), Some("clocktower"));
    assert!(on_a
        .resolve_branch_lorebook_state(on_a.active_leaf_id.as_deref())
        .entries
        .contains_key("lore_bell"));

    let on_b = mgr.select_node(&sess.id, "node_b", true).unwrap();
    assert_eq!(on_b.memory_tables[0].rows[0][1], "港湾");
    assert_eq!(on_b.variables.get("route").map(String::as_str), Some("harbor"));
    assert!(on_b
        .resolve_branch_lorebook_state(on_b.active_leaf_id.as_deref())
        .entries
        .is_empty());

    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn sidecar_memory_mode_and_compaction_rag_defaults_work_cleanly() {
    let root = std::env::temp_dir().join(format!(
        "elaina_theater_sidecar_rag_{}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&root);
    let mgr = TheaterManager::new(&root);
    let sess = mgr.create_session(BUILTIN_ELAINA_CARD_ID, None, None).unwrap();
    assert_eq!(sess.effective_memory_table_mode(), TheaterMemoryTableUpdateMode::Sidecar);
    assert!(sess.compaction.history_rag_enabled);
    assert_eq!(sess.compaction.auto_consolidate_threshold, 4);

    let inline_sess = mgr
        .update_memory_tables(
            &sess.id,
            None,
            Some(true),
            None,
            Some(TheaterMemoryTableUpdateMode::Inline),
            false,
            false,
        )
        .unwrap();
    assert_eq!(inline_sess.effective_memory_table_mode(), TheaterMemoryTableUpdateMode::Inline);
    assert!(inline_sess.memory_table_auto_extract);

    let manual_sess = mgr
        .update_memory_tables(
            &sess.id,
            None,
            None,
            None,
            Some(TheaterMemoryTableUpdateMode::Manual),
            false,
            false,
        )
        .unwrap();
    assert_eq!(manual_sess.effective_memory_table_mode(), TheaterMemoryTableUpdateMode::Manual);
    assert!(!manual_sess.memory_table_auto_extract);

    let mut comp = manual_sess.compaction.clone();
    comp.auto_consolidate_threshold = 1;
    comp.history_rag_enabled = false;
    comp.custom_summary_prompt = Some("  Write concise English arc notes. ".into());
    let updated = mgr.update_session_compaction(&sess.id, comp).unwrap();
    assert_eq!(updated.compaction.auto_consolidate_threshold, 2);
    assert!(!updated.compaction.history_rag_enabled);
    assert_eq!(
        updated.compaction.custom_summary_prompt.as_deref(),
        Some("Write concise English arc notes.")
    );

    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn theater_lazy_load_and_split_storage_migration_preserves_data() {
    let root = std::env::temp_dir().join(format!(
        "elaina_theater_split_{}",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let theater_dir = root.join("Data").join("Theater");
    std::fs::create_dir_all(&theater_dir).unwrap();

    // Seed a legacy monolithic catalog.json
    let legacy = TheaterCatalog {
        version: 2,
        cards: vec![CharacterCard {
            id: "card.legacy.1".into(),
            name: "Legacy Witch".into(),
            character_version: "1.0".into(),
            source_update_url: None,
            description: "Migrated from legacy catalog.json".into(),
            personality: String::new(),
            scenario: String::new(),
            first_mes: "Hello legacy!".into(),
            mes_example: String::new(),
            system_prompt: String::new(),
            creator_notes: String::new(),
            post_history_instructions: String::new(),
            alternate_greetings: Vec::new(),
            tags: vec!["legacy".into()],
            visual_kind: CharacterVisualKind::CardAvatar,
            avatar_path: None,
            expression_sprites: BTreeMap::new(),
            voice_binding: None,
            memory_scope: MemoryScope::Isolated,
            lorebook: Vec::new(),
            linked_worldbooks: Vec::new(),
            regex_scripts: Vec::new(),
            tavern_helper_scripts: Vec::new(),
        }],
        ..TheaterCatalog::default()
    };
    std::fs::write(
        theater_dir.join("catalog.json"),
        serde_json::to_vec_pretty(&legacy).unwrap(),
    )
    .unwrap();

    // 1. Lazy load: constructing TheaterManager does not hydrate catalog immediately.
    let mgr = TheaterManager::new(&root);
    assert!(!mgr.is_catalog_loaded());

    // 2. First mutation hydrates from legacy catalog.json and migrates to split files.
    let sess = mgr
        .create_session("card.legacy.1", None, None)
        .unwrap();
    assert!(mgr.is_catalog_loaded());
    assert!(theater_dir.join(CATALOG_META_FILE).is_file());
    assert!(theater_dir.join("catalog.json.legacy.bak").is_file());
    assert!(!theater_dir.join("catalog.json").exists());

    // 3. Single-session fast save works and survives clean reload from split files.
    {
        let mut cat = mgr.lock_catalog();
        let target = cat.sessions.iter_mut().find(|s| s.id == sess.id).unwrap();
        target.title = "Split Persisted Session".into();
        mgr.save_single_session(&cat, &sess.id).unwrap();
    }

    let mgr2 = TheaterManager::new(&root);
    assert!(!mgr2.is_catalog_loaded());
    let cat2 = mgr2.lock_catalog();
    assert!(cat2.cards.iter().any(|c| c.id == "card.legacy.1"));
    let reloaded = cat2.sessions.iter().find(|s| s.id == sess.id).unwrap();
    assert_eq!(reloaded.title, "Split Persisted Session");
    drop(cat2);

    let _ = std::fs::remove_dir_all(&root);
}

#[tokio::test]
async fn theater_cancel_turn_signals_in_flight_token_and_cleans_up_on_drop() {
    let root = std::env::temp_dir().join(format!(
        "elaina_theater_cancel_test_{}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&root);
    let mgr = Arc::new(TheaterManager::new(&root));

    // No in-flight turn -> cancel returns false.
    assert!(!mgr.cancel_turn("sess.1"));

    let guard = mgr.acquire_session_flight("sess.1").unwrap();
    let token = guard.cancel_token();
    assert!(!token.is_cancelled());

    // Second concurrent acquire on same session fails while first is in flight.
    assert!(mgr.acquire_session_flight("sess.1").is_err());

    // Cancel wakes any awaiting future immediately.
    let waiter = tokio::spawn({
        let token = token.clone();
        async move {
            token.cancelled().await;
            true
        }
    });
    tokio::task::yield_now().await;
    assert!(mgr.cancel_turn("sess.1"));
    assert!(token.is_cancelled());
    assert!(
        tokio::time::timeout(std::time::Duration::from_secs(1), waiter)
            .await
            .unwrap()
            .unwrap()
    );

    // Dropping guard releases slot so a subsequent turn can start cleanly.
    drop(guard);
    assert!(!mgr.cancel_turn("sess.1"));
    let _guard2 = mgr.acquire_session_flight("sess.1").unwrap();
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn spreset_import_split_presets_storage_and_tool_call_accumulator_work() {
    let root = std::env::temp_dir().join(format!(
        "elaina_spreset_split_test_{}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&root);
    let mgr = TheaterManager::new(&root);

    let st_json = json!({
        "name": "SPreset Synthetic Fixture",
        "temperature": 1.0,
        "prompts": [
            { "identifier": "main", "name": "Main", "role": "system", "content": "Hello {{char}}" },
            { "identifier": "chatHistory", "name": "Chat History", "marker": true }
        ],
        "prompt_order": [{
            "character_id": 100001,
            "order": [
                { "identifier": "main", "enabled": true },
                { "identifier": "chatHistory", "enabled": true }
            ]
        }],
        "extensions": {
            "SPreset": {
                "ToolBindings": {
                    "slot_1": {
                        "enabled": true,
                        "resolvedName": "soliumbra_reply",
                        "form": {
                            "name": "soliumbra_reply",
                            "description": "Reply via tool",
                            "parameters": { "type": "object", "properties": { "think_nya": { "type": "string" } } }
                        }
                    }
                },
                "FinalRequestProcessing": {
                    "enabled": true,
                    "script": "async ({ request }) => request"
                },
                "OutputPreprocessing": {
                    "enabled": true,
                    "consumeToolCalls": true,
                    "script": "({ buffer }) => ({ output: buffer })",
                    "toolCallFormatter": {
                        "enabled": true,
                        "script": "({ calls }) => calls.map(c => c.arguments).join('')"
                    }
                }
            }
        }
    });

    let imported = mgr
        .import_preset_json(&st_json.to_string(), None)
        .expect("import spreset fixture");
    let sp = imported.spreset.as_ref().expect("spreset preserved");
    assert!(imported.spreset_enabled);
    assert!(sp.is_request_hook_active());
    assert!(sp.is_output_hook_active());
    assert_eq!(sp.tool_bindings.get("slot_1").unwrap().name, "soliumbra_reply");

    // Verify split preset file on disk and reload roundtrip
    let presets_dir = root.join("Data").join("Theater").join(CATALOG_PRESETS_DIR);
    assert!(presets_dir.is_dir());
    let mgr2 = TheaterManager::new(&root);
    let cat2 = mgr2.lock_catalog();
    let reloaded = cat2.presets.iter().find(|p| p.id == imported.id).unwrap();
    assert_eq!(
        reloaded.spreset.as_ref().unwrap().final_request_processing.script,
        "async ({ request }) => request"
    );
    drop(cat2);

    // Verify isolated preset_storage mutations
    let mut muts = BTreeMap::new();
    muts.insert("CatGod_Oracle_State".into(), Some("{\"deepThink\":true}".into()));
    let saved = mgr2.apply_preset_storage_mutations(&imported.id, &muts).unwrap();
    assert_eq!(saved.get("CatGod_Oracle_State").unwrap(), "{\"deepThink\":true}");

    // Verify streaming tool_call delta accumulator + fallback extractor
    let mut acc = Vec::new();
    push_tool_call_delta(
        &mut acc,
        0,
        Some("call_1".into()),
        Some("soliumbra_reply".into()),
        Some("{\"think_nya\":\"hmm\",".into()),
    );
    push_tool_call_delta(
        &mut acc,
        0,
        None,
        None,
        Some("\"game_content\":\"Hello world\"}".into()),
    );
    let normalized: Vec<Value> = acc.iter().map(StreamedToolCallAcc::to_spreset_value).collect();
    assert_eq!(normalized[0]["name"], "soliumbra_reply");
    let extracted = fallback_extract_tool_call_text(&normalized);
    assert!(extracted.contains("hmm") && extracted.contains("Hello world"));

    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn delete_node_single_stitches_children_and_prune_removes_subtree() {
    let root = std::env::temp_dir().join(format!(
        "elaina_theater_delete_modes_{}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&root);
    let mgr = TheaterManager::new(&root);
    let card_id = mgr.lock_catalog().cards[0].id.clone();
    let created = mgr.create_session(&card_id, None, None).unwrap();
    let sid = created.id.clone();

    // Build a 4-chapter chain: n1 -> n2 -> n3 -> n4 by cloning the seeded root node
    let n1_id = created.story_nodes[0].id.clone();
    {
        let mut cat = mgr.lock_catalog();
        let sess = cat.sessions.iter_mut().find(|s| s.id == sid).unwrap();
        let template = sess.story_nodes[0].clone();
        let make_node = |id: &str, parent: &str, text: &str| {
            let mut node = template.clone();
            node.id = id.into();
            node.parent_id = Some(parent.into());
            node.user_input = Some(format!("input {id}"));
            node.stage_turn.id = id.into();
            if let Some(first) = node.stage_turn.beats.first_mut() {
                first.display_text = text.into();
            }
            node
        };
        sess.story_nodes.push(make_node("n2", &n1_id, "ch2"));
        sess.story_nodes.push(make_node("n3", "n2", "ch3"));
        sess.story_nodes.push(make_node("n4", "n3", "ch4"));
        sess.active_leaf_id = Some("n4".into());
        sess.rebuild_active_turns();
        mgr.save_catalog(&cat).unwrap();
    }

    // Single-delete middle node n2: n3 should re-parent cleanly to n1, keeping n4 intact.
    let after_single = mgr.delete_node_with_mode(&sid, "n2", "single").unwrap();
    assert_eq!(after_single.story_nodes.len(), 3);
    let n3 = after_single.story_nodes.iter().find(|n| n.id == "n3").unwrap();
    assert_eq!(n3.parent_id.as_deref(), Some(n1_id.as_str()));
    assert_eq!(after_single.active_leaf_id.as_deref(), Some("n4"));

    // Prune n3: removes n3 and descendant n4, rehoming active leaf to n1.
    let after_prune = mgr.delete_node_with_mode(&sid, "n3", "prune").unwrap();
    assert_eq!(after_prune.story_nodes.len(), 1);
    assert_eq!(after_prune.active_leaf_id.as_deref(), Some(n1_id.as_str()));

    // Guard: deleting sole remaining node must fail cleanly.
    assert!(mgr.delete_node_with_mode(&sid, &n1_id, "single").is_err());

    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn parse_generated_sparks_list_handles_fenced_json_and_bullet_fallback() {
    let fenced = "<think>构思中</think>\n```json\n[\"[顺势回应] 轻声应下并靠近半步\", \"[试探反问] 追问刚才藏起的钥匙\", \"[意外转折] 窗外突然传来急促敲门声\"]\n```";
    let parsed = parse_generated_sparks_list(fenced);
    assert_eq!(parsed.len(), 3);
    assert!(parsed[0].contains("顺势回应"));

    let bullets = "1. [情感拉近] 伸手替她拂去肩头落雪\n2. [推动剧情] 翻开桌上的旧手札\n";
    let parsed2 = parse_generated_sparks_list(bullets);
    assert_eq!(parsed2.len(), 2);
    assert!(parsed2[1].contains("翻开桌上的旧手札"));
}

#[test]
fn fallback_extract_tool_call_text_wraps_semantic_tags_to_keep_thinking_isolated() {
    let calls = vec![json!({
        "name": "soliumbra_reply",
        "arguments": serde_json::to_string(&json!({
            "think_nya": "本喵先构思一下细节",
            "game_content": "夜雨敲打着玻璃窗。",
            "options": "<option>推窗听雨</option>\n<option>拉上窗帘</option>"
        })).unwrap()
    })];
    let extracted = fallback_extract_tool_call_text(&calls);
    assert!(extracted.contains("<think_nya>\n本喵先构思一下细节\n</think_nya>"));
    assert!(extracted.contains("<game>\n夜雨敲打着玻璃窗。\n</game>"));
    assert!(extracted.contains("<options>"));

    let (cleaned, thinking) = extract_thinking_blocks(&extracted);
    assert!(thinking.unwrap_or_default().contains("本喵先构思一下细节"));
    assert!(!cleaned.contains("本喵先构思一下细节"));
    assert!(cleaned.contains("夜雨敲打着玻璃窗。"));
}

#[test]
fn card_gallery_dir_binding_scans_images_and_clears_cleanly() {
    let root = std::env::temp_dir().join(format!(
        "elaina_theater_gallery_test_{}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&root);
    let pack_dir = root.join("custom_pack");
    std::fs::create_dir_all(pack_dir.join("cg")).unwrap();
    std::fs::write(pack_dir.join("cover.png"), b"png").unwrap();
    std::fs::write(pack_dir.join("cg").join("scene01.webp"), b"webp").unwrap();
    std::fs::write(pack_dir.join("readme.txt"), b"ignore").unwrap();

    let mgr = TheaterManager::new(&root);
    let card_id = mgr.lock_catalog().cards[0].id.clone();

    let initial = mgr.list_card_gallery_files(&card_id).unwrap();
    assert!(!initial.exists);
    assert!(initial.files.is_empty());

    let bound = mgr
        .set_card_gallery_dir(&card_id, Some(pack_dir.to_string_lossy().to_string()))
        .unwrap();
    assert!(bound.exists);
    assert_eq!(bound.files.len(), 2);
    assert_eq!(bound.files[0].relative_path, "cg/scene01.webp");
    assert_eq!(bound.files[1].relative_path, "cover.png");

    // Sandbox `/gallery` resolver returns canonical path inside gallery_dir and blocks traversal/non-images
    assert!(mgr
        .resolve_card_gallery_image_file(&card_id, "cg/scene01.webp")
        .is_some());
    assert!(mgr
        .resolve_card_gallery_image_file(&card_id, "cover.png")
        .is_some());
    assert!(mgr
        .resolve_card_gallery_image_file(&card_id, "../cover.png")
        .is_none());
    assert!(mgr
        .resolve_card_gallery_image_file(&card_id, "readme.txt")
        .is_none());
    assert!(mgr
        .resolve_card_gallery_image_file("unknown_card", "cover.png")
        .is_none());

    // Non-existent dir is rejected cleanly
    assert!(mgr
        .set_card_gallery_dir(&card_id, Some(root.join("missing_dir").to_string_lossy().to_string()))
        .is_err());

    // Clearing custom dir restores default dir
    let cleared = mgr.set_card_gallery_dir(&card_id, None).unwrap();
    assert!(cleared.custom_dir.is_none());

    // Image magic-byte detection & safe filename derivation
    assert_eq!(TheaterManager::detect_image_magic_ext(b"\x89PNG\r\n\x1a\nxxxx"), Some("png"));
    assert_eq!(TheaterManager::detect_image_magic_ext(b"\xFF\xD8\xFF\xE0"), Some("jpg"));
    assert_eq!(TheaterManager::detect_image_magic_ext(b"RIFF1234WEBP"), Some("webp"));
    assert_eq!(TheaterManager::detect_image_magic_ext(b"<html>404</html>"), None);
    assert_eq!(
        TheaterManager::safe_gallery_filename_from_url("https://files.catbox.moe/sub/abc_01.webp?v=2", "png"),
        "abc_01.webp"
    );
    assert_eq!(
        TheaterManager::safe_gallery_filename_from_url("https://example.com/img?id=9", "jpg"),
        "img.jpg"
    );

    // SSRF guard rejects private/loopback URLs while skipping already-existing local files cleanly
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    let report = rt
        .block_on(mgr.download_card_gallery_images(
            &card_id,
            vec![
                "http://127.0.0.1:8080/secret.png".into(),
                "file:///etc/passwd".into(),
            ],
        ))
        .unwrap();
    assert_eq!(report.requested, 2);
    assert_eq!(report.downloaded, 0);
    assert_eq!(report.failed, 2);

    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn legacy_cards_backfill_tavern_helper_scripts_from_archived_avatar_png() {
    use base64::Engine as _;

    let root = std::env::temp_dir().join(format!(
        "elaina_tavern_helper_backfill_{}",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let mgr1 = TheaterManager::new(&root);
    let plain_json = serde_json::to_vec(&json!({
        "spec": "chara_card_v2",
        "data": {
            "name": "旧版脚本角色",
            "first_mes": "你好。"
        }
    }))
    .unwrap();
    let card = mgr1.import_card_bytes(&plain_json).unwrap();
    assert!(card.tavern_helper_scripts.is_empty());

    // Build a minimal valid PNG carrying a `tEXt` `chara` chunk with `extensions.tavern_helper`.
    let card_with_script = json!({
        "spec": "chara_card_v2",
        "spec_version": "2.0",
        "data": {
            "name": "旧版脚本角色",
            "first_mes": "你好。",
            "extensions": {
                "tavern_helper": {
                    "scripts": [
                        {
                            "id": "sc_legacy_1",
                            "name": "旧卡回填脚本",
                            "enabled": true,
                            "content": "console.log('restored');",
                            "button": { "enabled": true, "buttons": [{ "name": "打开面板", "visible": true }] }
                        }
                    ]
                }
            }
        }
    });
    let encoded_payload = base64::engine::general_purpose::STANDARD
        .encode(serde_json::to_vec(&card_with_script).unwrap());
    let mut text_data = b"chara\0".to_vec();
    text_data.extend_from_slice(encoded_payload.as_bytes());
    let mut png: Vec<u8> = vec![0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];
    let crc32_chunk = |ctype: &[u8; 4], data: &[u8]| -> u32 {
        let mut crc: u32 = 0xFFFF_FFFF;
        for &b in ctype.iter().chain(data.iter()) {
            crc ^= b as u32;
            for _ in 0..8 {
                let mask = (crc & 1).wrapping_neg();
                crc = (crc >> 1) ^ (0xEDB8_8320 & mask);
            }
        }
        !crc
    };
    let mut push_chunk = |ctype: &[u8; 4], data: &[u8]| {
        png.extend_from_slice(&(data.len() as u32).to_be_bytes());
        png.extend_from_slice(ctype);
        png.extend_from_slice(data);
        png.extend_from_slice(&crc32_chunk(ctype, data).to_be_bytes());
    };
    push_chunk(b"IHDR", &[0, 0, 0, 1, 0, 0, 0, 1, 8, 2, 0, 0, 0]);
    push_chunk(b"tEXt", &text_data);
    push_chunk(b"IDAT", &[0x78, 0x9c, 0x63, 0x60, 0x00, 0x00, 0x00, 0x02, 0x00, 0x01]);
    push_chunk(b"IEND", &[]);

    let theater_dir = root.join("Data").join("Theater");
    let avatars_dir = theater_dir.join("avatars");
    std::fs::create_dir_all(&avatars_dir).unwrap();
    std::fs::write(avatars_dir.join(format!("{}.png", card.id)), &png).unwrap();
    // Simulate a pre-migration workspace that hasn't run backfill yet.
    let _ = std::fs::remove_file(theater_dir.join(".tavern_helper_backfill_v1.done"));

    // Fresh manager load must silently backfill `tavern_helper_scripts` from the archived PNG.
    let mgr2 = TheaterManager::new(&root);
    let restored = mgr2
        .lock_catalog()
        .cards
        .iter()
        .find(|c| c.id == card.id)
        .cloned()
        .unwrap();
    assert_eq!(restored.tavern_helper_scripts.len(), 1);
    assert_eq!(restored.tavern_helper_scripts[0].name, "旧卡回填脚本");
    assert!(theater_dir.join(".tavern_helper_backfill_v1.done").is_file());

    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn delete_card_evicts_gallery_dir_index_immediately() {
    let root = std::env::temp_dir().join(format!(
        "elaina_delete_card_gallery_index_{}",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let mgr = TheaterManager::new(&root);
    let card_json = serde_json::json!({
        "spec": "chara_card_v2",
        "data": { "name": "临时图库角色", "first_mes": "你好。" }
    });
    let card = mgr
        .import_card_bytes(&serde_json::to_vec(&card_json).unwrap())
        .unwrap();

    let gallery_dir = mgr.default_card_gallery_dir(&card.id);
    std::fs::create_dir_all(&gallery_dir).unwrap();
    std::fs::write(gallery_dir.join("cg.png"), b"\x89PNG\r\n\x1a\n").unwrap();
    assert!(
        mgr.resolve_card_gallery_image_file(&card.id, "cg.png")
            .is_some(),
        "imported card gallery image must resolve before deletion"
    );

    assert!(mgr.delete_card(&card.id).unwrap());
    assert!(
        mgr.resolve_card_gallery_image_file(&card.id, "cg.png")
            .is_none(),
        "deleted card must be evicted from lock-free gallery_dir_index immediately"
    );

    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn migrates_legacy_external_preset_caps_without_clobbering_higher_or_builtin() {
    let root = std::env::temp_dir().join(format!(
        "elaina_preset_cap_migration_{}",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let mgr1 = TheaterManager::new(&root);
    let mut legacy_ext = default_direct_narrative_preset();
    legacy_ext.id = "ext_legacy".into();
    legacy_ext.name = "Legacy External".into();
    legacy_ext.builtin = false;
    legacy_ext.lorebook_max_chars = 4800;
    legacy_ext.lorebook_max_entries = 12;

    let mut high_ext = default_direct_narrative_preset();
    high_ext.id = "ext_custom_high".into();
    high_ext.name = "High Custom External".into();
    high_ext.builtin = false;
    high_ext.lorebook_max_chars = 36_000;
    high_ext.lorebook_max_entries = 48;

    {
        let mut cat = mgr1.lock_catalog();
        cat.presets.push(legacy_ext);
        cat.presets.push(high_ext);
        mgr1.save_catalog(&cat).unwrap();
    }

    // Reload from disk triggers smooth migration on catalog load.
    let mgr2 = TheaterManager::new(&root);
    let cat2 = mgr2.lock_catalog();
    let migrated = cat2.presets.iter().find(|p| p.id == "ext_legacy").unwrap();
    assert_eq!(migrated.lorebook_max_chars, 24_000);
    assert_eq!(migrated.lorebook_max_entries, 32);

    let preserved = cat2
        .presets
        .iter()
        .find(|p| p.id == "ext_custom_high")
        .unwrap();
    assert_eq!(preserved.lorebook_max_chars, 36_000);
    assert_eq!(preserved.lorebook_max_entries, 48);
    drop(cat2);

    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn smart_status_pruning_and_clean_external_continue_respect_preset_and_regex() {
    let mut ext_preset = default_direct_narrative_preset();
    ext_preset.builtin = false;
    ext_preset.regex_scripts.clear();

    let mut card = CharacterCard {
        id: "card.plain".into(),
        name: "Plain Card".into(),
        character_version: String::new(),
        source_update_url: None,
        description: String::new(),
        personality: String::new(),
        scenario: String::new(),
        first_mes: "Hello".into(),
        mes_example: String::new(),
        system_prompt: String::new(),
        creator_notes: String::new(),
        post_history_instructions: String::new(),
        alternate_greetings: Vec::new(),
        tags: Vec::new(),
        visual_kind: CharacterVisualKind::CardAvatar,
        avatar_path: None,
        expression_sprites: BTreeMap::new(),
        voice_binding: None,
        memory_scope: MemoryScope::Isolated,
        lorebook: Vec::new(),
        linked_worldbooks: Vec::new(),
        regex_scripts: Vec::new(),
        tavern_helper_scripts: Vec::new(),
    };

    // External preset with NO enabled promptOnly regex -> keep host status pruning active.
    assert!(should_prune_old_status_blocks(&ext_preset, &card, true));
    // User explicitly disabled pruning -> always false.
    assert!(!should_prune_old_status_blocks(&ext_preset, &card, false));

    // Disabled promptOnly regex does NOT turn off host status pruning.
    card.regex_scripts.push(RegexScript {
        id: "rx1".into(),
        name: "disabled status cleaner".into(),
        enabled: false,
        find_regex: r"<status>[\s\S]*?</status>".into(),
        replace_string: String::new(),
        placement: vec![crate::domain::stage::RegexPlacement::PromptOnly],
        markdown_only: false,
        prompt_only: true,
        run_on_edit: false,
        min_depth: None,
        max_depth: None,
        trim_strings: Vec::new(),
        substitute_regex: 0,
    });
    assert!(should_prune_old_status_blocks(&ext_preset, &card, true));

    // Enabled promptOnly regex -> defer status pruning to the card/preset regex.
    card.regex_scripts[0].enabled = true;
    assert!(!should_prune_old_status_blocks(&ext_preset, &card, true));

    // Clean external continue never quotes tail_snippet or mentions host stage tags.
    let existing = "雨滴顺着窗沿滑落，独特尾句锚点XYZ123";
    let ext_continue = build_continue_fallback_user_instruction(&ext_preset, existing);
    assert!(!ext_continue.contains("XYZ123"));
    assert!(!ext_continue.contains("状态栏"));
    assert!(!ext_continue.contains("舞台标签"));
    assert!(!ext_continue.contains("系统续写指令"));

    let builtin_preset = default_direct_narrative_preset();
    let builtin_continue = build_continue_fallback_user_instruction(&builtin_preset, existing);
    assert!(builtin_continue.contains("XYZ123"));
}

#[test]
fn branch_isolated_story_summary_and_stride_anchor_prevent_cross_branch_leakage() {
    let root = std::env::temp_dir().join(format!(
        "elaina_branch_summary_anchor_{}",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let mgr = TheaterManager::new(&root);
    let sess = mgr
        .create_session(BUILTIN_ELAINA_CARD_ID, None, None)
        .unwrap();
    let n1 = sess.active_leaf_id.clone().unwrap();

    // Create two diverging branches: n1 -> n2a -> n3a and n1 -> n2b
    {
        let mut cat = mgr.lock_catalog();
        let s = cat.sessions.iter_mut().find(|x| x.id == sess.id).unwrap();
        let tmpl = s.story_nodes[0].clone();
        let mk = |id: &str, parent: &str| {
            let mut node = tmpl.clone();
            node.id = id.into();
            node.parent_id = Some(parent.into());
            node.user_input = Some(format!("go_{id}"));
            node.stage_turn.id = id.into();
            node
        };
        s.story_nodes.push(mk("n2a", &n1));
        s.story_nodes.push(mk("n3a", "n2a"));
        s.story_nodes.push(mk("n2b", &n1));
        s.active_leaf_id = Some("n2a".into());
        s.set_branch_story_summary("A分支专属摘要".into());
        s.set_branch_history_window_anchor(Some("n2a".into()));
        s.active_leaf_id = Some("n3a".into());
        s.rebuild_active_turns();
        mgr.save_catalog(&cat).unwrap();
    }

    let loaded = mgr.get_session(&sess.id).unwrap();
    // Descendant n3a inherits n2a's summary and anchor.
    assert_eq!(loaded.resolve_branch_story_summary(Some("n3a")), "A分支专属摘要");
    assert_eq!(loaded.story_summary, "A分支专属摘要");
    assert_eq!(
        loaded.resolve_history_window_anchor(&[n1.as_str(), "n2a", "n3a"]),
        Some("n2a")
    );

    // Switching to sibling branch n2b MUST NOT inherit Branch A's summary or anchor.
    let on_b = mgr.select_node(&sess.id, "n2b", true).unwrap();
    assert_eq!(on_b.resolve_branch_story_summary(Some("n2b")), "");
    assert_eq!(on_b.story_summary, "");
    assert_eq!(
        on_b.resolve_history_window_anchor(&[n1.as_str(), "n2b"]),
        None
    );
    assert_eq!(on_b.history_window_anchor_node_id, None);

    // Switching back to Branch A restores both summary and anchor.
    let back_a = mgr.select_node(&sess.id, "n3a", true).unwrap();
    assert_eq!(back_a.story_summary, "A分支专属摘要");
    assert_eq!(back_a.history_window_anchor_node_id.as_deref(), Some("n2a"));

    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn spreset_extra_roundtrip_and_sidecar_slim_excerpts_work() {
    // 1. Parse tunneled chat_extra_updates without clobbering unchanged chat_metadata.
    let payload = json!({
        "chat_metadata": {
            "__elaina_meta_unchanged__": true,
            "__elaina_chat_extra_updates__": {
                "__pending_user__": { "catgod_hash": "abc123" },
                "user_n1": { "pinned": true },
                "n1": { "oracle_ver": 2 }
            }
        }
    });
    let parsed = parse_prepared_request_override(&payload).expect("override parsed");
    assert!(parsed.chat_metadata_update.is_none());
    assert_eq!(parsed.chat_extra_updates.len(), 3);
    assert_eq!(parsed.chat_extra_updates["__pending_user__"]["catgod_hash"], "abc123");

    // 2. Slimmed sidecar auto-update feeds ONLY latest 1-2 turns with status blocks stripped,
    //    whereas manual full rebuild keeps full history.
    let mut turns: Vec<TheaterTurn> = Vec::new();
    for i in 1..=5 {
        turns.push(TheaterTurn {
            id: format!("user_n{i}"),
            role: "user".into(),
            user_input: Some(format!("玩家行动{i}")),
            beats: Vec::new(),
            suggested_actions: Vec::new(),
            background_path: None,
            cg_path: None,
            thinking_text: None,
            metrics: None,
            stat_data: None,
            raw_output: None,
            extra: serde_json::Map::new(),
            created_at: "2026-12-24T00:00:00Z".into(),
        });
        turns.push(TheaterTurn {
            id: format!("n{i}"),
            role: "stage".into(),
            user_input: None,
            beats: vec![StageBeat {
                schema_id: STAGE_BEAT_SCHEMA_ID.into(),
                sequence: 1,
                surface: StageSurface::Theater,
                speaker_id: "伊蕾娜".into(),
                display_text: format!("第{i}幕正文内容。\n[STATUS]\n体力:100\n[/STATUS]"),
                speech_text: String::new(),
                speech_language: "zh".into(),
                emotion: "calm".into(),
                motion: "none".into(),
                posture: None,
                pause_after_ms: 0,
                presence_level: PresenceLevel::L3Dialogue,
                camera: None,
                scene_directive: None,
                final_beat: true,
            }],
            suggested_actions: Vec::new(),
            background_path: None,
            cg_path: None,
            thinking_text: None,
            metrics: None,
            stat_data: None,
            raw_output: None,
            extra: serde_json::Map::new(),
            created_at: "2026-12-24T00:00:00Z".into(),
        });
    }

    let sidecar_excerpts =
        memory_ops::collect_memory_table_turn_excerpts(&turns, "伊蕾娜", "旅人", true);
    let sidecar_joined = sidecar_excerpts.join("\n");
    assert!(sidecar_joined.contains("第5幕正文内容"));
    assert!(sidecar_joined.contains("第4幕正文内容"));
    assert!(!sidecar_joined.contains("第3幕正文内容"));
    assert!(!sidecar_joined.contains("第1幕正文内容"));
    assert!(!sidecar_joined.contains("[STATUS]"));

    let full_excerpts =
        memory_ops::collect_memory_table_turn_excerpts(&turns, "伊蕾娜", "旅人", false);
    let full_joined = full_excerpts.join("\n");
    assert!(full_joined.contains("第1幕正文内容"));
    assert!(full_joined.contains("第5幕正文内容"));
    assert!(!full_joined.contains("[STATUS]"));
}

#[tokio::test]
async fn external_preset_keeps_chronicle_summary_and_st_chat_appends_current_user_turn() {
    let root = std::env::temp_dir().join(format!(
        "elaina_ext_chronicle_st_chat_{}",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let mgr = Arc::new(TheaterManager::new(&root));
    let mut ext_preset = default_direct_narrative_preset();
    ext_preset.id = "preset_ext_test".into();
    ext_preset.name = "External Preset".into();
    ext_preset.builtin = false;
    ext_preset.sampling.repetition_penalty = Some(1.08);
    ext_preset.sampling.min_p = Some(0.05);
    let saved_preset = mgr.save_preset(ext_preset).unwrap();

    let sess = mgr
        .create_session(BUILTIN_ELAINA_CARD_ID, None, None)
        .unwrap();
    mgr.update_session_settings(
        &sess.id,
        None,
        None,
        Some(Some(saved_preset.id.clone())),
        None,
        None,
        None,
    )
    .unwrap();

    // Seed 2 turns with persisted `extra` and a hiding chronicle covering n1.
    let n1_id = sess.story_nodes[0].id.clone();
    {
        let mut cat = mgr.lock_catalog();
        let s = cat.sessions.iter_mut().find(|x| x.id == sess.id).unwrap();
        let mut n2 = s.story_nodes[0].clone();
        n2.id = "n2".into();
        n2.parent_id = Some(n1_id.clone());
        n2.user_input = Some("问她旅途近况".into());
        n2.stage_turn.id = "n2".into();
        n2.stage_turn.beats[0].display_text = "她微笑着递过茶杯。".into();
        n2.extra.insert("user_tag".into(), json!("persisted_user_extra"));
        n2.stage_turn
            .extra
            .insert("stage_tag".into(), json!("persisted_stage_extra"));
        s.story_nodes.push(n2);
        s.active_leaf_id = Some("n2".into());
        s.chronicles.push(TheaterChronicleEntry {
            id: "chron_1".into(),
            title: "第 1 幕小结".into(),
            tier: "small".into(),
            covered_node_ids: vec![n1_id.clone()],
            start_chapter: 1,
            end_chapter: 1,
            content: "双方在港口旅店初次相遇并交换信物。".into(),
            hide_covered_turns: true,
            enabled: true,
            created_at: "2026-12-24T00:00:00Z".into(),
        });
        s.rebuild_active_turns();
        mgr.save_catalog(&cat).unwrap();
    }

    let config = RuntimeConfig::default();
    let repo: Arc<dyn MemoryRepo> = Arc::new(
        crate::infra::database::sqlite_memory::SqliteMemoryRepository::open_in_memory().unwrap(),
    );
    let e5 = LocalE5Embedder::new();

    let prepared = mgr
        .prepare_turn_request(
            &sess.id,
            "normal",
            "现在准备出发吧",
            None,
            None,
            None,
            &config,
            e5,
            &repo,
        )
        .await
        .unwrap();

    // 1. External preset MUST include the hiding chronicle summary so archived plot does not vanish.
    let trace_joined: String = prepared["trace"]["messages"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|m| m["content"].as_str())
        .collect::<Vec<_>>()
        .join("\n");
    assert!(
        trace_joined.contains("双方在港口旅店初次相遇并交换信物"),
        "external preset must retain chronicle summary when covered turns are hidden"
    );

    // 2. Request JSON exposes repetition_penalty and min_p.
    assert_eq!(prepared["request"]["repetition_penalty"].as_f64(), Some(1.08));
    assert_eq!(prepared["request"]["min_p"].as_f64(), Some(0.05));

    // 3. `st_chat` preserves persisted `extra` AND appends the pending current user turn at the end.
    let st_chat = prepared["context"]["chat"].as_array().unwrap();
    let last_msg = st_chat.last().unwrap();
    assert_eq!(last_msg["is_user"].as_bool(), Some(true));
    assert_eq!(last_msg["turn_id"].as_str(), Some("__pending_user__"));
    assert_eq!(last_msg["mes"].as_str(), Some("现在准备出发吧"));

    let n2_user = st_chat
        .iter()
        .find(|m| m["turn_id"].as_str() == Some("user_n2"))
        .expect("user_n2 present in st_chat");
    assert_eq!(n2_user["extra"]["user_tag"].as_str(), Some("persisted_user_extra"));
    let n2_stage = st_chat
        .iter()
        .find(|m| m["turn_id"].as_str() == Some("n2"))
        .expect("n2 present in st_chat");
    assert_eq!(n2_stage["extra"]["stage_tag"].as_str(), Some("persisted_stage_extra"));

    let _ = std::fs::remove_dir_all(&root);
}

#[tokio::test]
async fn last_user_message_macro_uses_current_input_and_falls_back_on_continue() {
    let root = std::env::temp_dir().join(format!(
        "elaina_last_user_msg_macro_{}",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let mgr = Arc::new(TheaterManager::new(&root));

    let mut ext_preset = default_direct_narrative_preset();
    ext_preset.id = "preset_last_user_macro".into();
    ext_preset.name = "LastUser Macro Preset".into();
    ext_preset.builtin = false;
    ext_preset.prompts.push(crate::domain::stage::PromptBlock {
        id: "macro_probe".into(),
        name: "Macro Probe".into(),
        identifier: "macro_probe".into(),
        role: PromptRole::System,
        content: "setLastUser={{lastUserMessage}}|setLastAny={{lastMessage}}".into(),
        enabled: true,
        marker: false,
        injection_position: crate::domain::stage::InjectionPosition::Relative,
        injection_depth: 0,
        injection_order: 100,
    });
    let saved_preset = mgr.save_preset(ext_preset).unwrap();

    let sess = mgr
        .create_session(BUILTIN_ELAINA_CARD_ID, None, None)
        .unwrap();
    mgr.update_session_settings(
        &sess.id,
        None,
        None,
        Some(Some(saved_preset.id.clone())),
        None,
        None,
        None,
    )
    .unwrap();

    let n1_id = sess.story_nodes[0].id.clone();
    {
        let mut cat = mgr.lock_catalog();
        let s = cat.sessions.iter_mut().find(|x| x.id == sess.id).unwrap();
        let mut n2 = s.story_nodes[0].clone();
        n2.id = "n2".into();
        n2.parent_id = Some(n1_id.clone());
        n2.user_input = Some("第五轮旧玩家发言".into());
        n2.stage_turn.id = "n2".into();
        n2.stage_turn.beats[0].display_text = "第五轮角色回复正文".into();
        n2.stage_turn.raw_output = Some("第五轮角色回复正文".into());
        s.story_nodes.push(n2);
        s.active_leaf_id = Some("n2".into());
        s.rebuild_active_turns();
        mgr.save_catalog(&cat).unwrap();
    }

    let config = RuntimeConfig::default();
    let repo: Arc<dyn MemoryRepo> = Arc::new(
        crate::infra::database::sqlite_memory::SqliteMemoryRepository::open_in_memory().unwrap(),
    );
    let e5 = LocalE5Embedder::new();

    // Normal turn with current user input -> MUST expand to Turn 6's input, NOT Turn 5's.
    let prepared_normal = mgr
        .prepare_turn_request(
            &sess.id,
            "normal",
            "第六轮当前玩家发言",
            None,
            None,
            None,
            &config,
            e5.clone(),
            &repo,
        )
        .await
        .unwrap();
    let normal_joined: String = prepared_normal["trace"]["messages"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|m| m["content"].as_str())
        .collect::<Vec<_>>()
        .join("\n");
    assert!(
        normal_joined.contains("setLastUser=第六轮当前玩家发言|"),
        "lastUserMessage must expand to current turn user input, got:\n{normal_joined}"
    );
    assert!(
        normal_joined.contains("|setLastAny=第六轮当前玩家发言"),
        "lastMessage must expand to current turn user input on normal turns, got:\n{normal_joined}"
    );
    assert!(
        !normal_joined.contains("setLastUser=第五轮旧玩家发言"),
        "lastUserMessage must NOT lag behind by one turn"
    );

    // Continue on root opening node (empty user_input) with an external preset ->
    // falls back to latest history user message (empty here) and lastMessage falls back cleanly.
    let prepared_continue_root = mgr
        .prepare_turn_request(
            &sess.id,
            "continue",
            "",
            None,
            Some(&n1_id),
            None,
            &config,
            e5.clone(),
            &repo,
        )
        .await
        .unwrap();
    let cont_root_joined: String = prepared_continue_root["trace"]["messages"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|m| m["content"].as_str())
        .collect::<Vec<_>>()
        .join("\n");
    assert!(
        cont_root_joined.contains("setLastUser=|"),
        "continue with empty user_input and no prior user turns falls back cleanly"
    );

    // Direct build_turn_assembly with empty user_text and prior history ->
    // falls back to latest history user message ("第五轮旧玩家发言") and lastCharMessage on continue.
    let (session_snap, card_snap, preset_snap, persona_snap, context_turns) = {
        let cat = mgr.lock_catalog();
        let s = cat.sessions.iter().find(|x| x.id == sess.id).unwrap().clone();
        let c = cat.cards.iter().find(|x| x.id == s.card_id).unwrap().clone();
        let p = resolve_effective_preset(&cat, &s, &c);
        let per = resolve_effective_persona(&cat, Some(&s));
        let turns = s.turns_for_node_path(s.active_leaf_id.as_deref());
        (s, c, p, per, turns)
    };
    let mut local_vars = BTreeMap::new();
    let mut global_vars = BTreeMap::new();
    let mut lb_state = LorebookTemporalState::default();
    let cont_assembled = build_turn_assembly(
        &session_snap,
        &card_snap,
        &preset_snap,
        &persona_snap,
        &[],
        &[],
        &context_turns,
        &[],
        "",
        None,
        "continue",
        false,
        &config,
        e5,
        &mgr.lorebook_embedding_cache,
        &mgr.history_embedding_cache,
        &repo,
        &mut local_vars,
        &mut global_vars,
        &mut lb_state,
    )
    .await;
    let cont_joined: String = cont_assembled
        .trace
        .messages
        .iter()
        .map(|m| m.content.as_str())
        .collect::<Vec<_>>()
        .join("\n");
    assert!(
        cont_joined.contains("setLastUser=第五轮旧玩家发言|"),
        "continue with empty user_text must fall back to latest history user message, got:\n{cont_joined}"
    );
    assert!(
        cont_joined.contains("|setLastAny=第五轮角色回复正文"),
        "continue must resolve lastMessage to lastCharMessage, got:\n{cont_joined}"
    );

    let _ = std::fs::remove_dir_all(&root);
}

#[tokio::test]
async fn continue_places_prose_before_post_history_avoids_double_append_and_regenerate_sets_gen_type() {
    let root = std::env::temp_dir().join(format!(
        "elaina_continue_regen_audit_{}",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let mgr = Arc::new(TheaterManager::new(&root));

    // Create a card with an embedded lorebook entry triggered by opening greeting keyword.
    let card_json = serde_json::json!({
        "spec": "chara_card_v2",
        "data": {
            "name": "艾莉",
            "first_mes": "钟楼顶层的星象仪突然发出了低鸣。",
            "character_book": {
                "entries": [
                    {
                        "id": 1,
                        "keys": ["星象仪"],
                        "comment": "星象仪设定",
                        "content": "星象仪是古代观星者留下的时序装置。",
                        "enabled": true,
                        "position": "after_char"
                    }
                ]
            }
        }
    })
    .to_string();
    let card = mgr.import_card_bytes(card_json.as_bytes()).unwrap();

    // External preset with a post-history marker block (`postHistory`) and `{{lastGenerationType}}`.
    let mut ext_preset = default_direct_narrative_preset();
    ext_preset.id = "preset_audit_continue_regen".into();
    ext_preset.name = "Audit Continue/Regen".into();
    ext_preset.builtin = false;
    ext_preset.prefill_mode = PrefillMode::Disabled;
    ext_preset.prompts = vec![
        crate::domain::stage::PromptBlock {
            id: "main".into(),
            name: "Main".into(),
            identifier: "main".into(),
            role: PromptRole::System,
            content: "GEN={{lastGenerationType}}".into(),
            enabled: true,
            marker: false,
            injection_position: crate::domain::stage::InjectionPosition::Relative,
            injection_depth: 0,
            injection_order: 100,
        },
        crate::domain::stage::PromptBlock {
            id: "wi_after".into(),
            name: "WI".into(),
            identifier: "worldInfoAfter".into(),
            role: PromptRole::System,
            content: String::new(),
            enabled: true,
            marker: true,
            injection_position: crate::domain::stage::InjectionPosition::Relative,
            injection_depth: 0,
            injection_order: 100,
        },
        crate::domain::stage::PromptBlock {
            id: "chat_hist".into(),
            name: "Chat History".into(),
            identifier: "chatHistory".into(),
            role: PromptRole::System,
            content: String::new(),
            enabled: true,
            marker: true,
            injection_position: crate::domain::stage::InjectionPosition::Relative,
            injection_depth: 0,
            injection_order: 100,
        },
        crate::domain::stage::PromptBlock {
            id: "post_hist".into(),
            name: "Post History".into(),
            identifier: "postHistory".into(),
            role: PromptRole::System,
            content: "POST_HISTORY_SENTINEL|CHAR={{lastCharMessage}}".into(),
            enabled: true,
            marker: false,
            injection_position: crate::domain::stage::InjectionPosition::Relative,
            injection_depth: 0,
            injection_order: 100,
        },
    ];
    let saved_preset = mgr.save_preset(ext_preset).unwrap();

    let sess = mgr.create_session(&card.id, None, None).unwrap();
    mgr.update_session_settings(
        &sess.id,
        None,
        None,
        Some(Some(saved_preset.id.clone())),
        None,
        None,
        None,
    )
    .unwrap();
    let root_node_id = sess.story_nodes[0].id.clone();

    let config = RuntimeConfig::default();
    let repo: Arc<dyn MemoryRepo> = Arc::new(
        crate::infra::database::sqlite_memory::SqliteMemoryRepository::open_in_memory().unwrap(),
    );
    let e5 = LocalE5Embedder::new();

    // 1. Continue on root opening node (non-prefill):
    //    - Opening greeting ("星象仪") must trigger lorebook
    //    - `existing_prose` & continuation nudge must appear BEFORE `POST_HISTORY_SENTINEL`
    //    - `lastCharMessage` must resolve to opening greeting prose
    let prep_cont = mgr
        .prepare_turn_request(
            &sess.id,
            "continue",
            "",
            None,
            Some(&root_node_id),
            None,
            &config,
            e5.clone(),
            &repo,
        )
        .await
        .unwrap();
    let msgs = prep_cont["request"]["messages"].as_array().unwrap();
    let joined: String = msgs
        .iter()
        .filter_map(|m| m["content"].as_str())
        .collect::<Vec<_>>()
        .join("\n---\n");
    assert!(
        joined.contains("古代观星者留下的时序装置"),
        "opening greeting continue must trigger lorebook scan, got:\n{joined}"
    );
    let prose_pos = msgs
        .iter()
        .position(|m| {
            m["role"].as_str() == Some("assistant")
                && m["content"]
                    .as_str()
                    .unwrap_or("")
                    .contains("星象仪突然发出了低鸣")
        })
        .expect("opening prose assistant message present");
    let post_hist_pos = msgs
        .iter()
        .position(|m| {
            m["content"]
                .as_str()
                .unwrap_or("")
                .contains("POST_HISTORY_SENTINEL")
        })
        .expect("postHistory sentinel present");
    assert!(
        prose_pos < post_hist_pos,
        "existing_prose must be placed inside chatHistory BEFORE post_history_rel"
    );
    assert!(
        msgs[post_hist_pos]["content"]
            .as_str()
            .unwrap_or("")
            .contains("CHAR=钟楼顶层的星象仪突然发出了低鸣。"),
        "root opening continue must populate lastCharMessage"
    );

    // Verify CachedPreparedTurn did NOT duplicate `existing_prose` when retrieved via token.
    let token = prep_cont["prepareToken"].as_str().unwrap();
    let cached = mgr
        .take_prepared_turn(token, &sess.id, "continue")
        .expect("cached prepared continue turn");
    let prose_occurrences = cached
        .assembled
        .messages
        .iter()
        .filter(|m| {
            m["role"].as_str() == Some("assistant")
                && m["content"]
                    .as_str()
                    .unwrap_or("")
                    .contains("星象仪突然发出了低鸣")
        })
        .count();
    assert_eq!(prose_occurrences, 1, "existing_prose must appear exactly once");

    // 2. Regenerate mode must pass `generation_type = "regenerate"` (not "normal").
    let prep_regen = mgr
        .prepare_turn_request(
            &sess.id,
            "regenerate",
            "重新尝试触发",
            None,
            Some(&root_node_id),
            None,
            &config,
            e5,
            &repo,
        )
        .await
        .unwrap();
    let regen_joined: String = prep_regen["request"]["messages"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|m| m["content"].as_str())
        .collect::<Vec<_>>()
        .join("\n");
    assert!(
        regen_joined.contains("GEN=regenerate"),
        "regenerate mode must expand lastGenerationType to regenerate, got:\n{regen_joined}"
    );
    let regen_tok = prep_regen["prepareToken"].as_str().unwrap();
    assert!(
        mgr.take_prepared_turn(regen_tok, &sess.id, "regenerate")
            .is_some(),
        "regenerate prepare_token must be stored under mode 'regenerate'"
    );

    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn auto_heals_legacy_misclassified_at_depth_lorebook_entries_on_catalog_load() {
    use crate::domain::stage::LorebookPosition;

    let root = std::env::temp_dir().join(format!(
        "elaina_heal_at_depth_{}",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let mgr1 = TheaterManager::new(&root);

    // Seed an already-persisted card whose MVU rule entry was wrongly saved as `AfterChar`
    // while `extensions.position = 4` (`AtDepth`) and `extensions.depth = 0`.
    let bad_entry = LorebookEntry {
        id: "mvu_rule_0".into(),
        name: "[mvu_update]变量更新规则".into(),
        keys: vec![],
        secondary_keys: vec![],
        content: "Emit <UpdateVariable> every turn.".into(),
        priority: 10,
        order: 100,
        position: LorebookPosition::AfterChar,
        depth: 4,
        role: PromptRole::System,
        enabled: true,
        constant: true,
        selective: false,
        use_regex: false,
        recursive: false,
        prevent_recursion: false,
        case_sensitive: false,
        match_whole_words: false,
        scan_depth: None,
        selective_logic: LorebookSelectiveLogic::AndAny,
        exclude_recursion: false,
        sticky: None,
        cooldown: None,
        delay: None,
        use_probability: false,
        probability: 100,
        group: String::new(),
        group_weight: 100,
        extensions: Some(json!({ "position": 4, "depth": 0, "role": 1 })),
    };

    let card = CharacterCard {
        id: "card.legacy.mvu".into(),
        name: "Legacy MVU Card".into(),
        character_version: String::new(),
        source_update_url: None,
        description: String::new(),
        personality: String::new(),
        scenario: String::new(),
        first_mes: "Hi".into(),
        mes_example: String::new(),
        system_prompt: String::new(),
        creator_notes: String::new(),
        post_history_instructions: String::new(),
        alternate_greetings: Vec::new(),
        tags: Vec::new(),
        visual_kind: CharacterVisualKind::CardAvatar,
        avatar_path: None,
        expression_sprites: BTreeMap::new(),
        voice_binding: None,
        memory_scope: MemoryScope::Isolated,
        lorebook: vec![bad_entry],
        linked_worldbooks: Vec::new(),
        regex_scripts: Vec::new(),
        tavern_helper_scripts: Vec::new(),
    };

    {
        let mut cat = mgr1.lock_catalog();
        cat.cards.push(card);
        mgr1.save_catalog(&cat).unwrap();
    }

    // Fresh manager load must auto-heal position -> AtDepth, depth -> 0, role -> User,
    // and persist the repaired card to disk.
    let mgr2 = TheaterManager::new(&root);
    {
        let cat2 = mgr2.lock_catalog();
        let healed_card = cat2
            .cards
            .iter()
            .find(|c| c.id == "card.legacy.mvu")
            .expect("legacy card present");
        let entry = &healed_card.lorebook[0];
        assert_eq!(entry.position, LorebookPosition::AtDepth);
        assert_eq!(entry.depth, 0);
        assert_eq!(entry.role, PromptRole::User);
    }

    // Reload a third time to verify healed state was persisted cleanly (and migration is idempotent).
    let mgr3 = TheaterManager::new(&root);
    {
        let cat3 = mgr3.lock_catalog();
        let entry = &cat3
            .cards
            .iter()
            .find(|c| c.id == "card.legacy.mvu")
            .unwrap()
            .lorebook[0];
        assert_eq!(entry.position, LorebookPosition::AtDepth);
        assert_eq!(entry.depth, 0);
        assert_eq!(entry.role, PromptRole::User);
    }

    let _ = std::fs::remove_dir_all(&root);
}
