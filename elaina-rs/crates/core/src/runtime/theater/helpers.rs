//! Pure helper functions for Theater prompt assembly wiring, output/MVU parsing, lorebooks, and CG prompts.

use super::*;

pub(super) fn extract_clean_turn_prose_for_cg(turn: &TheaterTurn) -> String {
    turn.beats
        .iter()
        .map(|b| {
            let (without_think, _) = extract_thinking_blocks(&b.display_text);
            let without_status = strip_status_blocks_for_prompt(&without_think);
            without_status.trim().to_string()
        })
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join("\n\n")
}

pub(super) fn build_deterministic_cg_prompt(
    card: &CharacterCard,
    turn: &TheaterTurn,
    scene_tag: Option<&str>,
    lighting: Option<&str>,
    style_prefix: &str,
) -> String {
    let cleaned_prose = extract_clean_turn_prose_for_cg(turn);
    let prefix = if style_prefix.trim().is_empty() {
        "High-quality Japanese anime light novel illustration, painterly cinematic lighting, no text, no speech bubbles, no UI."
    } else {
        style_prefix.trim()
    };
    let char_bio: String = card.description.trim().chars().take(220).collect();
    let moment_excerpt: String = cleaned_prose.chars().take(480).collect();
    format!(
        "{prefix} Character: {name} ({char_bio}). Scene: {scene}. Lighting: {light}. Moment: {moment_excerpt}",
        name = card.name,
        scene = scene_tag.unwrap_or("story scene"),
        light = lighting.unwrap_or("cinematic"),
    )
}

pub(super) fn load_card_reference_image(
    card: &CharacterCard,
    emotion: Option<&str>,
) -> Option<ReferenceImageInput> {
    const MAX_REF_BYTES: u64 = 8 * 1024 * 1024;
    let candidate_path = emotion
        .and_then(|emo| card.expression_sprites.get(&emo.to_ascii_lowercase()))
        .or_else(|| card.avatar_path.as_ref())?;
    let path = Path::new(candidate_path);
    let meta = std::fs::metadata(path).ok()?;
    if !meta.is_file() || meta.len() == 0 || meta.len() > MAX_REF_BYTES {
        return None;
    }
    let bytes = std::fs::read(path).ok()?;
    let (mime_type, ext) = if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        ("image/png", "png")
    } else if bytes.starts_with(&[0xff, 0xd8, 0xff]) {
        ("image/jpeg", "jpg")
    } else if bytes.len() >= 12 && &bytes[..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
        ("image/webp", "webp")
    } else {
        return None;
    };
    Some(ReferenceImageInput {
        slot_id: "card_portrait".into(),
        file_name: format!("character_ref.{ext}"),
        mime_type,
        bytes,
    })
}

pub(super) fn emit_theater_event(
    event_bus: &EventBus,
    kind: EventKind,
    status: OperationStatus,
    payload: Value,
) {
    event_bus.emit_object(
        ObjectEvent::new(new_protocol_id("evt"), "runtime.theater", kind)
            .with_status(status)
            .with_payload(payload),
    );
}

pub(super) fn build_turn_text_windows(turns: &[TheaterTurn], max_turns: usize) -> Vec<String> {
    turns
        .iter()
        .rev()
        .take(max_turns)
        .rev()
        .map(|turn| {
            if let Some(input) = &turn.user_input {
                format!("玩家: {input}")
            } else {
                turn.beats
                    .iter()
                    .map(|b| format!("{}: {}", b.speaker_id, b.display_text))
                    .collect::<Vec<_>>()
                    .join("\n")
            }
        })
        .collect()
}

pub(super) fn forbidden_name_tokens(name: &str) -> Vec<String> {
    let mut out = Vec::new();
    let trimmed = name.trim();
    if !trimmed.is_empty() {
        out.push(trimmed.to_string());
    }
    for part in trimmed.split(['(', ')', '（', '）', '·', ' ']) {
        let p = part.trim();
        if p.chars().count() >= 2 && !out.iter().any(|existing| existing == p) {
            out.push(p.to_string());
        }
    }
    out
}

pub(super) fn take_next_ndjson_object(pending: &mut String) -> Option<String> {
    loop {
        let trimmed_len = pending.len() - pending.trim_start().len();
        if trimmed_len > 0 {
            pending.drain(..trimmed_len);
        }
        if pending.is_empty() {
            return None;
        }
        if pending.starts_with("```") {
            if let Some(nl) = pending.find('\n') {
                pending.drain(..=nl);
                continue;
            }
            return None;
        }
        if !pending.starts_with('{') {
            if let Some(next_brace) = pending.find('{') {
                pending.drain(..next_brace);
                continue;
            }
            pending.clear();
            return None;
        }
        let Ok(Some(len)) = complete_json_object_len(pending) else {
            return None;
        };
        let obj = pending[..len].to_string();
        pending.drain(..len);
        return Some(obj);
    }
}

pub(super) fn extract_sparks_from_value(val: &Value, sparks: &mut Vec<String>) {
    if let Some(arr) = val.get("actions").and_then(Value::as_array) {
        *sparks = arr
            .iter()
            .filter_map(Value::as_str)
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .take(3)
            .collect();
    }
}

pub(super) fn resolve_model_profile(
    catalog: &TheaterCatalog,
    provider: &str,
    model: &str,
) -> Option<TheaterModelProfile> {
    let prov = provider.trim();
    let mod_id = model.trim();
    if mod_id.is_empty() {
        return None;
    }
    if !prov.is_empty() {
        if let Some(found) = catalog.model_profiles.iter().find(|p| {
            !p.provider.trim().is_empty()
                && p.provider.trim().eq_ignore_ascii_case(prov)
                && p.model.trim().eq_ignore_ascii_case(mod_id)
        }) {
            return Some(found.clone());
        }
    }
    catalog
        .model_profiles
        .iter()
        .find(|p| p.provider.trim().is_empty() && p.model.trim().eq_ignore_ascii_case(mod_id))
        .cloned()
}

pub(super) fn resolve_persona_for_ids(
    catalog: &TheaterCatalog,
    persona_id: Option<&str>,
    user_name_override: Option<&str>,
) -> UserPersona {
    let custom_name = user_name_override.map(str::trim).filter(|s| !s.is_empty());
    let default_persona = catalog
        .default_persona_id
        .as_deref()
        .and_then(|def_id| catalog.personas.iter().find(|p| p.id == def_id))
        .or_else(|| catalog.personas.first())
        .cloned()
        .unwrap_or_else(default_user_persona);

    if persona_id == Some(PERSONA_CARD_NATIVE_ID) {
        return UserPersona {
            id: PERSONA_CARD_NATIVE_ID.into(),
            name: custom_name
                .map(ToOwned::to_owned)
                .unwrap_or(default_persona.name),
            description: String::new(),
            avatar_path: None,
            updated_at: String::new(),
        };
    }

    let mut resolved = persona_id
        .and_then(|pid| catalog.personas.iter().find(|p| p.id == pid))
        .cloned()
        .unwrap_or(default_persona);

    if let Some(name) = custom_name {
        resolved.name = name.to_string();
    }
    resolved
}

pub(crate) fn resolve_effective_persona(
    catalog: &TheaterCatalog,
    session: Option<&TheaterSession>,
) -> UserPersona {
    resolve_persona_for_ids(
        catalog,
        session.and_then(|s| s.persona_id.as_deref()),
        session.and_then(|s| s.user_name_override.as_deref()),
    )
}

pub(super) fn resolve_effective_preset(
    catalog: &TheaterCatalog,
    session: &TheaterSession,
    card: &CharacterCard,
) -> TheaterPreset {
    if let Some(pid) = session.preset_id.as_deref() {
        if let Some(p) = catalog.presets.iter().find(|p| p.id == pid) {
            return p.clone();
        }
    }
    if card.id == BUILTIN_ELAINA_CARD_ID {
        if let Some(p) = catalog
            .presets
            .iter()
            .find(|p| p.id == BUILTIN_PRESET_DIRECTOR_ID)
        {
            return p.clone();
        }
        return default_director_ndjson_preset();
    }
    if let Some(active_id) = catalog.active_preset_id.as_deref() {
        if let Some(p) = catalog.presets.iter().find(|p| p.id == active_id) {
            return p.clone();
        }
    }
    catalog
        .presets
        .first()
        .cloned()
        .unwrap_or_else(default_direct_narrative_preset)
}

pub(super) fn normalize_worldbook_link_name(raw: &str) -> String {
    let trimmed = raw.trim();
    let without_ext = trimmed
        .strip_suffix(".json")
        .or_else(|| trimmed.strip_suffix(".JSON"))
        .unwrap_or(trimmed);
    without_ext.trim().to_ascii_lowercase()
}

pub(crate) fn worldbook_matches_card_links(wb: &Worldbook, card: &CharacterCard) -> bool {
    if card.linked_worldbooks.is_empty() {
        return false;
    }
    let wb_norm = normalize_worldbook_link_name(&wb.name);
    if wb_norm.is_empty() {
        return false;
    }
    card.linked_worldbooks
        .iter()
        .any(|link| normalize_worldbook_link_name(link) == wb_norm)
}

pub(crate) fn collect_active_worldbooks(
    catalog: &TheaterCatalog,
    session: &TheaterSession,
    card: Option<&CharacterCard>,
) -> Vec<Worldbook> {
    catalog
        .worldbooks
        .iter()
        .filter(|wb| {
            wb.enabled_globally
                || session.worldbook_ids.iter().any(|id| id == &wb.id)
                || card.is_some_and(|c| worldbook_matches_card_links(wb, c))
        })
        .cloned()
        .collect()
}

pub(super) fn turns_to_history_pairs(turns: &[TheaterTurn]) -> Vec<HistoryTurnPair> {
    turns_to_history_pairs_with_mode(turns, false)
}

/// Converts active-branch turns into `(user, assistant)` history pairs.
/// When `prefer_raw_output` is true (external SillyTavern presets), uses `turn.raw_output`
/// (with `<think>` blocks stripped) so depth-scoped `promptOnly` regexes can match original
/// protocol tags (`<game>`, `<options>`, `<ta_record>`, etc.) instead of already-cleaned display text.
pub(super) fn turns_to_history_pairs_with_mode(
    turns: &[TheaterTurn],
    prefer_raw_output: bool,
) -> Vec<HistoryTurnPair> {
    let mut pairs: Vec<HistoryTurnPair> = Vec::new();
    let mut pending_user: Option<String> = None;
    for turn in turns {
        if turn.role == "user" {
            if let Some(prev_u) = pending_user.take() {
                pairs.push(HistoryTurnPair {
                    node_id: None,
                    user_text: Some(prev_u),
                    assistant_text: String::new(),
                });
            }
            pending_user = turn.user_input.clone();
        } else {
            let assistant_text = if prefer_raw_output {
                turn.raw_output
                    .as_deref()
                    .map(|raw| {
                        let (cleaned, _) =
                            crate::service::performance::prompt_assembler::extract_thinking_blocks(
                                raw,
                            );
                        cleaned.trim().to_string()
                    })
                    .filter(|s| !s.is_empty())
                    .unwrap_or_else(|| {
                        turn.beats
                            .iter()
                            .map(|b| b.display_text.trim())
                            .filter(|s| !s.is_empty())
                            .collect::<Vec<_>>()
                            .join("\n\n")
                    })
            } else {
                turn.beats
                    .iter()
                    .map(|b| b.display_text.trim())
                    .filter(|s| !s.is_empty())
                    .collect::<Vec<_>>()
                    .join("\n\n")
            };
            pairs.push(HistoryTurnPair {
                node_id: Some(turn.id.clone()),
                user_text: pending_user.take(),
                assistant_text,
            });
        }
    }
    if let Some(u) = pending_user {
        pairs.push(HistoryTurnPair {
            node_id: None,
            user_text: Some(u),
            assistant_text: String::new(),
        });
    }
    pairs
}

/// For external presets, disable host status-block pruning ONLY when the active preset or
/// active card actually defines at least one enabled `promptOnly` regex script. Plain
/// status-block cards without `promptOnly` regexes keep host pruning active to prevent
/// piling up dozens of identical status tables.
pub(super) fn should_prune_old_status_blocks(
    preset: &TheaterPreset,
    card: &CharacterCard,
    session_setting: bool,
) -> bool {
    if !session_setting {
        return false;
    }
    if preset.builtin {
        return true;
    }
    let has_prompt_only_regex = preset
        .regex_scripts
        .iter()
        .chain(card.regex_scripts.iter())
        .any(|r| {
            r.enabled
                && !r.find_regex.trim().is_empty()
                && (r.prompt_only
                    || r.placement
                        .contains(&crate::domain::stage::RegexPlacement::PromptOnly))
        });
    !has_prompt_only_regex
}

/// Build the fallback user continuation nudge when assistant prefill is disabled or rejected.
/// Built-in presets retain the host continuation prompt; external presets receive a clean,
/// minimal neutral instruction without quoting `tail_snippet` or mentioning host stage tags.
pub(super) fn build_continue_fallback_user_instruction(
    preset: &TheaterPreset,
    existing_prose: &str,
) -> String {
    if !preset.builtin {
        return "请从中断处直接继续往下写，不要重复前文已写过的内容。".to_string();
    }
    let tail_snippet: String = {
        let chars: Vec<char> = existing_prose.chars().collect();
        let start = chars.len().saturating_sub(120);
        chars[start..]
            .iter()
            .collect::<String>()
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
    };
    format!(
        "（系统续写指令：请紧接你上一条回复末尾的「{tail_snippet}」直接继续往下写，不要重复已写过的句子，保持人物语气与文风完全连贯，并在本段结束时按设定补全状态栏与舞台标签。）"
    )
}

/// Build outgoing `messages[]` for `AssistantMessage` prefill continuation from a clean
/// unmutated `AssembledPrompt`, replacing any preset trailing assistant prefill with the
/// existing page prose (never mutating the cached `AssembledPrompt`).
pub(super) fn build_assistant_prefill_continue_messages(
    assembled: &crate::service::performance::AssembledPrompt,
    existing_prose: &str,
) -> Vec<Value> {
    let mut messages = assembled.messages.clone();
    if !assembled.prefill_prefix.is_empty()
        && messages
            .last()
            .and_then(|m| m.get("role"))
            .and_then(Value::as_str)
            == Some("assistant")
    {
        messages.pop();
    }
    if !existing_prose.is_empty() {
        messages.push(json!({
            "role": "assistant",
            "content": existing_prose,
        }));
    }
    messages
}

/// Persist mutated `chat[idx].extra` diffs returned by SPreset `FinalRequestProcessing`
/// onto the matching `TheaterStoryNode`s (`user_<node_id>` -> `node.extra`,
/// `<node_id>` -> `node.stage_turn.extra`).
pub(super) fn apply_chat_extra_updates_to_session(
    target: &mut TheaterSession,
    updates: &BTreeMap<String, serde_json::Map<String, Value>>,
) {
    for (turn_key, extra_map) in updates {
        if turn_key == "__pending_user__" {
            continue;
        }
        if let Some(node_id) = turn_key.strip_prefix("user_") {
            if let Some(node) = target.story_nodes.iter_mut().find(|n| n.id == node_id) {
                node.extra = extra_map.clone();
            }
        } else if let Some(node) = target.story_nodes.iter_mut().find(|n| n.id == *turn_key) {
            node.stage_turn.extra = extra_map.clone();
            if node.user_input.is_none() {
                node.extra = extra_map.clone();
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
pub(super) async fn build_turn_assembly(
    session: &TheaterSession,
    card: &CharacterCard,
    preset: &TheaterPreset,
    persona: &UserPersona,
    worldbooks: &[Worldbook],
    global_regex: &[RegexScript],
    context_turns: &[TheaterTurn],
    branch_memory_tables: &[TheaterMemoryTable],
    user_text: &str,
    guided_instruction: Option<&str>,
    generation_type: &str,
    inject_typography_guide: bool,
    config: &RuntimeConfig,
    local_e5: LocalE5Embedder,
    embedding_cache: &LorebookEmbeddingCache,
    history_embedding_cache: &HistoryEmbeddingCache,
    repo: &Arc<dyn MemoryRepo>,
    local_vars: &mut BTreeMap<String, String>,
    global_vars: &mut BTreeMap<String, String>,
    lorebook_state: &mut LorebookTemporalState,
) -> crate::service::performance::AssembledPrompt {
    build_turn_assembly_with_continue_seed(
        session,
        card,
        preset,
        persona,
        worldbooks,
        global_regex,
        context_turns,
        branch_memory_tables,
        user_text,
        guided_instruction,
        generation_type,
        None,
        inject_typography_guide,
        config,
        local_e5,
        embedding_cache,
        history_embedding_cache,
        repo,
        local_vars,
        global_vars,
        lorebook_state,
    )
    .await
}

#[allow(clippy::too_many_arguments)]
pub(super) async fn build_turn_assembly_with_continue_seed(
    session: &TheaterSession,
    card: &CharacterCard,
    preset: &TheaterPreset,
    persona: &UserPersona,
    worldbooks: &[Worldbook],
    global_regex: &[RegexScript],
    context_turns: &[TheaterTurn],
    branch_memory_tables: &[TheaterMemoryTable],
    user_text: &str,
    guided_instruction: Option<&str>,
    generation_type: &str,
    continue_seed_prose: Option<&str>,
    inject_typography_guide: bool,
    config: &RuntimeConfig,
    local_e5: LocalE5Embedder,
    embedding_cache: &LorebookEmbeddingCache,
    history_embedding_cache: &HistoryEmbeddingCache,
    repo: &Arc<dyn MemoryRepo>,
    local_vars: &mut BTreeMap<String, String>,
    global_vars: &mut BTreeMap<String, String>,
    lorebook_state: &mut LorebookTemporalState,
) -> crate::service::performance::AssembledPrompt {
    let companion_facts = if can_read_companion_memory(StageSurface::Theater, session.memory_scope)
    {
        repo.get_all_user_facts()
            .unwrap_or_default()
            .into_iter()
            .take(8)
            .map(|f| format!("{}: {}", f.key, f.value))
            .collect::<Vec<_>>()
    } else {
        Vec::new()
    };

    // Filter hidden/archived turns BEFORE building lorebook scan windows so archived chapters
    // never re-trigger stale worldbook keywords.
    let ordered_stage_ids: Vec<&str> = context_turns
        .iter()
        .filter(|t| t.role == "stage")
        .map(|t| t.id.as_str())
        .collect();
    let active_node_set: std::collections::HashSet<&str> =
        ordered_stage_ids.iter().copied().collect();
    let hidden_node_ids = session.hidden_node_ids_for_stage_order(&ordered_stage_ids);
    let visible_context_turns: Vec<TheaterTurn> =
        if hidden_node_ids.is_empty() && session.hidden_turn_ids.is_empty() {
            context_turns.to_vec()
        } else {
            context_turns
                .iter()
                .filter(|t| {
                    if session.hidden_turn_ids.iter().any(|h| h == &t.id) {
                        return false;
                    }
                    if t.role == "stage" {
                        !hidden_node_ids.contains(t.id.as_str())
                    } else {
                        !t.id
                            .strip_prefix("user_")
                            .is_some_and(|nid| hidden_node_ids.contains(nid))
                    }
                })
                .cloned()
                .collect()
        };

    let mut turn_texts = build_turn_text_windows(&visible_context_turns, 24);
    if let Some(seed_prose) = continue_seed_prose
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        if turn_texts.is_empty() {
            turn_texts.push(format!("{}: {seed_prose}", card.name));
        }
    }
    let e5_retriever =
        HybridLorebookRetriever::with_local_e5_cached(local_e5.clone(), embedding_cache.clone());
    let kw_retriever = HybridLorebookRetriever::keyword_only();
    let current_branch_turn = ordered_stage_ids.len().saturating_add(1);
    let roll_seed = Utc::now().timestamp_nanos_opt().unwrap_or(0) as u64;
    let preset_scan_depth = preset.lorebook_scan_depth.max(1);

    let mut all_attributed: Vec<AttributedLoreHit> = Vec::new();
    let global_budget = LorebookBudget {
        max_entries: preset.lorebook_max_entries.max(1),
        max_chars: preset.lorebook_max_chars.max(400),
        semantic_threshold: preset.lorebook_semantic_threshold,
        recursive_depth: preset.lorebook_recursive_depth,
    };

    if !card.lorebook.is_empty() {
        // Card embedded lorebooks default to strictly deterministic keyword/regex/recursive
        // matching (zero unprompted E5 semantic activations).
        let hits = kw_retriever
            .retrieve_with_options(
                &card.lorebook,
                &turn_texts,
                user_text,
                global_budget,
                LorebookMatchOptions {
                    current_turn: current_branch_turn,
                    default_scan_depth: Some(preset_scan_depth),
                    roll_seed,
                    use_semantic: false,
                    char_name: Some(card.name.clone()),
                    user_name: Some(persona.name.clone()),
                },
                Some(lorebook_state),
            )
            .await;
        for hit in hits {
            all_attributed.push(AttributedLoreHit {
                worldbook_name: format!("{} · 内嵌世界书", card.name),
                hit,
            });
        }
    }

    for wb in worldbooks {
        if wb.entries.is_empty() {
            continue;
        }
        let wb_budget = LorebookBudget {
            max_entries: wb.max_entries.min(global_budget.max_entries).max(1),
            max_chars: wb.max_chars.min(global_budget.max_chars).max(400),
            semantic_threshold: global_budget.semantic_threshold,
            recursive_depth: global_budget.recursive_depth,
        };
        let wb_scan_depth = if wb.scan_depth > 0 {
            wb.scan_depth
        } else {
            preset_scan_depth
        };
        let retriever = if wb.use_semantic {
            &e5_retriever
        } else {
            &kw_retriever
        };
        let hits = retriever
            .retrieve_with_options(
                &wb.entries,
                &turn_texts,
                user_text,
                wb_budget,
                LorebookMatchOptions {
                    current_turn: current_branch_turn,
                    default_scan_depth: Some(wb_scan_depth),
                    roll_seed,
                    use_semantic: wb.use_semantic,
                    char_name: Some(card.name.clone()),
                    user_name: Some(persona.name.clone()),
                },
                Some(lorebook_state),
            )
            .await;
        for hit in hits {
            all_attributed.push(AttributedLoreHit {
                worldbook_name: wb.name.clone(),
                hit,
            });
        }
    }

    let is_deterministic_hit = |h: &crate::domain::stage::LorebookMatch| {
        h.constant || h.matched_by_sticky || h.matched_by_keyword || h.matched_by_recursion
    };
    all_attributed.sort_by(|a, b| {
        b.hit
            .constant
            .cmp(&a.hit.constant)
            .then_with(|| is_deterministic_hit(&b.hit).cmp(&is_deterministic_hit(&a.hit)))
            .then_with(|| b.hit.matched_by_sticky.cmp(&a.hit.matched_by_sticky))
            .then_with(|| b.hit.priority.cmp(&a.hit.priority))
            .then_with(|| b.hit.score.total_cmp(&a.hit.score))
            .then_with(|| a.hit.order.cmp(&b.hit.order))
            .then_with(|| a.hit.id.cmp(&b.hit.id))
    });
    let const_entry_ceiling = global_budget.max_entries.saturating_mul(4).max(64);
    let const_char_ceiling = global_budget.max_chars.saturating_mul(4).max(32_000);
    let mut final_lore_hits = Vec::new();
    let mut used_const_chars = 0usize;
    let mut dynamic_entries = 0usize;
    let mut dynamic_chars = 0usize;
    for item in all_attributed {
        let len = item.hit.content.chars().count();
        if item.hit.constant {
            if final_lore_hits.len() >= const_entry_ceiling
                || used_const_chars + len > const_char_ceiling
            {
                continue;
            }
            used_const_chars += len;
            final_lore_hits.push(item);
        } else {
            if dynamic_entries >= global_budget.max_entries
                || dynamic_chars + len > global_budget.max_chars
            {
                continue;
            }
            dynamic_entries += 1;
            dynamic_chars += len;
            final_lore_hits.push(item);
        }
    }

    let voice_lang = card
        .voice_binding
        .as_ref()
        .map(|b| b.language.as_str())
        .filter(|s| !s.trim().is_empty())
        .unwrap_or(config.companion.tts_speech_language.as_str());

    // Populate `effective_story_summary` whenever the active branch has enabled chronicles
    // hiding covered turns OR a non-empty user/branch summary — even for external presets —
    // so archived plot never vanishes when `hide_covered_turns` hides older turns. Because
    // `story_summary` is anchored at the history-start boundary, it remains static between
    // archive batches without busting prefix KV cache.
    let branch_leaf_id = ordered_stage_ids.last().copied();
    let has_hiding_chronicle = session
        .active_chronicles_for_nodes(&active_node_set)
        .iter()
        .any(|c| c.hide_covered_turns);
    let has_branch_summary = !session
        .resolve_branch_story_summary(branch_leaf_id)
        .trim()
        .is_empty();
    let effective_story_summary = if preset.builtin || has_hiding_chronicle || has_branch_summary {
        session.compose_branch_summary_for_leaf(&active_node_set, branch_leaf_id)
    } else {
        String::new()
    };
    let history_window_anchor = session.resolve_history_window_anchor(&ordered_stage_ids);
    // Pure Preset Contract: external SillyTavern presets receive raw_output history so depth-scoped
    // promptOnly regexes match original tags (`<game>`, `<options>`, `<ta_record>`, etc.).
    let history_pairs = turns_to_history_pairs_with_mode(&visible_context_turns, !preset.builtin);

    // Branch-isolated Historical Chat RAG over archived/hidden & older out-of-recent-window turns.
    let recalled_memories = if preset.builtin && session.compaction.history_rag_enabled {
        let recent_visible_ids: std::collections::HashSet<&str> = visible_context_turns
            .iter()
            .filter(|t| t.role == "stage")
            .rev()
            .take(6)
            .map(|t| t.id.as_str())
            .collect();
        let mut rag_candidates: Vec<HistoryRagCandidate> = Vec::new();
        let mut pending_user_text: Option<String> = None;
        let mut chapter_counter = 0usize;
        for turn in context_turns {
            if turn.role == "user" {
                pending_user_text = turn.user_input.clone();
                continue;
            }
            chapter_counter += 1;
            let u_text = pending_user_text.take().unwrap_or_default();
            if recent_visible_ids.contains(turn.id.as_str()) {
                continue;
            }
            let a_text = turn
                .beats
                .iter()
                .map(|b| strip_status_blocks_for_prompt(b.display_text.trim()))
                .filter(|s| !s.is_empty())
                .collect::<Vec<_>>()
                .join("\n");
            if u_text.trim().is_empty() && a_text.trim().is_empty() {
                continue;
            }
            rag_candidates.push(HistoryRagCandidate {
                node_id: turn.id.clone(),
                chapter_index: chapter_counter,
                user_text: u_text,
                assistant_text: a_text,
            });
        }
        if rag_candidates.is_empty() {
            Vec::new()
        } else {
            let rag_query = if user_text.chars().count() < 12 {
                let prev_a = history_pairs
                    .last()
                    .map(|p| p.assistant_text.as_str())
                    .unwrap_or("");
                format!("{user_text}\n{}", prev_a.chars().take(240).collect::<String>())
            } else {
                user_text.to_string()
            };
            let history_retriever = HybridHistoryRetriever::with_local_e5_cached(
                local_e5,
                history_embedding_cache.clone(),
            );
            history_retriever
                .recall(&rag_candidates, &rag_query, HistoryRagBudget::default())
                .await
        }
    } else {
        Vec::new()
    };
    let current_user_trimmed = user_text.trim();
    let last_user_message = if generation_type != "continue" && !current_user_trimmed.is_empty() {
        current_user_trimmed
    } else {
        history_pairs
            .iter()
            .rev()
            .find_map(|p| {
                p.user_text
                    .as_deref()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
            })
            .unwrap_or("")
    };
    let last_char_message = history_pairs
        .iter()
        .rev()
        .map(|p| p.assistant_text.as_str())
        .find(|s| !s.trim().is_empty())
        .or_else(|| continue_seed_prose.map(str::trim).filter(|s| !s.is_empty()))
        .unwrap_or("");

    let scene_tag = session
        .current_scene_tag
        .as_deref()
        .unwrap_or("opening_scene");
    let lighting = session.current_lighting.as_deref().unwrap_or("warm_dusk");
    let bgm_mood = session
        .current_bgm_mood
        .as_deref()
        .unwrap_or("gentle_ambient");
    let weather = infer_weather_from_context(Some(scene_tag), Some(lighting), Some(bgm_mood), "");
    let stage_state_note = format!(
        "# 当前舞台状态\n- sceneTag: {scene_tag}\n- lighting: {lighting}\n- bgmMood: {bgm_mood}\n- weather: {weather}"
    );

    let mut merged_regex = Vec::new();
    merged_regex.extend(global_regex.iter().cloned());
    merged_regex.extend(preset.regex_scripts.iter().cloned());
    merged_regex.extend(card.regex_scripts.iter().cloned());

    let active_stat_data = resolve_branch_stat_data(context_turns, card);
    let mut all_lorebook_entries: Vec<LorebookEntry> = Vec::new();
    let mut all_lorebook_book_names: Vec<String> = Vec::new();
    for entry in &card.lorebook {
        all_lorebook_entries.push(entry.clone());
        all_lorebook_book_names.push(card.name.clone());
    }
    for wb in worldbooks {
        for entry in &wb.entries {
            all_lorebook_entries.push(entry.clone());
            all_lorebook_book_names.push(wb.name.clone());
        }
    }

    let cbs_ctx = CbsContext {
        char_name: &card.name,
        user_name: &persona.name,
        session_id: &session.id,
        turn_index: context_turns.len(),
    };
    let mut cbs_state = CbsRuntimeState {
        local_vars,
        global_vars,
        last_user_message,
        last_char_message,
        stat_data: active_stat_data.as_ref(),
        generation_type,
        model_name: session
            .model_override
            .as_deref()
            .filter(|s| !s.trim().is_empty())
            .unwrap_or(&config.reason_primary.model),
    };

    assemble_theater_prompt(
        PromptAssemblyInput {
            preset,
            card,
            history: &history_pairs,
            current_user_text: user_text,
            lore_hits: &final_lore_hits,
            companion_facts: &companion_facts,
            stage_state_note: &stage_state_note,
            voice_lang,
            regex_scripts: &merged_regex,
            user_persona_name: &persona.name,
            user_persona_description: &persona.description,
            story_summary: &effective_story_summary,
            author_note: &session.author_note,
            author_note_depth: session.author_note_depth,
            author_note_role: session.author_note_role,
            prune_old_status_blocks: should_prune_old_status_blocks(
                preset,
                card,
                session.compaction.prune_old_status_blocks,
            ),
            keep_recent_status_turns: session.compaction.keep_recent_status_turns,
            hidden_archived_turns: hidden_node_ids.len(),
            history_window_anchor_node_id: history_window_anchor,
            sink_green_light_to_tail: !preset.builtin,
            stat_data: active_stat_data.as_ref(),
            all_lorebook_entries: &all_lorebook_entries,
            all_lorebook_book_names: &all_lorebook_book_names,
            guided_instruction,
            memory_tables: branch_memory_tables,
            memory_table_enabled: session.memory_table_enabled,
            memory_table_auto_extract: session.memory_table_enabled
                && session.effective_memory_table_mode() == TheaterMemoryTableUpdateMode::Inline,
            recalled_memories: &recalled_memories,
            inject_typography_guide: preset.builtin && inject_typography_guide,
        },
        &cbs_ctx,
        &mut cbs_state,
    )
}

pub(super) fn resolve_branch_stat_data(context_turns: &[TheaterTurn], card: &CharacterCard) -> Option<Value> {
    if let Some(latest) = context_turns
        .iter()
        .rev()
        .find_map(|t| t.stat_data.clone())
    {
        return Some(latest);
    }
    extract_init_stat_data(&card.lorebook)
}

pub(super) fn apply_mvu_update_if_present(
    raw: &str,
    base_stat_data: Option<&Value>,
) -> (String, Option<Value>, usize) {
    if !crate::service::performance::mvu_engine::has_mvu_update_block(raw) {
        return (
            strip_mvu_tags_for_display_and_history(raw),
            base_stat_data.cloned(),
            0,
        );
    }
    let base_val = base_stat_data
        .cloned()
        .unwrap_or_else(|| Value::Object(serde_json::Map::new()));
    let res = extract_and_apply_mvu_updates(raw, &base_val);
    let has_data = res
        .updated_stat_data
        .as_object()
        .map(|m| !m.is_empty())
        .unwrap_or(false);
    let next_val = if has_data {
        Some(res.updated_stat_data)
    } else {
        base_stat_data.cloned()
    };
    (res.cleaned_prose, next_val, res.applied_ops)
}

pub(super) fn is_auto_session_title(title: &str, card_name: &str) -> bool {
    let trimmed = title.trim();
    trimmed == format!("{card_name} · 冒险谭新篇")
        || trimmed.starts_with(&format!("{card_name} · 开场白 "))
}

pub(super) fn infer_session_greeting_index(
    session: &TheaterSession,
    card: Option<&CharacterCard>,
) -> Option<usize> {
    if session.greeting_index.is_some() {
        return session.greeting_index;
    }
    let card = card?;
    if !card.alternate_greetings.iter().any(|g| !g.trim().is_empty()) {
        return None;
    }
    let opening_turn = session.turns.iter().find(|t| t.role == "stage")?;
    let opening_text = opening_turn
        .raw_output
        .as_deref()
        .filter(|s| !s.trim().is_empty())
        .or_else(|| opening_turn.beats.first().map(|b| b.display_text.as_str()))
        .unwrap_or("");
    let norm_opening = normalize_greeting_fingerprint(opening_text);
    if norm_opening.is_empty() {
        return Some(0);
    }

    let mut candidates: Vec<(usize, &str)> = Vec::new();
    candidates.push((0, card.first_mes.as_str()));
    for (idx, alt) in card.alternate_greetings.iter().enumerate() {
        if !alt.trim().is_empty() {
            candidates.push((idx + 1, alt.as_str()));
        }
    }

    let mut best: Option<(usize, usize)> = None;
    for (idx, raw) in candidates {
        let anchors: Vec<String> = raw
            .split("{{")
            .map(|part| {
                let after = part.split_once("}}").map(|(_, rest)| rest).unwrap_or(part);
                normalize_greeting_fingerprint(after)
            })
            .filter(|s| s.chars().count() >= 6)
            .collect();
        let score: usize = anchors
            .iter()
            .take(4)
            .map(|a| {
                let probe: String = a.chars().take(24).collect();
                if norm_opening.contains(&probe) {
                    probe.chars().count()
                } else {
                    0
                }
            })
            .sum();
        if score > 0 && best.map(|(_, bs)| score > bs).unwrap_or(true) {
            best = Some((idx, score));
        }
    }
    best.map(|(idx, _)| idx)
}

pub(super) fn normalize_greeting_fingerprint(raw: &str) -> String {
    let mut out = String::with_capacity(256);
    let mut in_tag = false;
    for ch in raw.chars() {
        if ch == '<' {
            in_tag = true;
            continue;
        }
        if ch == '>' {
            in_tag = false;
            continue;
        }
        if in_tag || ch.is_whitespace() {
            continue;
        }
        out.push(ch);
        if out.chars().count() >= 320 {
            break;
        }
    }
    out
}

pub(super) fn extract_session_opening_preview(session: &TheaterSession) -> Option<String> {
    let opening_turn = session.turns.iter().find(|t| t.role == "stage")?;
    let raw = opening_turn.beats.first()?.display_text.as_str();
    let (no_think, _) = extract_thinking_blocks(raw);
    let cleaned = strip_status_blocks_for_prompt(&no_think);
    let mut plain = String::with_capacity(64);
    let mut in_tag = false;
    let mut prev_ws = false;
    for ch in cleaned.chars() {
        if ch == '<' {
            in_tag = true;
            continue;
        }
        if ch == '>' {
            in_tag = false;
            continue;
        }
        if in_tag || matches!(ch, '*' | '`' | '#' | '~' | '_') {
            continue;
        }
        if ch.is_whitespace() {
            if !plain.is_empty() && !prev_ws {
                plain.push(' ');
                prev_ws = true;
            }
            continue;
        }
        prev_ws = false;
        plain.push(ch);
        if plain.chars().count() >= 30 {
            plain.push('…');
            break;
        }
    }
    let trimmed = plain.trim().to_string();
    if trimmed.is_empty() {
        None
    } else {
        Some(trimmed)
    }
}

pub(super) fn deep_merge_json(base: &mut Value, patch: Value) {
    match (base, patch) {
        (Value::Object(base_map), Value::Object(patch_map)) => {
            for (k, v) in patch_map {
                if let Some(existing) = base_map.get_mut(&k) {
                    deep_merge_json(existing, v);
                } else {
                    base_map.insert(k, v);
                }
            }
        }
        (slot, other) => {
            *slot = other;
        }
    }
}

pub(super) fn parse_theater_output(
    raw: &str,
    default_speaker: &str,
    voice_lang: &str,
) -> (Vec<StageBeat>, Vec<String>) {
    let mut sparks: Vec<String> = Vec::new();
    let mut beat_lines = Vec::new();
    for line in raw.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with("```") {
            continue;
        }
        if let Ok(val) = serde_json::from_str::<Value>(trimmed) {
            if val.get("type").and_then(Value::as_str) == Some("sparks") {
                if let Some(arr) = val.get("actions").and_then(Value::as_array) {
                    sparks = arr
                        .iter()
                        .filter_map(Value::as_str)
                        .map(|s| s.trim().to_string())
                        .filter(|s| !s.is_empty())
                        .take(3)
                        .collect();
                }
                continue;
            }
            if val.get("type").and_then(Value::as_str) == Some("stage_beat") {
                beat_lines.push(trimmed.to_string());
            }
        }
    }

    if !beat_lines.is_empty() {
        let mut parser =
            StageBeatStreamParser::new(StageSurface::Theater, default_speaker, 8, voice_lang);
        let joined = beat_lines.join("\n");
        if parser.push(&joined).is_ok() {
            if let Ok(out) = parser.finish() {
                if !out.beats.is_empty() {
                    return (out.beats, default_sparks(sparks));
                }
            }
        }
    }

    // Graceful fallback if the provider returned plain prose instead of strict NDJSON.
    let fallback_text = raw
        .trim()
        .trim_start_matches("```json")
        .trim_start_matches("```")
        .trim_end_matches("```")
        .trim();
    let fallback_text = if fallback_text.is_empty() {
        "……空气安静了一瞬。".to_string()
    } else {
        fallback_text.chars().take(1000).collect()
    };
    let beat = StageBeat {
        schema_id: STAGE_BEAT_SCHEMA_ID.into(),
        sequence: 1,
        surface: StageSurface::Theater,
        speaker_id: default_speaker.to_string(),
        display_text: fallback_text,
        speech_text: String::new(),
        speech_language: voice_lang.to_string(),
        emotion: "calm".into(),
        motion: "none".into(),
        posture: None,
        pause_after_ms: 280,
        presence_level: PresenceLevel::L3Dialogue,
        camera: Some(crate::domain::stage::CameraCue::FocusSpeaker),
        scene_directive: None,
        final_beat: true,
    };
    (vec![beat], default_sparks(sparks))
}

pub(super) fn default_sparks(sparks: Vec<String>) -> Vec<String> {
    if !sparks.is_empty() {
        return sparks;
    }
    vec![
        "继续追问细节".into(),
        "轻轻回应她的情绪".into(),
        "推进到下一个场景".into(),
    ]
}

pub(super) fn parse_generated_sparks_list(raw: &str) -> Vec<String> {
    let cleaned = strip_direct_narrative_tags_for_stream(raw);
    let trimmed = cleaned.trim();
    if trimmed.is_empty() {
        return Vec::new();
    }
    let unfenced = trimmed
        .trim_start_matches("```json")
        .trim_start_matches("```JSON")
        .trim_start_matches("```")
        .trim_end_matches("```")
        .trim();

    let try_parse_arr = |candidate: &str| -> Option<Vec<String>> {
        let arr = serde_json::from_str::<Vec<String>>(candidate).ok()?;
        let items: Vec<String> = arr
            .into_iter()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .take(4)
            .collect();
        if items.is_empty() { None } else { Some(items) }
    };

    if let Some(items) = try_parse_arr(unfenced) {
        return items;
    }
    if let (Some(start), Some(end)) = (unfenced.find('['), unfenced.rfind(']')) {
        if end > start {
            if let Some(items) = try_parse_arr(&unfenced[start..=end]) {
                return items;
            }
        }
    }

    unfenced
        .lines()
        .map(|l| {
            l.trim()
                .trim_start_matches(['-', '*', '•', '1', '2', '3', '4', '.', '、', ')', ' '])
                .trim_matches('"')
                .trim_end_matches(',')
                .trim()
                .to_string()
        })
        .filter(|s| s.chars().count() >= 4)
        .take(4)
        .collect()
}

/// Stitch an existing truncated page and a continuation delta together seamlessly,
/// deduplicating short leading overlap if the model repeated the last few characters.
pub(super) fn merge_continued_prose(existing: &str, addition: &str) -> String {
    let base = existing.trim_end();
    let add = addition.trim_start_matches(['\r', '\n']);
    if base.is_empty() {
        return add.to_string();
    }
    if add.is_empty() {
        return base.to_string();
    }

    // Check up to 48 trailing chars of `base` for exact prefix overlap with `add`.
    // Use >= 2 chars when the overlap contains non-ASCII (e.g. CJK) and >= 4 for pure ASCII.
    let base_chars: Vec<char> = base.chars().collect();
    let add_chars: Vec<char> = add.chars().collect();
    let max_overlap = base_chars.len().min(add_chars.len()).min(48);
    let mut overlap = 0usize;
    for len in (2..=max_overlap).rev() {
        let slice = &add_chars[..len];
        let min_len = if slice.iter().any(|c| !c.is_ascii()) { 2 } else { 4 };
        if len < min_len {
            continue;
        }
        if base_chars[base_chars.len() - len..] == *slice {
            overlap = len;
            break;
        }
    }
    let tail: String = add_chars[overlap..].iter().collect();
    if tail.is_empty() {
        return base.to_string();
    }
    // Preserve direct mid-sentence continuation without forcing a newline break unless
    // the new chunk itself starts a new paragraph or status/tag block.
    let starts_block = tail.starts_with("[STATUS]")
        || tail.starts_with("<status>")
        || tail.starts_with("<stage")
        || tail.starts_with("<sparks");
    if starts_block && !base.ends_with('\n') {
        format!("{base}\n\n{tail}")
    } else {
        format!("{base}{tail}")
    }
}

pub(super) fn merge_turn_metrics(
    prev: Option<&TheaterTurnMetrics>,
    delta: TheaterTurnMetrics,
) -> TheaterTurnMetrics {
    let Some(p) = prev else {
        return delta;
    };
    let completion_tokens = p.completion_tokens.saturating_add(delta.completion_tokens);
    let total_tokens = delta.prompt_tokens.saturating_add(completion_tokens);
    let estimated_cost_usd = match (p.estimated_cost_usd, delta.estimated_cost_usd) {
        (Some(a), Some(b)) => Some(((a + b) * 1_000_000.0).round() / 1_000_000.0),
        (Some(a), None) => Some(a),
        (None, Some(b)) => Some(b),
        (None, None) => None,
    };
    TheaterTurnMetrics {
        prompt_tokens: delta.prompt_tokens,
        completion_tokens,
        total_tokens,
        cached_tokens: delta.cached_tokens,
        cache_hit_ratio: delta.cache_hit_ratio,
        ttft_ms: delta.ttft_ms,
        total_ms: p.total_ms.saturating_add(delta.total_ms),
        tps: delta.tps,
        estimated_cost_usd,
        usage_estimated: p.usage_estimated && delta.usage_estimated,
        provider: delta.provider,
        model: delta.model,
    }
}


pub(super) fn resolve_inherited_thinking_mode<'a>(
    config: &'a RuntimeConfig,
    effective_provider: &str,
    effective_model: &str,
) -> Option<&'a str> {
    if effective_provider == config.reason_primary.provider
        && effective_model == config.reason_primary.model
    {
        config.reason_primary.effective_thinking_mode()
    } else {
        None
    }
}

pub(super) fn should_fallback_to_non_streaming(err: &AppError) -> bool {
    match err {
        AppError::Unsupported(_) => true,
        AppError::Api(msg) => {
            let lower = msg.to_ascii_lowercase();
            lower.contains("stream")
                && (lower.contains("unsupported")
                    || lower.contains("not supported")
                    || lower.contains("not allowed")
                    || lower.contains("disabled")
                    || lower.contains("501"))
        }
        _ => false,
    }
}

pub(super) fn should_retry_continue_without_prefill(err: &AppError) -> bool {
    match err {
        AppError::Unsupported(_) => true,
        AppError::Api(msg) => {
            let lower = msg.to_ascii_lowercase();
            if lower.contains("[timeout]")
                || lower.contains("[connect]")
                || lower.contains("http 401")
                || lower.contains("http 403")
                || lower.contains("http 429")
            {
                return false;
            }
            lower.contains("http 400")
                || lower.contains("http 422")
                || lower.contains("prefill")
                || lower.contains("last message")
                || lower.contains("must end with")
        }
        _ => false,
    }
}

