//! SillyTavern JSON importers & exporters for Chat Completion Presets and Worldbooks (World Info).

use std::collections::HashMap;

use serde_json::{json, Value};

use crate::domain::memory::semantic::stable_text_hash;
use crate::domain::stage::{
    InjectionPosition, LorebookEntry, LorebookPosition, OutputProtocolMode, PrefillMode,
    PromptBlock, PromptRole, RegexScript, RoleMergeStrategy, SPresetChatSquash,
    SPresetForcedPostProcessing, SPresetOutputPreprocessing, SPresetScriptHook,
    SPresetToolBinding, SamplingParams, TheaterPreset, TheaterSPresetConfig, Worldbook,
};
use crate::service::performance::chara_card::{
    extract_card_regex_scripts, parse_lore_position, parse_lore_role,
};
use crate::{AppError, Result};

const MAX_IMPORT_JSON_BYTES: usize = 16 * 1024 * 1024;

/// Import a SillyTavern Chat Completion Preset JSON (or native Elaina `TheaterPreset` JSON).
pub fn import_sillytavern_preset_json(
    raw_json: &str,
    fallback_name: Option<&str>,
) -> Result<TheaterPreset> {
    if raw_json.len() > MAX_IMPORT_JSON_BYTES {
        return Err(AppError::Parse("预设 JSON 超过 16 MiB 大小限制".into()));
    }
    let root: Value = serde_json::from_str(raw_json)
        .map_err(|e| AppError::Parse(format!("预设 JSON 解析失败: {e}")))?;

    // Fast path: native Elaina TheaterPreset export
    if root.get("outputMode").is_some() && root.get("prompts").and_then(Value::as_array).is_some() {
        if let Ok(mut native) = serde_json::from_value::<TheaterPreset>(root.clone()) {
            if native.id.trim().is_empty() || native.builtin {
                native.id = format!(
                    "preset_{}",
                    &stable_text_hash(&format!("{}|{}", native.name, raw_json.len()))[..10]
                );
                native.builtin = false;
            }
            if native.name.trim().is_empty() {
                native.name = fallback_name.unwrap_or("导入预设").to_string();
            }
            return Ok(native);
        }
    }

    let name = root
        .get("name")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .or_else(|| fallback_name.map(str::trim).filter(|s| !s.is_empty()))
        .unwrap_or("导入的酒馆预设")
        .to_string();

    let temperature = root
        .get("temperature")
        .or_else(|| root.get("temp"))
        .and_then(Value::as_f64)
        .map(|v| v as f32);
    let top_p = root.get("top_p").and_then(Value::as_f64).map(|v| v as f32);
    let top_k = root
        .get("top_k")
        .and_then(Value::as_u64)
        .filter(|&v| v > 0)
        .map(|v| v as u32);
    let frequency_penalty = root
        .get("frequency_penalty")
        .or_else(|| root.get("freq_pen"))
        .and_then(Value::as_f64)
        .map(|v| v as f32);
    let presence_penalty = root
        .get("presence_penalty")
        .or_else(|| root.get("pres_pen"))
        .and_then(Value::as_f64)
        .map(|v| v as f32);
    let repetition_penalty = root
        .get("repetition_penalty")
        .or_else(|| root.get("rep_pen"))
        .and_then(Value::as_f64)
        .filter(|v| v.is_finite() && *v > 0.0);
    let min_p = root
        .get("min_p")
        .and_then(Value::as_f64)
        .filter(|v| v.is_finite() && *v > 0.0 && *v <= 1.0);
    let max_tokens = root
        .get("openai_max_tokens")
        .or_else(|| root.get("max_tokens"))
        .or_else(|| root.get("max_response_tokens"))
        .and_then(Value::as_u64)
        .filter(|&v| v > 0)
        .map(|v| v as u32);
    let context_budget_chars = root
        .get("openai_max_context")
        .or_else(|| root.get("max_context"))
        .and_then(Value::as_u64)
        .map(|tok| ((tok as usize).saturating_mul(3)).clamp(4_000, 3_000_000))
        .unwrap_or(384_000);

    let assistant_prefill = root
        .get("assistant_prefill")
        .or_else(|| root.get("continue_prefill"))
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
    let prefill_mode = if assistant_prefill.trim().is_empty() {
        PrefillMode::Disabled
    } else {
        PrefillMode::AssistantMessage
    };

    let role_merge = match root
        .get("prompt_post_processing")
        .and_then(Value::as_str)
        .map(|s| s.trim().to_ascii_lowercase())
        .as_deref()
    {
        Some("strict" | "strict-tools") => RoleMergeStrategy::StrictAlternating,
        Some("semi" | "semi-tools" | "merge" | "merge-tools") => RoleMergeStrategy::MergeConsecutive,
        Some("single" | "single-tools") => RoleMergeStrategy::SingleUser,
        Some("none") => RoleMergeStrategy::Native,
        _ => {
            if root
                .get("squash_system_messages")
                .and_then(Value::as_bool)
                .unwrap_or(false)
            {
                RoleMergeStrategy::StrictAlternating
            } else {
                RoleMergeStrategy::Native
            }
        }
    };

    // Parse SillyTavern `prompts` + `prompt_order` (character_id 100001 is ST global default order)
    let mut prompt_map: HashMap<String, PromptBlock> = HashMap::new();
    let mut raw_list: Vec<PromptBlock> = Vec::new();
    if let Some(arr) = root.get("prompts").and_then(Value::as_array) {
        for (idx, item) in arr.iter().enumerate() {
            let Some(block) = parse_st_prompt_block(item, idx) else {
                continue;
            };
            prompt_map.insert(block.identifier.clone(), block.clone());
            raw_list.push(block);
        }
    }

    let mut ordered_prompts: Vec<PromptBlock> = Vec::new();
    let mut seen_ids = std::collections::HashSet::new();
    let order_entries_opt = select_st_prompt_order(&root);
    let has_prompt_order = order_entries_opt.is_some();
    if let Some(order_entries) = order_entries_opt {
        for entry in order_entries {
            let Some(ident) = entry.get("identifier").and_then(Value::as_str) else {
                continue;
            };
            let normalized = normalize_st_identifier(ident);
            if let Some(mut blk) = prompt_map
                .get(&normalized)
                .or_else(|| prompt_map.get(ident))
                .cloned()
            {
                if let Some(enabled) = entry.get("enabled").and_then(Value::as_bool) {
                    blk.enabled = enabled;
                }
                if seen_ids.insert(blk.identifier.clone()) {
                    ordered_prompts.push(blk);
                }
            }
        }
    }
    for mut blk in raw_list {
        if seen_ids.insert(blk.identifier.clone()) {
            // SillyTavern `prompt_order` is authoritative for enabled status: any orphaned
            // prompt absent from `prompt_order` MUST stay disabled so it never leaks after
            // a tail assistant prefill or corrupts the preset structure.
            if has_prompt_order {
                blk.enabled = false;
            }
            ordered_prompts.push(blk);
        }
    }
    // Fallback: if preset JSON had flat `system_prompt` / `jailbreak_prompt` fields instead of `prompts[]`
    if ordered_prompts.is_empty() {
        let mut fallback = crate::domain::stage::default_direct_narrative_preset();
        if let Some(main_txt) = root
            .get("main_prompt")
            .or_else(|| root.get("system_prompt"))
            .and_then(Value::as_str)
            .filter(|s| !s.trim().is_empty())
        {
            if let Some(main_blk) = fallback.prompts.iter_mut().find(|p| p.identifier == "main") {
                main_blk.content = main_txt.to_string();
            }
        }
        if let Some(tail_txt) = root
            .get("jailbreak_prompt")
            .or_else(|| root.get("post_history_instructions"))
            .and_then(Value::as_str)
            .filter(|s| !s.trim().is_empty())
        {
            if let Some(tail_blk) = fallback
                .prompts
                .iter_mut()
                .find(|p| p.identifier == "custom_tail_guard")
            {
                tail_blk.content = tail_txt.to_string();
                tail_blk.enabled = true;
            }
        }
        ordered_prompts = fallback.prompts;
    }

    // Ensure chatHistory marker exists so history is never silently lost.
    if !ordered_prompts.iter().any(|p| p.identifier == "chatHistory") {
        ordered_prompts.push(PromptBlock {
            id: "blk_history".into(),
            name: "历史对话记录 (Chat History)".into(),
            identifier: "chatHistory".into(),
            role: PromptRole::System,
            content: String::new(),
            enabled: true,
            marker: true,
            injection_position: InjectionPosition::Relative,
            injection_depth: 0,
            injection_order: 80,
        });
    }

    let regex_scripts = extract_card_regex_scripts(&root);
    let spreset = extract_spreset_config(&root);
    let tavern_helper_scripts =
        crate::domain::stage::extract_tavern_helper_scripts(root.get("extensions"));
    let spreset_enabled = spreset.is_some();
    let id = format!(
        "preset_{}",
        &stable_text_hash(&format!("{name}|{}", ordered_prompts.len()))[..10]
    );

    Ok(TheaterPreset {
        id,
        name,
        description: if spreset.is_some() {
            "从 SillyTavern 预设 JSON 导入（含 SPreset 扩展管线）".to_string()
        } else {
            "从 SillyTavern 预设 JSON 导入".to_string()
        },
        builtin: false,
        output_mode: OutputProtocolMode::DirectNarrative,
        role_merge,
        prefill_mode,
        assistant_prefill,
        sampling: SamplingParams {
            temperature,
            top_p,
            top_k,
            frequency_penalty,
            presence_penalty,
            repetition_penalty,
            min_p,
            max_tokens,
            context_budget_chars,
            stop: Vec::new(),
            thinking_mode: None,
            include_stream_usage: None,
        },
        lorebook_max_entries: 32,
        lorebook_max_chars: 24_000,
        lorebook_semantic_threshold: 0.42,
        lorebook_recursive_depth: 2,
        lorebook_scan_depth: 4,
        prompts: ordered_prompts,
        regex_scripts,
        tavern_helper_scripts,
        spreset,
        spreset_enabled,
        updated_at: chrono::Utc::now().to_rfc3339(),
    })
}

fn extract_spreset_config(root: &Value) -> Option<TheaterSPresetConfig> {
    let sp = root.get("extensions")?.get("SPreset")?.as_object()?;
    let chat_squash = sp
        .get("ChatSquash")
        .and_then(Value::as_object)
        .map(|cs| SPresetChatSquash {
            enabled: cs.get("enabled").and_then(Value::as_bool).unwrap_or(false),
            role: cs
                .get("role")
                .and_then(Value::as_str)
                .unwrap_or("system")
                .to_string(),
            user_prefix: cs
                .get("user_prefix")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string(),
            user_suffix: cs
                .get("user_suffix")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string(),
            char_prefix: cs
                .get("char_prefix")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string(),
            char_suffix: cs
                .get("char_suffix")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string(),
            enable_stop_string: cs
                .get("enable_stop_string")
                .and_then(Value::as_bool)
                .unwrap_or(false),
            stop_string: cs
                .get("stop_string")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string(),
            enable_squashed_separator: cs
                .get("enable_squashed_separator")
                .and_then(Value::as_bool)
                .unwrap_or(false),
            squashed_separator_string: cs
                .get("squashed_separator_string")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string(),
        })
        .unwrap_or_default();

    let mut tool_bindings = std::collections::BTreeMap::new();
    if let Some(tb_map) = sp.get("ToolBindings").and_then(Value::as_object) {
        for (slot_id, item) in tb_map {
            let Some(obj) = item.as_object() else {
                continue;
            };
            let form = obj.get("form").and_then(Value::as_object);
            let name = obj
                .get("resolvedName")
                .and_then(Value::as_str)
                .or_else(|| form.and_then(|f| f.get("name").and_then(Value::as_str)))
                .unwrap_or("")
                .trim()
                .to_string();
            let description = form
                .and_then(|f| f.get("description").and_then(Value::as_str))
                .unwrap_or("")
                .to_string();
            let parameters = form.and_then(|f| f.get("parameters")).cloned();
            let code = obj
                .get("code")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string();
            let enabled = obj.get("enabled").and_then(Value::as_bool).unwrap_or(false);
            let stealth = form
                .and_then(|f| f.get("stealth").and_then(Value::as_bool))
                .unwrap_or(false);
            if !name.is_empty() || !code.trim().is_empty() {
                tool_bindings.insert(
                    slot_id.clone(),
                    SPresetToolBinding {
                        enabled,
                        name,
                        description,
                        parameters,
                        code,
                        stealth,
                    },
                );
            }
        }
    }

    let final_request_processing = sp
        .get("FinalRequestProcessing")
        .and_then(Value::as_object)
        .map(|frp| SPresetScriptHook {
            enabled: frp.get("enabled").and_then(Value::as_bool).unwrap_or(false),
            script: frp
                .get("script")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string(),
        })
        .unwrap_or_default();

    let output_preprocessing = sp
        .get("OutputPreprocessing")
        .and_then(Value::as_object)
        .map(|op| {
            let tcf = op
                .get("toolCallFormatter")
                .and_then(Value::as_object)
                .map(|f| SPresetScriptHook {
                    enabled: f.get("enabled").and_then(Value::as_bool).unwrap_or(false),
                    script: f
                        .get("script")
                        .and_then(Value::as_str)
                        .unwrap_or("")
                        .to_string(),
                })
                .unwrap_or_default();
            SPresetOutputPreprocessing {
                enabled: op.get("enabled").and_then(Value::as_bool).unwrap_or(false),
                script: op
                    .get("script")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string(),
                consume_tool_calls: op
                    .get("consumeToolCalls")
                    .and_then(Value::as_bool)
                    .unwrap_or(false),
                tool_call_formatter: tcf,
            }
        })
        .unwrap_or_default();

    let forced_post_processing = sp
        .get("ForcedPostProcessing")
        .and_then(Value::as_object)
        .map(|fp| SPresetForcedPostProcessing {
            enabled: fp.get("enabled").and_then(Value::as_bool).unwrap_or(false),
            mode: fp
                .get("mode")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string(),
        })
        .unwrap_or_default();

    let cfg = TheaterSPresetConfig {
        chat_squash,
        tool_bindings,
        final_request_processing,
        output_preprocessing,
        forced_post_processing,
    };
    cfg.has_any_feature().then_some(cfg)
}

fn select_st_prompt_order(root: &Value) -> Option<&Vec<Value>> {
    let arr = root.get("prompt_order")?.as_array()?;
    // Prefer global character_id 100001, else take the last entry with an `order` array.
    let preferred = arr.iter().find(|entry| {
        entry
            .get("character_id")
            .and_then(Value::as_i64)
            .is_some_and(|cid| cid == 100001)
    });
    let chosen = preferred.or_else(|| arr.last())?;
    chosen.get("order")?.as_array()
}

fn parse_st_prompt_block(item: &Value, idx: usize) -> Option<PromptBlock> {
    let raw_ident = item
        .get("identifier")
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim();
    let identifier = if raw_ident.is_empty() {
        format!("custom_{idx}")
    } else {
        normalize_st_identifier(raw_ident)
    };
    let name = item
        .get("name")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(&identifier)
        .to_string();
    let role = match item
        .get("role")
        .and_then(Value::as_str)
        .unwrap_or("system")
        .trim()
        .to_ascii_lowercase()
        .as_str()
    {
        "user" => PromptRole::User,
        "assistant" => PromptRole::Assistant,
        _ => PromptRole::System,
    };
    let content = item
        .get("content")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
    let marker = item
        .get("marker")
        .and_then(Value::as_bool)
        .unwrap_or_else(|| is_builtin_marker(&identifier));
    let enabled = item
        .get("enabled")
        .and_then(Value::as_bool)
        .unwrap_or(true);
    let injection_position = match item.get("injection_position") {
        Some(Value::Number(n)) if n.as_u64() == Some(1) => InjectionPosition::InChat,
        Some(Value::String(s))
            if matches!(s.trim().to_ascii_lowercase().as_str(), "in_chat" | "1") =>
        {
            InjectionPosition::InChat
        }
        _ => InjectionPosition::Relative,
    };
    let injection_depth = item
        .get("injection_depth")
        .and_then(Value::as_u64)
        .unwrap_or(4) as usize;
    let injection_order = item
        .get("injection_order")
        .and_then(Value::as_i64)
        .unwrap_or(100) as i32;

    Some(PromptBlock {
        id: format!("blk_{}_{idx}", sanitize_slug(&identifier)),
        name,
        identifier,
        role,
        content,
        enabled,
        marker,
        injection_position,
        injection_depth,
        injection_order,
    })
}

fn normalize_st_identifier(raw: &str) -> String {
    match raw.trim() {
        "worldInfoBefore" | "world_info_before" => "worldInfoBefore".to_string(),
        "worldInfoAfter" | "world_info_after" => "worldInfoAfter".to_string(),
        "charDescription" | "char_description" => "charDescription".to_string(),
        "charPersonality" | "char_personality" => "charPersonality".to_string(),
        "scenario" => "scenario".to_string(),
        "dialogueExamples" | "mesExamples" | "mes_example" => "dialogueExamples".to_string(),
        "chatHistory" | "chat_history" => "chatHistory".to_string(),
        "jailbreak" => "jailbreak".to_string(),
        "postHistory" | "post_history_instructions" => "postHistory".to_string(),
        "personaDescription" | "persona_description" => "personaDescription".to_string(),
        other => other.to_string(),
    }
}

fn is_builtin_marker(ident: &str) -> bool {
    matches!(
        ident,
        "worldInfoBefore"
            | "worldInfoAfter"
            | "charDescription"
            | "charPersonality"
            | "scenario"
            | "dialogueExamples"
            | "chatHistory"
            | "personaDescription"
    )
}

#[derive(Debug, Clone)]
pub struct ImportedWorldbookBundle {
    pub worldbooks: Vec<Worldbook>,
    pub regex_scripts: Vec<RegexScript>,
}

/// Import either a standard SillyTavern World Info JSON or a Chinese community GVU composite bundle
/// (`{ "gvu包", "名称", "世界书": [...], "正则": [...] }`).
pub fn import_worldbook_or_gvu_bundle_json(
    raw_json: &str,
    fallback_name: Option<&str>,
) -> Result<ImportedWorldbookBundle> {
    if raw_json.len() > MAX_IMPORT_JSON_BYTES {
        return Err(AppError::Parse("世界书 JSON 超过 16 MiB 大小限制".into()));
    }
    let root: Value = serde_json::from_str(raw_json)
        .map_err(|e| AppError::Parse(format!("世界书 JSON 解析失败: {e}")))?;

    // Detect GVU composite bundle: `{ "gvu包": ..., "世界书": [...], "正则": [...] }`
    if root.get("gvu包").is_some()
        || (root.get("entries").is_none()
            && root.get("世界书").and_then(Value::as_array).is_some())
    {
        let bundle_name = root
            .get("名称")
            .or_else(|| root.get("name"))
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .or_else(|| fallback_name.map(str::trim).filter(|s| !s.is_empty()))
            .unwrap_or("GVU 世界书包");

        let mut worldbooks = Vec::new();
        let mut raw_regex_items: Vec<Value> = Vec::new();

        if let Some(wb_arr) = root.get("世界书").and_then(Value::as_array) {
            for (idx, item) in wb_arr.iter().enumerate() {
                let item_name = item
                    .get("名称")
                    .or_else(|| item.get("name"))
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(ToOwned::to_owned)
                    .unwrap_or_else(|| {
                        if wb_arr.len() == 1 {
                            bundle_name.to_string()
                        } else {
                            format!("{bundle_name} #{}", idx + 1)
                        }
                    });
                let content_val = item.get("内容").unwrap_or(item);
                if let Ok(mut wb) = parse_sillytavern_worldbook_value(content_val, Some(&item_name))
                {
                    wb.enabled_globally = false;
                    worldbooks.push(wb);
                }
                if let Some(rx_arr) = item.get("正则").and_then(Value::as_array) {
                    raw_regex_items.extend(rx_arr.iter().cloned());
                }
            }
        }
        if let Some(rx_arr) = root.get("正则").and_then(Value::as_array) {
            raw_regex_items.extend(rx_arr.iter().cloned());
        }

        if worldbooks.is_empty() {
            return Err(AppError::Parse("GVU 复合包内未找到有效的世界书 entries 数据".into()));
        }

        let synthetic = json!({ "extensions": { "regex_scripts": raw_regex_items } });
        let mut seen_rx = std::collections::HashSet::new();
        let mut regex_scripts = Vec::new();
        for mut rx in extract_card_regex_scripts(&synthetic) {
            if !seen_rx.insert(rx.id.clone()) {
                continue;
            }
            // Keep bundled regex scripts opt-in by default so they do not interfere with unrelated chapters.
            rx.enabled = false;
            if !rx.name.starts_with("[GVU] ") {
                rx.name = format!("[GVU] {}", rx.name);
            }
            regex_scripts.push(rx);
        }

        return Ok(ImportedWorldbookBundle {
            worldbooks,
            regex_scripts,
        });
    }

    let wb = parse_sillytavern_worldbook_value(&root, fallback_name)?;
    Ok(ImportedWorldbookBundle {
        worldbooks: vec![wb],
        regex_scripts: Vec::new(),
    })
}

/// Import a SillyTavern World Info JSON (object-map `entries: {"0": {...}}` or array `entries: [...]`),
/// native Elaina `Worldbook` JSON, or GVU composite bundle.
pub fn import_sillytavern_worldbook_json(
    raw_json: &str,
    fallback_name: Option<&str>,
) -> Result<Worldbook> {
    let bundle = import_worldbook_or_gvu_bundle_json(raw_json, fallback_name)?;
    bundle
        .worldbooks
        .into_iter()
        .next()
        .ok_or_else(|| AppError::Parse("世界书 JSON 缺少 entries 字段".into()))
}

fn parse_sillytavern_worldbook_value(
    root: &Value,
    fallback_name: Option<&str>,
) -> Result<Worldbook> {
    if root.get("enabledGlobally").is_some() && root.get("entries").and_then(Value::as_array).is_some() {
        if let Ok(mut native) = serde_json::from_value::<Worldbook>(root.clone()) {
            if native.id.trim().is_empty() {
                native.id = format!(
                    "wb_{}",
                    &stable_text_hash(&format!("{}|{}", native.name, native.entries.len()))[..10]
                );
            }
            return Ok(native);
        }
    }

    let name = root
        .get("name")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .or_else(|| fallback_name.map(str::trim).filter(|s| !s.is_empty()))
        .unwrap_or("导入的世界书")
        .to_string();
    let description = root
        .get("description")
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim()
        .to_string();

    let entries_val = root
        .get("entries")
        .or_else(|| root.get("character_book").and_then(|b| b.get("entries")))
        .ok_or_else(|| AppError::Parse("世界书 JSON 缺少 entries 字段".into()))?;

    let raw_items: Vec<&Value> = match entries_val {
        Value::Array(arr) => arr.iter().collect(),
        Value::Object(map) => {
            let mut pairs: Vec<(&String, &Value)> = map.iter().collect();
            pairs.sort_by(|(a, _), (b, _)| {
                match (a.parse::<u64>(), b.parse::<u64>()) {
                    (Ok(na), Ok(nb)) => na.cmp(&nb),
                    _ => a.cmp(b),
                }
            });
            pairs.into_iter().map(|(_, v)| v).collect()
        }
        _ => return Err(AppError::Parse("世界书 entries 字段格式无效".into())),
    };

    let entries: Vec<LorebookEntry> = raw_items
        .into_iter()
        .enumerate()
        .filter_map(|(idx, item)| {
            let content = item
                .get("content")
                .and_then(Value::as_str)
                .unwrap_or("")
                .trim()
                .to_string();
            if content.is_empty() {
                return None;
            }
            let id = item
                .get("uid")
                .or_else(|| item.get("id"))
                .map(|v| match v {
                    Value::String(s) if !s.trim().is_empty() => s.trim().to_string(),
                    Value::Number(n) => format!("wb_entry_{n}"),
                    _ => format!("wb_entry_{idx}"),
                })
                .unwrap_or_else(|| format!("wb_entry_{idx}"));
            let entry_name = item
                .get("comment")
                .or_else(|| item.get("name"))
                .and_then(Value::as_str)
                .unwrap_or("")
                .trim()
                .to_string();
            let keys = parse_string_list(item.get("key").or_else(|| item.get("keys")));
            let secondary_keys =
                parse_string_list(item.get("keysecondary").or_else(|| item.get("secondary_keys")));
            let priority = item
                .get("priority")
                .and_then(Value::as_i64)
                .unwrap_or(10) as i32;
            let order = item
                .get("order")
                .or_else(|| item.get("insertion_order"))
                .and_then(Value::as_i64)
                .unwrap_or(100) as i32;
            let position = parse_lore_position(item);
            let depth = item
                .get("extensions")
                .and_then(|e| e.get("depth"))
                .filter(|v| !v.is_null())
                .or_else(|| item.get("depth").filter(|v| !v.is_null()))
                .and_then(Value::as_u64)
                .unwrap_or(4) as usize;
            let role = parse_lore_role(item);
            let enabled = item
                .get("disable")
                .and_then(Value::as_bool)
                .map(|d| !d)
                .or_else(|| item.get("enabled").and_then(Value::as_bool))
                .unwrap_or(true);
            let constant = item.get("constant").and_then(Value::as_bool).unwrap_or(false);
            let selective = item.get("selective").and_then(Value::as_bool).unwrap_or(false);
            let use_regex = item
                .get("use_regex")
                .or_else(|| item.get("useRegex"))
                .and_then(Value::as_bool)
                .unwrap_or(false);
            let prevent_recursion = item
                .get("preventRecursion")
                .or_else(|| item.get("prevent_recursion"))
                .and_then(Value::as_bool)
                .unwrap_or(false);
            let exclude_recursion = item
                .get("excludeRecursion")
                .or_else(|| item.get("exclude_recursion"))
                .and_then(Value::as_bool)
                .unwrap_or(false);
            let selective_logic =
                crate::service::performance::chara_card::parse_lore_selective_logic(item);
            let sticky =
                crate::service::performance::chara_card::parse_opt_usize_positive(item.get("sticky"));
            let cooldown = crate::service::performance::chara_card::parse_opt_usize_positive(
                item.get("cooldown"),
            );
            let delay =
                crate::service::performance::chara_card::parse_opt_usize_positive(item.get("delay"));
            let use_probability = item
                .get("useProbability")
                .or_else(|| item.get("use_probability"))
                .and_then(Value::as_bool)
                .unwrap_or(false);
            let probability = item
                .get("probability")
                .and_then(Value::as_u64)
                .map(|v| v.min(100) as u8)
                .unwrap_or(100);
            let group = item
                .get("group")
                .and_then(Value::as_str)
                .unwrap_or("")
                .trim()
                .to_string();
            let group_weight = item
                .get("groupWeight")
                .or_else(|| item.get("group_weight"))
                .and_then(Value::as_u64)
                .map(|v| v.min(u32::MAX as u64) as u32)
                .unwrap_or(100);
            let case_sensitive = item
                .get("caseSensitive")
                .or_else(|| item.get("case_sensitive"))
                .and_then(Value::as_bool)
                .unwrap_or(false);
            let match_whole_words = item
                .get("matchWholeWords")
                .or_else(|| item.get("match_whole_words"))
                .and_then(Value::as_bool)
                .unwrap_or(false);
            let scan_depth = item
                .get("scanDepth")
                .or_else(|| item.get("scan_depth"))
                .and_then(Value::as_u64)
                .filter(|&v| v > 0)
                .map(|v| v as usize);

            Some(LorebookEntry {
                id,
                name: if entry_name.is_empty() {
                    keys.first().cloned().unwrap_or_else(|| format!("词条 #{}", idx + 1))
                } else {
                    entry_name
                },
                keys,
                secondary_keys,
                content,
                priority,
                order,
                position,
                depth,
                role,
                enabled,
                constant,
                selective,
                use_regex,
                recursive: !prevent_recursion,
                prevent_recursion,
                case_sensitive,
                match_whole_words,
                scan_depth,
                selective_logic,
                exclude_recursion,
                sticky,
                cooldown,
                delay,
                use_probability,
                probability,
                group,
                group_weight,
                extensions: item.get("extensions").cloned(),
            })
        })
        .collect();

    let id = format!(
        "wb_{}",
        &stable_text_hash(&format!("{name}|{}", entries.len()))[..10]
    );
    Ok(Worldbook {
        id,
        name,
        description,
        enabled_globally: false,
        use_semantic: false,
        scan_depth: 8,
        max_entries: 32,
        max_chars: 24_000,
        entries,
        updated_at: chrono::Utc::now().to_rfc3339(),
    })
}

/// Export a `Worldbook` into standard SillyTavern World Info JSON format.
pub fn export_sillytavern_worldbook_json(wb: &Worldbook) -> String {
    let mut map = serde_json::Map::new();
    for (idx, entry) in wb.entries.iter().enumerate() {
        let pos_num = match entry.position {
            LorebookPosition::BeforeChar => 0,
            LorebookPosition::AfterChar => 1,
            LorebookPosition::AtDepth => 4,
        };
        let role_num = match entry.role {
            PromptRole::System => 0,
            PromptRole::User => 1,
            PromptRole::Assistant => 2,
        };
        let selective_logic_num = match entry.selective_logic {
            crate::domain::stage::LorebookSelectiveLogic::AndAny => 0,
            crate::domain::stage::LorebookSelectiveLogic::NotAll => 1,
            crate::domain::stage::LorebookSelectiveLogic::NotAny => 2,
            crate::domain::stage::LorebookSelectiveLogic::AndAll => 3,
        };
        map.insert(
            idx.to_string(),
            json!({
                "uid": idx,
                "key": entry.keys,
                "keysecondary": entry.secondary_keys,
                "comment": entry.name,
                "content": entry.content,
                "constant": entry.constant,
                "selective": entry.selective,
                "selectiveLogic": selective_logic_num,
                "order": entry.order,
                "priority": entry.priority,
                "position": pos_num,
                "depth": entry.depth,
                "role": role_num,
                "disable": !entry.enabled,
                "preventRecursion": entry.prevent_recursion,
                "excludeRecursion": entry.exclude_recursion,
                "caseSensitive": entry.case_sensitive,
                "matchWholeWords": entry.match_whole_words,
                "scanDepth": entry.scan_depth,
                "sticky": entry.sticky,
                "cooldown": entry.cooldown,
                "delay": entry.delay,
                "useProbability": entry.use_probability,
                "probability": entry.probability,
                "group": entry.group,
                "groupWeight": entry.group_weight,
            }),
        );
    }
    let doc = json!({
        "name": wb.name,
        "description": wb.description,
        "entries": map,
    });
    serde_json::to_string_pretty(&doc).unwrap_or_else(|_| "{}".into())
}

fn parse_string_list(val: Option<&Value>) -> Vec<String> {
    match val {
        Some(Value::Array(arr)) => arr
            .iter()
            .filter_map(Value::as_str)
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .collect(),
        Some(Value::String(s)) => s
            .split(',')
            .map(|part| part.trim().to_string())
            .filter(|part| !part.is_empty())
            .collect(),
        _ => Vec::new(),
    }
}

fn sanitize_slug(s: &str) -> String {
    let slug: String = s
        .to_lowercase()
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
        .take(24)
        .collect();
    let trimmed = slug.trim_matches('_');
    if trimmed.is_empty() {
        "item".into()
    } else {
        trimmed.into()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn imports_sillytavern_preset_and_worldbook_json() {
        let preset_json = r#"{
            "name": "Storyteller V3",
            "temperature": 1.05,
            "top_p": 0.92,
            "openai_max_tokens": 2048,
            "assistant_prefill": "（夜风微凉）",
            "prompts": [
                {"identifier": "main", "name": "Main", "role": "system", "content": "Write vividly for {{char}}."},
                {"identifier": "worldInfoBefore", "name": "WI Before", "marker": true},
                {"identifier": "charDescription", "name": "Desc", "marker": true},
                {"identifier": "chatHistory", "name": "History", "marker": true},
                {"identifier": "tail_style", "name": "Style @D0", "role": "system", "content": "Keep status block.", "injection_position": 1, "injection_depth": 0}
            ],
            "prompt_order": [{
                "character_id": 100001,
                "order": [
                    {"identifier": "main", "enabled": true},
                    {"identifier": "worldInfoBefore", "enabled": true},
                    {"identifier": "charDescription", "enabled": true},
                    {"identifier": "chatHistory", "enabled": true},
                    {"identifier": "tail_style", "enabled": true}
                ]
            }]
        }"#;
        let preset = import_sillytavern_preset_json(preset_json, None).expect("preset import");
        assert_eq!(preset.name, "Storyteller V3");
        assert_eq!(preset.sampling.max_tokens, Some(2048));
        assert_eq!(preset.prefill_mode, PrefillMode::AssistantMessage);
        assert_eq!(preset.prompts.len(), 5);
        assert_eq!(preset.prompts[4].injection_position, InjectionPosition::InChat);

        let wb_json = r#"{
            "name": "Academy Lore",
            "entries": {
                "0": {
                    "uid": 0,
                    "key": ["心理社", "活动室"],
                    "comment": "心理社活动室",
                    "content": "位于旧教学楼三层东侧。",
                    "position": 4,
                    "depth": 2,
                    "role": 0,
                    "order": 120,
                    "disable": false
                }
            }
        }"#;
        let wb = import_sillytavern_worldbook_json(wb_json, None).expect("worldbook import");
        assert_eq!(wb.name, "Academy Lore");
        assert_eq!(wb.entries.len(), 1);
        assert_eq!(wb.entries[0].position, LorebookPosition::AtDepth);
        assert_eq!(wb.entries[0].depth, 2);

        let exported = export_sillytavern_worldbook_json(&wb);
        let reimported = import_sillytavern_worldbook_json(&exported, None).expect("roundtrip");
        assert_eq!(reimported.entries[0].content, "位于旧教学楼三层东侧。");
    }

    #[test]
    fn unlisted_prompts_stay_disabled_and_default_role_merge_is_native() {
        let preset_json = r#"{
            "name": "Jailbreak Fidelity Test",
            "prompts": [
                {"identifier": "main", "name": "Main", "role": "system", "content": "System main."},
                {"identifier": "chatHistory", "name": "History", "marker": true},
                {"identifier": "tail_jb", "name": "Tail Assistant JB", "role": "assistant", "content": "Acknowledged."},
                {"identifier": "orphan_node", "name": "Orphan Backup Node", "role": "system", "content": "Should stay disabled"}
            ],
            "prompt_order": [{
                "character_id": 100001,
                "order": [
                    {"identifier": "main", "enabled": true},
                    {"identifier": "chatHistory", "enabled": true},
                    {"identifier": "tail_jb", "enabled": true}
                ]
            }]
        }"#;
        let preset = import_sillytavern_preset_json(preset_json, None).expect("preset import");
        assert_eq!(preset.role_merge, RoleMergeStrategy::Native);
        let tail_jb = preset.prompts.iter().find(|p| p.identifier == "tail_jb").unwrap();
        assert!(tail_jb.enabled);
        let orphan = preset.prompts.iter().find(|p| p.identifier == "orphan_node").unwrap();
        assert!(!orphan.enabled, "Unlisted prompt_order orphan must remain disabled");
    }

    #[test]
    fn keeps_jailbreak_and_post_history_instructions_as_distinct_slots() {
        let preset_json = r#"{
            "name": "Dual Tail Slot Preset",
            "prompts": [
                {"identifier": "main", "name": "Main", "role": "system", "content": "Main prompt"},
                {"identifier": "chatHistory", "name": "History", "marker": true},
                {"identifier": "post_history_instructions", "name": "Card UPHI", "marker": true},
                {"identifier": "jailbreak", "name": "Preset Jailbreak", "role": "system", "content": "JB_PAYLOAD"}
            ],
            "prompt_order": [{
                "character_id": 100001,
                "order": [
                    {"identifier": "main", "enabled": true},
                    {"identifier": "chatHistory", "enabled": true},
                    {"identifier": "post_history_instructions", "enabled": true},
                    {"identifier": "jailbreak", "enabled": true}
                ]
            }]
        }"#;
        let preset = import_sillytavern_preset_json(preset_json, None).expect("preset import");
        assert_eq!(preset.sampling.context_budget_chars, 384_000);
        assert!(preset.prompts.iter().any(|p| p.identifier == "postHistory" && p.enabled));
        assert!(preset
            .prompts
            .iter()
            .any(|p| p.identifier == "jailbreak" && p.enabled && p.content == "JB_PAYLOAD"));
    }

    #[test]
    fn imports_gvu_composite_worldbook_and_regex_bundle() {
        let gvu_json = r#"{
            "gvu包": 1,
            "名称": "星辉学院设定包",
            "版本": "v1",
            "世界书": [{
                "名称": "星辉学院扩展词典",
                "内容": {
                    "entries": {
                        "0": {
                            "uid": 0,
                            "key": ["天文台", "星象仪"],
                            "comment": "旧钟楼天文台",
                            "content": "位于学院西塔顶层，深夜常有微光。",
                            "constant": true,
                            "disable": false
                        }
                    }
                }
            }],
            "正则": [{
                "id": "gvu_rx_1",
                "scriptName": "清理星尘标记",
                "findRegex": "/\\[STAR\\]/g",
                "replaceString": "✦",
                "placement": [2],
                "disabled": false,
                "markdownOnly": true,
                "promptOnly": false
            }]
        }"#;
        let bundle = import_worldbook_or_gvu_bundle_json(gvu_json, None).expect("gvu bundle import");
        assert_eq!(bundle.worldbooks.len(), 1);
        assert_eq!(bundle.worldbooks[0].name, "星辉学院扩展词典");
        assert_eq!(bundle.worldbooks[0].entries.len(), 1);
        assert!(!bundle.worldbooks[0].enabled_globally);
        assert_eq!(bundle.regex_scripts.len(), 1);
        assert!(!bundle.regex_scripts[0].enabled);
        assert!(bundle.regex_scripts[0].name.starts_with("[GVU] "));
    }

    #[test]
    fn imports_large_context_cap_rep_pen_min_p_and_deterministic_worldbook_default() {
        let preset_json = r#"{
            "name": "LongContext Relay Preset",
            "openai_max_context": 1000000,
            "rep_pen": 1.12,
            "min_p": 0.05,
            "prompts": [
                {"identifier": "main", "name": "Main", "role": "system", "content": "Main."},
                {"identifier": "chatHistory", "name": "History", "marker": true}
            ]
        }"#;
        let preset = import_sillytavern_preset_json(preset_json, None).expect("preset import");
        assert_eq!(preset.sampling.context_budget_chars, 3_000_000);
        assert_eq!(preset.sampling.repetition_penalty, Some(1.12));
        assert_eq!(preset.sampling.min_p, Some(0.05));

        let preset_zero_json = r#"{
            "name": "Zero Sampling Preset",
            "openai_max_context": 2000000,
            "repetition_penalty": 0.0,
            "min_p": 0.0,
            "prompts": [
                {"identifier": "chatHistory", "name": "History", "marker": true}
            ]
        }"#;
        let preset_zero =
            import_sillytavern_preset_json(preset_zero_json, None).expect("zero preset import");
        assert_eq!(preset_zero.sampling.context_budget_chars, 3_000_000);
        assert_eq!(preset_zero.sampling.repetition_penalty, None);
        assert_eq!(preset_zero.sampling.min_p, None);

        let wb_json = r#"{
            "name": "Deterministic Lore",
            "entries": {
                "0": {
                    "uid": 0,
                    "key": ["银月"],
                    "content": "银月之塔耸立在港湾西侧。"
                }
            }
        }"#;
        let wb = import_sillytavern_worldbook_json(wb_json, None).expect("worldbook import");
        assert!(!wb.use_semantic, "imported worldbooks must default use_semantic to false");
    }

    #[test]
    fn parses_worldinfo_reasoning_regex_placements_and_substitute_regex() {
        let preset_json = r#"{
            "name": "Regex Placement Fidelity",
            "prompts": [
                {"identifier": "chatHistory", "name": "History", "marker": true}
            ],
            "extensions": {
                "regex_scripts": [{
                    "id": "rx_ny_1",
                    "scriptName": "Ny-结构越狱",
                    "findRegex": "/{{user}}/g",
                    "replaceString": "旅人",
                    "placement": [1, 2, 5, 6],
                    "substituteRegex": 2,
                    "promptOnly": true,
                    "disabled": false
                }]
            }
        }"#;
        let preset = import_sillytavern_preset_json(preset_json, None).expect("preset import");
        assert_eq!(preset.regex_scripts.len(), 1);
        let rx = &preset.regex_scripts[0];
        assert_eq!(
            rx.placement,
            vec![
                crate::domain::stage::RegexPlacement::UserInput,
                crate::domain::stage::RegexPlacement::AiOutput,
                crate::domain::stage::RegexPlacement::WorldInfo,
                crate::domain::stage::RegexPlacement::Reasoning,
            ]
        );
        assert_eq!(rx.substitute_regex, 2);
    }
}
