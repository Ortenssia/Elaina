//! SillyTavern JSON importers & exporters for Chat Completion Presets and Worldbooks (World Info).

use std::collections::HashMap;
use std::sync::OnceLock;

use regex::Regex;
use serde_json::{json, Value};

use crate::domain::memory::semantic::stable_text_hash;
use crate::domain::stage::{
    InjectionPosition, LorebookEntry, LorebookPosition, OutputProtocolMode, PrefillMode,
    PromptBlock, PromptRole, RegexScript, RoleMergeStrategy, SPresetChatSquash,
    SPresetForcedPostProcessing, SPresetOutputPreprocessing, SPresetScriptHook,
    SPresetToolBinding, SamplingParams, TavernHelperScript, TheaterPreset, TheaterSPresetConfig,
    Worldbook,
};
use crate::service::performance::chara_card::{
    extract_card_regex_scripts, parse_lore_delay_until_recursion, parse_lore_outlet_name,
    parse_lore_position, parse_lore_role, parse_regex_script_value, value_as_f64_lenient,
    value_as_i64_lenient, value_as_u64_lenient, value_as_usize_lenient,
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
            if native.version.trim().is_empty() {
                native.version = extract_preset_version(
                    &native.name,
                    &native.tavern_helper_scripts,
                    Some(&root),
                );
            }
            if native.source_update_url.is_none() {
                native.source_update_url = extract_preset_source_update_url(
                    Some(&root),
                    &native.tavern_helper_scripts,
                    &native.prompts,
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
        .unwrap_or("导入的酒馆预设")
        .to_string();

    let temperature = root
        .get("temperature")
        .or_else(|| root.get("temp"))
        .and_then(value_as_f64_lenient)
        .map(|v| v as f32);
    let top_p = root
        .get("top_p")
        .and_then(value_as_f64_lenient)
        .map(|v| v as f32);
    let top_k = root
        .get("top_k")
        .and_then(value_as_u64_lenient)
        .filter(|&v| v > 0)
        .map(|v| v as u32);
    let frequency_penalty = root
        .get("frequency_penalty")
        .or_else(|| root.get("freq_pen"))
        .and_then(value_as_f64_lenient)
        .map(|v| v as f32);
    let presence_penalty = root
        .get("presence_penalty")
        .or_else(|| root.get("pres_pen"))
        .and_then(value_as_f64_lenient)
        .map(|v| v as f32);
    let repetition_penalty = root
        .get("repetition_penalty")
        .or_else(|| root.get("rep_pen"))
        .and_then(value_as_f64_lenient)
        .filter(|v| v.is_finite() && *v > 0.0);
    let min_p = root
        .get("min_p")
        .and_then(value_as_f64_lenient)
        .filter(|v| v.is_finite() && *v > 0.0 && *v <= 1.0);
    let max_tokens = root
        .get("openai_max_tokens")
        .or_else(|| root.get("max_tokens"))
        .or_else(|| root.get("max_response_tokens"))
        .and_then(value_as_u64_lenient)
        .filter(|&v| v > 0)
        .map(|v| v as u32);
    let reasoning_effort = root
        .get("reasoning_effort")
        .or_else(|| root.get("reasoningEffort"))
        .and_then(Value::as_str)
        .map(|s| s.trim().to_ascii_lowercase())
        .filter(|s| !s.is_empty() && s != "auto" && s != "default");
    let stop = parse_stop_strings(
        root.get("stop")
            .or_else(|| root.get("custom_stopping_strings"))
            .or_else(|| root.get("stopping_strings")),
    );
    let context_budget_tokens = Some(
        root.get("openai_max_context")
            .or_else(|| root.get("max_context"))
            .and_then(value_as_u64_lenient)
            .filter(|&v| v > 0)
            .map(|tok| (tok as usize).clamp(1_024, 2_000_000))
            .unwrap_or(128_000),
    );
    let context_budget_chars = context_budget_tokens
        .map(|tok| tok.saturating_mul(3).clamp(4_000, 3_000_000))
        .unwrap_or(384_000);

    let assistant_prefill = root
        .get("assistant_prefill")
        .or_else(|| root.get("continue_prefill"))
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
    let continue_nudge_prompt = root
        .get("continue_nudge_prompt")
        .or_else(|| root.get("continueNudgePrompt"))
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
    let continue_postfix = root
        .get("continue_postfix")
        .or_else(|| root.get("continuePostfix"))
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
        // Note: ST "merge"/"merge-tools" merges adjacent same-role without converting mid-chat
        // system; mapped to the closest existing `MergeConsecutive` strategy.
        Some("semi" | "semi-tools" | "merge" | "merge-tools") => RoleMergeStrategy::MergeConsecutive,
        Some("single" | "single-tools") => RoleMergeStrategy::SingleUser,
        // In SillyTavern, empty string `""` is the canonical value for "None" (`Native`).
        // Never fall through to legacy `squash_system_messages` when `prompt_post_processing` is `""`.
        Some("" | "none" | "native") => RoleMergeStrategy::Native,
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
            forbid_overrides: false,
        });
    }

    let regex_scripts = extract_preset_regex_scripts(&root);
    let spreset = extract_spreset_config(&root);
    let tavern_helper_scripts =
        crate::domain::stage::extract_tavern_helper_scripts(root.get("extensions"));
    let version = extract_preset_version(&name, &tavern_helper_scripts, Some(&root));
    let source_update_url =
        extract_preset_source_update_url(Some(&root), &tavern_helper_scripts, &ordered_prompts);
    let spreset_enabled = spreset.is_some();
    let id = format!(
        "preset_{}",
        &stable_text_hash(&format!("{name}|{}", ordered_prompts.len()))[..10]
    );

    Ok(TheaterPreset {
        id,
        name,
        version,
        source_update_url,
        description: if spreset.is_some() {
            "从 SillyTavern 预设 JSON 导入（含 SPreset 扩展管线）".to_string()
        } else {
            "从 SillyTavern 预设 JSON 导入".to_string()
        },
        scope_tag: String::new(),
        tags: Vec::new(),
        builtin: false,
        capabilities: None,
        output_mode: OutputProtocolMode::DirectNarrative,
        role_merge,
        prefill_mode,
        assistant_prefill,
        continue_nudge_prompt,
        continue_postfix,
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
            context_budget_tokens,
            stop,
            thinking_mode: None,
            reasoning_effort,
            include_stream_usage: None,
        },
        lorebook_max_entries: 32,
        lorebook_max_chars: 24_000,
        lorebook_semantic_threshold: crate::domain::stage::lorebook::MIN_SEMANTIC_ACTIVATION_THRESHOLD,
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

/// Extract a semantic version string from a preset's name (e.g. `Hemini-1.1.5` -> `1.1.5`,
/// `命定·织梦 v1.0.0` -> `1.0.0`, `Meowssiah-2.1.9-3` -> `2.1.9-3`, `命定之诗 Prime-1.18` -> `1.18`).
pub(crate) fn extract_version_from_name(name: &str) -> String {
    static BOUNDED_VER_RE: OnceLock<Regex> = OnceLock::new();
    static TRAILING_VER_RE: OnceLock<Regex> = OnceLock::new();
    let trimmed = name.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    let bounded = BOUNDED_VER_RE.get_or_init(|| {
        Regex::new(
            r#"(?:(?:^|[\s\-_（(])[vV]?|[vV])(\d+\.\d+(?:\.\d+){0,2}(?:-\d+)?)(?:$|[\s_）)\-])"#,
        )
        .expect("valid bounded version regex")
    });
    if let Some(cap) = bounded.captures(trimmed).and_then(|c| c.get(1)) {
        return cap.as_str().to_string();
    }
    let trailing = TRAILING_VER_RE.get_or_init(|| {
        Regex::new(r#"(\d+\.\d+(?:\.\d+){0,2}(?:-\d+)?)$"#).expect("valid trailing version regex")
    });
    if let Some(cap) = trailing.captures(trimmed).and_then(|c| c.get(1)) {
        return cap.as_str().to_string();
    }
    String::new()
}

/// Extract semantic version for a preset from explicit JSON fields, embedded `PRESET_VER`
/// constants in `tavern_helper_scripts`, or trailing/embedded semver in `name`.
pub(crate) fn extract_preset_version(
    name: &str,
    scripts: &[TavernHelperScript],
    root: Option<&Value>,
) -> String {
    if let Some(r) = root {
        let candidates = [
            r.get("version"),
            r.get("preset_version"),
            r.get("extensions").and_then(|e| e.get("version")),
            r.get("extensions").and_then(|e| e.get("preset_version")),
        ];
        for cand in candidates.into_iter().flatten() {
            if let Some(s) = cand.as_str().map(str::trim).filter(|s| !s.is_empty()) {
                return s.to_string();
            }
        }
    }

    static PRESET_VER_RE: OnceLock<Regex> = OnceLock::new();
    let re = PRESET_VER_RE.get_or_init(|| {
        Regex::new(r#"(?i)\bPRESET_VER\s*[:=]\s*['"]([vV]?\d+\.\d+(?:\.\d+){0,2}(?:-[A-Za-z0-9._-]+)?)['"]"#)
            .expect("valid PRESET_VER regex")
    });
    for script in scripts {
        if let Some(cap) = re.captures(&script.content).and_then(|c| c.get(1)) {
            return cap.as_str().trim_start_matches(['v', 'V']).to_string();
        }
    }

    extract_version_from_name(name)
}

/// Auto-discover a preset's direct HTTP(S) update URL from explicit `extensions.update_url` /
/// `elaina_update_url` fields or embedded `UPDATE_REPO` + `UPDATE_BRANCH` + `manifest.json`
/// patterns in scripts or prompt blocks (e.g. `Hemini-1.1.5`).
pub(crate) fn extract_preset_source_update_url(
    root: Option<&Value>,
    scripts: &[TavernHelperScript],
    prompts: &[PromptBlock],
) -> Option<String> {
    use crate::service::performance::asset_updater::{
        is_excluded_update_candidate_url, validate_public_http_url,
    };

    if let Some(ext) = root.and_then(|r| r.get("extensions")) {
        let candidates = [
            ext.get("elaina_update_url"),
            ext.get("update_url"),
            ext.get("updateUrl"),
            ext.get("tavern_helper").and_then(|t| t.get("update_url")),
            ext.get("tavern_helper").and_then(|t| t.get("updateUrl")),
            ext.get("source_url"),
        ];
        for cand in candidates.into_iter().flatten() {
            if let Some(raw) = cand.as_str() {
                let trimmed = raw.trim();
                if validate_public_http_url(trimmed).is_ok()
                    && !is_excluded_update_candidate_url(trimmed)
                {
                    return Some(trimmed.to_string());
                }
            }
        }
    }

    let texts = scripts
        .iter()
        .map(|s| s.content.as_str())
        .chain(prompts.iter().map(|p| p.content.as_str()));
    for text in texts {
        if let Some(url) = extract_embedded_github_manifest_url(text) {
            return Some(url);
        }
    }
    None
}

/// Detect embedded JS auto-updater constants (`UPDATE_REPO` + optional `UPDATE_BRANCH` +
/// `manifest.json`/`update.json`) and construct the canonical raw GitHub manifest URL.
pub(crate) fn extract_embedded_github_manifest_url(text: &str) -> Option<String> {
    static REPO_RE: OnceLock<Regex> = OnceLock::new();
    static BRANCH_RE: OnceLock<Regex> = OnceLock::new();
    if !text.contains("UPDATE_REPO") {
        return None;
    }
    let has_manifest = text.contains("manifest.json");
    let has_update_json = text.contains("update.json");
    if !has_manifest && !has_update_json {
        return None;
    }
    let repo_re = REPO_RE.get_or_init(|| {
        Regex::new(r#"(?i)\bUPDATE_REPO\s*[:=]\s*['"]([A-Za-z0-9_.\-]+/[A-Za-z0-9_.\-]+)['"]"#)
            .expect("valid UPDATE_REPO regex")
    });
    let repo = repo_re.captures(text)?.get(1)?.as_str().trim();
    if repo.is_empty() {
        return None;
    }
    let branch_re = BRANCH_RE.get_or_init(|| {
        Regex::new(r#"(?i)\bUPDATE_BRANCH\s*[:=]\s*['"]([A-Za-z0-9_.\-/]+)['"]"#)
            .expect("valid UPDATE_BRANCH regex")
    });
    let branch = branch_re
        .captures(text)
        .and_then(|c| c.get(1))
        .map(|m| m.as_str().trim())
        .filter(|s| !s.is_empty())
        .unwrap_or("main");
    let file_name = if has_manifest {
        "manifest.json"
    } else {
        "update.json"
    };
    Some(format!(
        "https://raw.githubusercontent.com/{repo}/{branch}/{file_name}"
    ))
}

fn extract_preset_regex_scripts(root: &Value) -> Vec<RegexScript> {
    let mut out = extract_card_regex_scripts(root);
    let mut seen_ids: std::collections::HashSet<String> =
        out.iter().map(|rx| rx.id.clone()).collect();
    let mut seen_sigs: std::collections::HashSet<(String, String, String)> = out
        .iter()
        .map(|rx| {
            (
                rx.name.clone(),
                rx.find_regex.clone(),
                rx.replace_string.clone(),
            )
        })
        .collect();

    let spreset_regex_sources = [
        root.get("extensions")
            .and_then(|e| e.get("SPreset"))
            .and_then(|sp| sp.get("RegexBinding"))
            .and_then(|rb| rb.get("regexes"))
            .and_then(Value::as_array),
        root.get("extensions")
            .and_then(|e| e.get("SPresetSettings"))
            .and_then(|sp| sp.get("RegexBinding"))
            .and_then(|rb| rb.get("regexes"))
            .and_then(Value::as_array),
    ];

    for arr in spreset_regex_sources.into_iter().flatten() {
        for (idx, item) in arr.iter().enumerate() {
            let Some(rx) = parse_regex_script_value(item, out.len() + idx) else {
                continue;
            };
            let sig = (
                rx.name.clone(),
                rx.find_regex.clone(),
                rx.replace_string.clone(),
            );
            let has_explicit_id = item
                .get("id")
                .and_then(Value::as_str)
                .is_some_and(|s| !s.trim().is_empty());
            if (has_explicit_id && seen_ids.contains(&rx.id)) || seen_sigs.contains(&sig) {
                continue;
            }
            seen_ids.insert(rx.id.clone());
            seen_sigs.insert(sig);
            out.push(rx);
        }
    }
    out
}

fn extract_spreset_config(root: &Value) -> Option<TheaterSPresetConfig> {
    let sp = root
        .get("extensions")?
        .get("SPreset")
        .or_else(|| root.get("extensions")?.get("SPresetSettings"))?
        .as_object()?;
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
                .or_else(|| cs.get("userPrefix"))
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string(),
            user_suffix: cs
                .get("user_suffix")
                .or_else(|| cs.get("userSuffix"))
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string(),
            char_prefix: cs
                .get("char_prefix")
                .or_else(|| cs.get("charPrefix"))
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string(),
            char_suffix: cs
                .get("char_suffix")
                .or_else(|| cs.get("charSuffix"))
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string(),
            enable_stop_string: cs
                .get("enable_stop_string")
                .or_else(|| cs.get("enableStopString"))
                .and_then(Value::as_bool)
                .unwrap_or(false),
            stop_string: cs
                .get("stop_string")
                .or_else(|| cs.get("stopString"))
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string(),
            enable_squashed_separator: cs
                .get("enable_squashed_separator")
                .or_else(|| cs.get("enableSquashedSeparator"))
                .and_then(Value::as_bool)
                .unwrap_or(false),
            squashed_separator_string: cs
                .get("squashed_separator_string")
                .or_else(|| cs.get("squashedSeparatorString"))
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string(),
            separate_chat_history: cs
                .get("separate_chat_history")
                .or_else(|| cs.get("separateChatHistory"))
                .and_then(Value::as_bool)
                .unwrap_or(false),
            user_role_system: cs
                .get("user_role_system")
                .or_else(|| cs.get("userRoleSystem"))
                .and_then(Value::as_bool)
                .unwrap_or(false),
            prefix_system: cs
                .get("prefix_system")
                .or_else(|| cs.get("prefixSystem"))
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string(),
            suffix_system: cs
                .get("suffix_system")
                .or_else(|| cs.get("suffixSystem"))
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string(),
            conditional_enabled: cs
                .get("conditional_enabled")
                .or_else(|| cs.get("conditionalEnabled"))
                .and_then(Value::as_bool)
                .unwrap_or(false),
            conditional_tag: cs
                .get("conditional_tag")
                .or_else(|| cs.get("conditionalTag"))
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string(),
            squashed_post_script_enable: cs
                .get("squashed_post_script_enable")
                .or_else(|| cs.get("squashedPostScriptEnable"))
                .and_then(Value::as_bool)
                .unwrap_or(false),
            squashed_post_script: cs
                .get("squashed_post_script")
                .or_else(|| cs.get("squashedPostScript"))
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
    // Prefer global character_id 100001 (numeric or stringified) when it has a non-empty `order` array.
    if let Some(order) = arr.iter().find_map(|entry| {
        let is_global = entry
            .get("character_id")
            .and_then(value_as_i64_lenient)
            .is_some_and(|cid| cid == 100001);
        if !is_global {
            return None;
        }
        entry
            .get("order")
            .and_then(Value::as_array)
            .filter(|o| !o.is_empty())
    }) {
        return Some(order);
    }
    // Fall back to the last entry with a non-empty `order` array so an empty/missing 100001
    // order entry does not silently drop the preset's ordering.
    arr.iter().rev().find_map(|entry| {
        entry
            .get("order")
            .and_then(Value::as_array)
            .filter(|o| !o.is_empty())
    })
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
        .and_then(value_as_usize_lenient)
        .unwrap_or(4);
    let injection_order = item
        .get("injection_order")
        .and_then(value_as_i64_lenient)
        .unwrap_or(100) as i32;
    let forbid_overrides = item
        .get("forbid_overrides")
        .or_else(|| item.get("forbidOverrides"))
        .and_then(Value::as_bool)
        .unwrap_or(false);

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
        forbid_overrides,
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
                .and_then(value_as_i64_lenient)
                .unwrap_or(10) as i32;
            let order = item
                .get("order")
                .or_else(|| item.get("insertion_order"))
                .and_then(value_as_i64_lenient)
                .unwrap_or(100) as i32;
            let position = parse_lore_position(item);
            let depth = item
                .get("extensions")
                .and_then(|e| e.get("depth"))
                .filter(|v| !v.is_null())
                .or_else(|| item.get("depth").filter(|v| !v.is_null()))
                .and_then(value_as_usize_lenient)
                .unwrap_or(4);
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
                .and_then(value_as_u64_lenient)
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
                .and_then(value_as_u64_lenient)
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
                .and_then(value_as_usize_lenient)
                .filter(|&v| v > 0);
            let outlet_name = parse_lore_outlet_name(item);
            let delay_until_recursion = parse_lore_delay_until_recursion(item);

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
                outlet_name,
                delay_until_recursion,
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
        scope_tag: String::new(),
        tags: Vec::new(),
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
            LorebookPosition::ANTop => 2,
            LorebookPosition::ANBottom => 3,
            LorebookPosition::AtDepth => 4,
            LorebookPosition::EMTop => 5,
            LorebookPosition::EMBottom => 6,
            LorebookPosition::Outlet => 7,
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
        let mut entry_obj = json!({
            "uid": idx,
            "key": entry.keys,
            "keysecondary": entry.secondary_keys,
            "comment": entry.name,
            "content": entry.content,
            "constant": entry.constant,
            "selective": entry.selective,
            "selectiveLogic": selective_logic_num,
            "useRegex": entry.use_regex,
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
        });
        if let Some(ref outlet) = entry.outlet_name {
            if !outlet.trim().is_empty() {
                entry_obj["outletName"] = json!(outlet);
            }
        }
        if let Some(dur) = entry.delay_until_recursion {
            entry_obj["delayUntilRecursion"] = json!(dur);
        }
        if let Some(ref ext) = entry.extensions {
            if let Some(ext_map) = ext.as_object() {
                let mut merged_ext = ext_map.clone();
                if merged_ext.contains_key("position") {
                    merged_ext.insert("position".into(), json!(pos_num));
                }
                if merged_ext.contains_key("depth") {
                    merged_ext.insert("depth".into(), json!(entry.depth));
                }
                if merged_ext.contains_key("role") {
                    merged_ext.insert("role".into(), json!(role_num));
                }
                entry_obj["extensions"] = Value::Object(merged_ext);
            } else if !ext.is_null() {
                entry_obj["extensions"] = ext.clone();
            }
        }
        map.insert(idx.to_string(), entry_obj);
    }
    let doc = json!({
        "name": wb.name,
        "description": wb.description,
        "entries": map,
    });
    serde_json::to_string_pretty(&doc).unwrap_or_else(|_| "{}".into())
}

/// Export a `TheaterPreset` into standard SillyTavern OpenAI / Chat Completion Preset JSON.
pub fn export_preset_to_st_json(preset: &TheaterPreset) -> String {
    let mut doc = serde_json::Map::new();
    doc.insert("name".into(), json!(preset.name));
    if let Some(v) = preset.sampling.temperature {
        doc.insert("temperature".into(), json!(v));
    }
    if let Some(v) = preset.sampling.top_p {
        doc.insert("top_p".into(), json!(v));
    }
    if let Some(v) = preset.sampling.top_k {
        doc.insert("top_k".into(), json!(v));
    }
    if let Some(v) = preset.sampling.frequency_penalty {
        doc.insert("frequency_penalty".into(), json!(v));
    }
    if let Some(v) = preset.sampling.presence_penalty {
        doc.insert("presence_penalty".into(), json!(v));
    }
    if let Some(v) = preset.sampling.repetition_penalty {
        doc.insert("repetition_penalty".into(), json!(v));
    }
    if let Some(v) = preset.sampling.min_p {
        doc.insert("min_p".into(), json!(v));
    }
    if let Some(v) = preset.sampling.max_tokens {
        doc.insert("openai_max_tokens".into(), json!(v));
    }
    let max_context = preset
        .sampling
        .context_budget_tokens
        .unwrap_or_else(|| (preset.sampling.context_budget_chars / 3).max(4_096));
    doc.insert("openai_max_context".into(), json!(max_context));
    if !preset.sampling.stop.is_empty() {
        doc.insert("stop".into(), json!(preset.sampling.stop));
    }
    if let Some(ref effort) = preset.sampling.reasoning_effort {
        if !effort.trim().is_empty() {
            doc.insert("reasoning_effort".into(), json!(effort));
        }
    }
    if preset.prefill_mode != PrefillMode::Disabled && !preset.assistant_prefill.is_empty() {
        doc.insert("assistant_prefill".into(), json!(preset.assistant_prefill));
    }
    doc.insert(
        "continue_nudge_prompt".into(),
        json!(preset.continue_nudge_prompt),
    );
    doc.insert("continue_postfix".into(), json!(preset.continue_postfix));

    let (post_proc, squash_sys) = match preset.role_merge {
        RoleMergeStrategy::Native => ("", false),
        RoleMergeStrategy::MergeConsecutive => ("semi", false),
        RoleMergeStrategy::StrictAlternating => ("strict", true),
        RoleMergeStrategy::SingleUser => ("single", false),
    };
    doc.insert("prompt_post_processing".into(), json!(post_proc));
    doc.insert("squash_system_messages".into(), json!(squash_sys));

    let prompts: Vec<Value> = preset
        .prompts
        .iter()
        .map(|p| {
            let inj_pos = match p.injection_position {
                InjectionPosition::Relative => 0,
                InjectionPosition::InChat => 1,
            };
            json!({
                "identifier": p.identifier,
                "name": p.name,
                "role": p.role.as_api_str(),
                "content": p.content,
                "enabled": p.enabled,
                "marker": p.marker,
                "system_prompt": p.role == PromptRole::System,
                "injection_position": inj_pos,
                "injection_depth": p.injection_depth,
                "injection_order": p.injection_order,
                "forbid_overrides": p.forbid_overrides,
            })
        })
        .collect();
    let order: Vec<Value> = preset
        .prompts
        .iter()
        .map(|p| {
            json!({
                "identifier": p.identifier,
                "enabled": p.enabled,
            })
        })
        .collect();
    doc.insert("prompts".into(), Value::Array(prompts));
    doc.insert(
        "prompt_order".into(),
        json!([
            {
                "character_id": 100001,
                "order": order,
            }
        ]),
    );

    let mut extensions = serde_json::Map::new();
    if !preset.regex_scripts.is_empty() {
        let rx_list: Vec<Value> = preset
            .regex_scripts
            .iter()
            .map(|r| {
                let placements: Vec<u8> = r
                    .placement
                    .iter()
                    .map(|p| match p {
                        crate::domain::stage::RegexPlacement::UserInput => 1,
                        crate::domain::stage::RegexPlacement::AiOutput => 2,
                        crate::domain::stage::RegexPlacement::SlashCommand => 3,
                        crate::domain::stage::RegexPlacement::WorldInfo => 5,
                        crate::domain::stage::RegexPlacement::Reasoning
                        | crate::domain::stage::RegexPlacement::PromptOnly => 6,
                    })
                    .collect();
                json!({
                    "id": r.id,
                    "scriptName": r.name,
                    "findRegex": r.find_regex,
                    "replaceString": r.replace_string,
                    "trimStrings": r.trim_strings,
                    "placement": placements,
                    "disabled": !r.enabled,
                    "markdownOnly": r.markdown_only,
                    "promptOnly": r.prompt_only,
                    "runOnEdit": r.run_on_edit,
                    "substituteRegex": r.substitute_regex,
                    "minDepth": r.min_depth,
                    "maxDepth": r.max_depth,
                })
            })
            .collect();
        extensions.insert("regex_scripts".into(), Value::Array(rx_list));
    }

    if let Some(ref sp) = preset.spreset {
        let mut tool_bindings = serde_json::Map::new();
        for (slot_id, tb) in &sp.tool_bindings {
            tool_bindings.insert(
                slot_id.clone(),
                json!({
                    "enabled": tb.enabled,
                    "resolvedName": tb.name,
                    "code": tb.code,
                    "form": {
                        "name": tb.name,
                        "description": tb.description,
                        "parameters": tb.parameters,
                        "stealth": tb.stealth,
                    }
                }),
            );
        }
        extensions.insert(
            "SPreset".into(),
            json!({
                "ChatSquash": {
                    "enabled": sp.chat_squash.enabled,
                    "role": sp.chat_squash.role,
                    "user_prefix": sp.chat_squash.user_prefix,
                    "user_suffix": sp.chat_squash.user_suffix,
                    "char_prefix": sp.chat_squash.char_prefix,
                    "char_suffix": sp.chat_squash.char_suffix,
                    "enable_stop_string": sp.chat_squash.enable_stop_string,
                    "stop_string": sp.chat_squash.stop_string,
                    "enable_squashed_separator": sp.chat_squash.enable_squashed_separator,
                    "squashed_separator_string": sp.chat_squash.squashed_separator_string,
                    "separate_chat_history": sp.chat_squash.separate_chat_history,
                    "user_role_system": sp.chat_squash.user_role_system,
                    "prefix_system": sp.chat_squash.prefix_system,
                    "suffix_system": sp.chat_squash.suffix_system,
                    "conditional_enabled": sp.chat_squash.conditional_enabled,
                    "conditional_tag": sp.chat_squash.conditional_tag,
                    "squashed_post_script_enable": sp.chat_squash.squashed_post_script_enable,
                    "squashed_post_script": sp.chat_squash.squashed_post_script,
                },
                "ToolBindings": Value::Object(tool_bindings),
                "FinalRequestProcessing": {
                    "enabled": sp.final_request_processing.enabled,
                    "script": sp.final_request_processing.script,
                },
                "OutputPreprocessing": {
                    "enabled": sp.output_preprocessing.enabled,
                    "script": sp.output_preprocessing.script,
                    "consumeToolCalls": sp.output_preprocessing.consume_tool_calls,
                    "toolCallFormatter": {
                        "enabled": sp.output_preprocessing.tool_call_formatter.enabled,
                        "script": sp.output_preprocessing.tool_call_formatter.script,
                    },
                },
                "ForcedPostProcessing": {
                    "enabled": sp.forced_post_processing.enabled,
                    "mode": sp.forced_post_processing.mode,
                },
            }),
        );
    }

    if !preset.tavern_helper_scripts.is_empty() {
        let th_scripts: Vec<Value> = preset
            .tavern_helper_scripts
            .iter()
            .map(|s| {
                let mut obj = serde_json::Map::new();
                obj.insert("type".into(), json!("script"));
                obj.insert("id".into(), json!(s.id));
                obj.insert("name".into(), json!(s.name));
                obj.insert("content".into(), json!(s.content));
                obj.insert("info".into(), json!(s.info));
                obj.insert("enabled".into(), json!(s.enabled));
                if !s.buttons.is_empty() {
                    obj.insert(
                        "button".into(),
                        json!({
                            "enabled": true,
                            "buttons": s.buttons.iter().map(|b| json!({
                                "name": b.name,
                                "visible": b.visible,
                            })).collect::<Vec<_>>()
                        }),
                    );
                }
                if let Some(ref dj) = s.data_json {
                    if let Ok(parsed) = serde_json::from_str::<Value>(dj) {
                        obj.insert("data".into(), parsed);
                    }
                }
                Value::Object(obj)
            })
            .collect();
        extensions.insert("tavern_helper".into(), json!({ "scripts": th_scripts }));
    }

    if !extensions.is_empty() {
        doc.insert("extensions".into(), Value::Object(extensions));
    }

    serde_json::to_string_pretty(&Value::Object(doc)).unwrap_or_else(|_| "{}".into())
}

fn parse_stop_strings(val: Option<&Value>) -> Vec<String> {
    let Some(v) = val else {
        return Vec::new();
    };
    let collect_arr = |arr: &[Value]| -> Vec<String> {
        let mut out = Vec::new();
        for item in arr {
            if let Some(s) = item.as_str() {
                if !s.is_empty() && !out.iter().any(|existing| existing == s) {
                    out.push(s.to_string());
                }
            }
        }
        out
    };
    match v {
        Value::Array(arr) => collect_arr(arr),
        Value::String(raw) => {
            let trimmed = raw.trim();
            if trimmed.is_empty() {
                return Vec::new();
            }
            if let Ok(Value::Array(arr)) = serde_json::from_str::<Value>(trimmed) {
                return collect_arr(&arr);
            }
            vec![trimmed.to_string()]
        }
        _ => Vec::new(),
    }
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
        assert_eq!(preset.sampling.context_budget_tokens, Some(1_000_000));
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
        assert_eq!(preset_zero.sampling.context_budget_tokens, Some(2_000_000));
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

    #[test]
    fn imports_reasoning_effort_stop_strings_and_080_semantic_threshold() {
        let preset_json = r#"{
            "name": "Reasoning Stop Preset",
            "reasoning_effort": "HIGH",
            "custom_stopping_strings": "[\"\\nUser:\", \"</end>\"]",
            "prompts": [
                {"identifier": "chatHistory", "name": "History", "marker": true}
            ]
        }"#;
        let preset = import_sillytavern_preset_json(preset_json, None).expect("preset import");
        assert_eq!(preset.sampling.reasoning_effort.as_deref(), Some("high"));
        assert_eq!(preset.sampling.stop, vec!["\nUser:".to_string(), "</end>".to_string()]);
        assert!((preset.lorebook_semantic_threshold - 0.80).abs() < 1e-6);
    }

    #[test]
    fn empty_prompt_post_processing_maps_to_native_without_squash_fallback() {
        let preset_json = r#"{
            "name": "ST Empty Post-Processing",
            "prompt_post_processing": "",
            "squash_system_messages": true,
            "prompts": [
                {"identifier": "main", "name": "Main", "role": "system", "content": "Hello."},
                {"identifier": "chatHistory", "name": "History", "marker": true}
            ],
            "extensions": {
                "SPreset": {
                    "ForcedPostProcessing": { "enabled": true, "mode": "" }
                }
            }
        }"#;
        let preset = import_sillytavern_preset_json(preset_json, None).expect("preset import");
        assert_eq!(
            preset.role_merge,
            RoleMergeStrategy::Native,
            "ST prompt_post_processing=\"\" must map to Native rather than falling through to squash_system_messages"
        );
        let sp = preset
            .spreset
            .as_ref()
            .expect("ForcedPostProcessing with enabled=true and mode=\"\" must be preserved");
        assert_eq!(
            sp.effective_forced_role_merge(),
            Some(RoleMergeStrategy::Native)
        );
        assert_eq!(preset.effective_role_merge(), RoleMergeStrategy::Native);
    }

    #[test]
    fn parses_stringified_numbers_falls_back_from_empty_100001_order_and_imports_spreset_extras() {
        let preset_json = r#"{
            "name": "SPreset Complete Import",
            "temperature": "0.95",
            "openai_max_tokens": "4096",
            "openai_max_context": "128000",
            "prompts": [
                {"identifier": "main", "name": "Main", "role": "system", "content": "Sys.", "forbid_overrides": true},
                {"identifier": "chatHistory", "name": "History", "marker": true},
                {"identifier": "tail_note", "name": "Tail", "role": "system", "content": "Stay sharp.", "injection_position": "1", "injection_depth": "2", "injection_order": "50"}
            ],
            "prompt_order": [
                {"character_id": "100001", "order": []},
                {"character_id": "100000", "order": [
                    {"identifier": "main", "enabled": true},
                    {"identifier": "chatHistory", "enabled": true},
                    {"identifier": "tail_note", "enabled": true}
                ]}
            ],
            "extensions": {
                "regex_scripts": [
                    {
                        "id": "shared_rx",
                        "scriptName": "Shared Script",
                        "findRegex": "/foo/g",
                        "replaceString": "bar",
                        "placement": ["2"],
                        "minDepth": "1"
                    }
                ],
                "SPreset": {
                    "RegexBinding": {
                        "regexes": [
                            {
                                "id": "shared_rx",
                                "scriptName": "Shared Script",
                                "findRegex": "/foo/g",
                                "replaceString": "bar",
                                "placement": [2],
                                "minDepth": 1
                            },
                            {
                                "id": "spreset_only_rx",
                                "scriptName": "SPreset Only Script",
                                "findRegex": "/baz/g",
                                "replaceString": "qux",
                                "placement": ["1", "2"],
                                "minDepth": "3",
                                "maxDepth": "9"
                            }
                        ]
                    },
                    "ChatSquash": {
                        "enabled": true,
                        "role": "user",
                        "separate_chat_history": true,
                        "user_role_system": true,
                        "prefix_system": "<sys>",
                        "suffix_system": "</sys>",
                        "conditional_enabled": true,
                        "conditional_tag": "squash_me",
                        "squashed_post_script_enable": true,
                        "squashed_post_script": "return text;"
                    }
                }
            }
        }"#;
        let preset = import_sillytavern_preset_json(preset_json, None).expect("preset import");
        assert_eq!(preset.sampling.max_tokens, Some(4096));
        assert_eq!(preset.sampling.context_budget_tokens, Some(128_000));
        assert!((preset.sampling.temperature.unwrap() - 0.95).abs() < 1e-5);

        let main_blk = preset.prompts.iter().find(|p| p.identifier == "main").unwrap();
        assert!(main_blk.forbid_overrides);
        let tail_blk = preset.prompts.iter().find(|p| p.identifier == "tail_note").unwrap();
        assert!(tail_blk.enabled, "empty 100001 order must fall back to non-empty 100000 order");
        assert_eq!(tail_blk.injection_position, InjectionPosition::InChat);
        assert_eq!(tail_blk.injection_depth, 2);
        assert_eq!(tail_blk.injection_order, 50);

        assert_eq!(preset.regex_scripts.len(), 2, "must merge SPreset.RegexBinding.regexes and deduplicate shared_rx");
        let sp_rx = preset
            .regex_scripts
            .iter()
            .find(|r| r.id == "spreset_only_rx")
            .unwrap();
        assert_eq!(sp_rx.min_depth, Some(3));
        assert_eq!(sp_rx.max_depth, Some(9));

        let cs = &preset.spreset.as_ref().unwrap().chat_squash;
        assert!(cs.enabled);
        assert!(cs.separate_chat_history);
        assert!(cs.user_role_system);
        assert_eq!(cs.prefix_system, "<sys>");
        assert_eq!(cs.suffix_system, "</sys>");
        assert!(cs.conditional_enabled);
        assert_eq!(cs.conditional_tag, "squash_me");
        assert!(cs.squashed_post_script_enable);
        assert_eq!(cs.squashed_post_script, "return text;");
    }

    #[test]
    fn auto_extracts_preset_version_and_update_url_from_hemini_and_extensions() {
        // 1. Hemini-style embedded UPDATE_REPO + UPDATE_BRANCH + PRESET_VER + manifest.json
        let hemini_json = r#"{
            "name": "Hemini-1.1.5",
            "prompts": [
                {"identifier": "chatHistory", "name": "History", "marker": true}
            ],
            "extensions": {
                "tavern_helper": {
                    "scripts": [{
                        "id": "hemini_panel",
                        "name": "Hemini 设置面板",
                        "enabled": false,
                        "content": "const PRESET_VER = '1.1.5';\nconst UPDATE_REPO = '360478712scy-gif/Hemini';\nconst UPDATE_BRANCH = 'main';\nfetch('manifest.json');"
                    }]
                }
            }
        }"#;
        let hemini = import_sillytavern_preset_json(hemini_json, None).expect("hemini import");
        assert_eq!(hemini.version, "1.1.5");
        assert_eq!(
            hemini.source_update_url.as_deref(),
            Some("https://raw.githubusercontent.com/360478712scy-gif/Hemini/main/manifest.json")
        );

        // 2. Explicit extensions.elaina_update_url + name-derived semver
        let explicit_json = r#"{
            "name": "命定·织梦 v1.0.0",
            "prompts": [
                {"identifier": "chatHistory", "name": "History", "marker": true}
            ],
            "extensions": {
                "elaina_update_url": "https://example.com/presets/zhimeng/manifest.json"
            }
        }"#;
        let explicit = import_sillytavern_preset_json(explicit_json, None).expect("explicit import");
        assert_eq!(explicit.version, "1.0.0");
        assert_eq!(
            explicit.source_update_url.as_deref(),
            Some("https://example.com/presets/zhimeng/manifest.json")
        );

        // 3. Name version extraction matrix
        assert_eq!(extract_version_from_name("Meowssiah-2.1.9-3"), "2.1.9-3");
        assert_eq!(extract_version_from_name("命定之诗 Prime-1.18"), "1.18");
        assert_eq!(extract_version_from_name("TRANS-AM-v1.4.1.2"), "1.4.1.2");
        assert_eq!(extract_version_from_name("Ny-Gemini-1.4.6_SogonSigon"), "1.4.6");
        assert_eq!(extract_version_from_name("starlight-preset-v1.1"), "1.1");
        assert_eq!(extract_version_from_name("酒馆叙事直出（默认）"), "");
    }

    #[test]
    fn export_preset_to_st_json_roundtrips_prompts_samplers_continue_nudge_regex_spreset_and_scripts() {
        let mut preset = crate::domain::stage::default_direct_narrative_preset();
        preset.name = "Roundtrip ST Preset".into();
        preset.builtin = false;
        preset.role_merge = RoleMergeStrategy::StrictAlternating;
        preset.assistant_prefill = "（夜风拂过）".into();
        preset.prefill_mode = PrefillMode::AssistantMessage;
        preset.continue_nudge_prompt = "[Continue smoothly from the last word.]".into();
        preset.continue_postfix = "\n".into();
        preset.sampling.temperature = Some(1.05);
        preset.sampling.top_p = Some(0.92);
        preset.sampling.top_k = Some(40);
        preset.sampling.min_p = Some(0.05);
        preset.sampling.repetition_penalty = Some(1.08);
        preset.sampling.max_tokens = Some(4096);
        preset.sampling.reasoning_effort = Some("high".into());
        preset.regex_scripts.push(RegexScript {
            id: "rx_slash_1".into(),
            name: "Slash Clean".into(),
            enabled: true,
            find_regex: "/foo/g".into(),
            replace_string: "bar".into(),
            placement: vec![
                crate::domain::stage::RegexPlacement::SlashCommand,
                crate::domain::stage::RegexPlacement::AiOutput,
            ],
            markdown_only: false,
            prompt_only: false,
            run_on_edit: true,
            min_depth: Some(0),
            max_depth: Some(5),
            trim_strings: vec!["trim_me".into()],
            substitute_regex: 1,
        });
        preset.spreset = Some(TheaterSPresetConfig {
            final_request_processing: SPresetScriptHook {
                enabled: true,
                script: "({ request }) => request".into(),
            },
            ..Default::default()
        });
        preset.tavern_helper_scripts.push(TavernHelperScript {
            id: "th_1".into(),
            name: "Kernel".into(),
            content: "console.log('ok');".into(),
            info: String::new(),
            enabled: true,
            buttons: Vec::new(),
            data_json: None,
        });

        let exported = export_preset_to_st_json(&preset);
        let parsed_val: Value = serde_json::from_str(&exported).expect("valid exported JSON");
        assert_eq!(parsed_val["squash_system_messages"], json!(true));
        assert_eq!(
            parsed_val["continue_nudge_prompt"],
            json!("[Continue smoothly from the last word.]")
        );
        assert_eq!(parsed_val["continue_postfix"], json!("\n"));
        assert_eq!(parsed_val["extensions"]["regex_scripts"][0]["placement"], json!([3, 2]));
        assert_eq!(parsed_val["extensions"]["regex_scripts"][0]["runOnEdit"], json!(true));

        let reimported = import_sillytavern_preset_json(&exported, None).expect("reimport");
        assert_eq!(reimported.name, "Roundtrip ST Preset");
        assert_eq!(reimported.role_merge, RoleMergeStrategy::StrictAlternating);
        assert_eq!(
            reimported.continue_nudge_prompt,
            "[Continue smoothly from the last word.]"
        );
        assert_eq!(reimported.continue_postfix, "\n");
        assert_eq!(reimported.sampling.top_k, Some(40));
        assert_eq!(reimported.sampling.min_p, Some(0.05));
        assert_eq!(reimported.sampling.reasoning_effort.as_deref(), Some("high"));
        assert_eq!(reimported.regex_scripts.len(), 1);
        assert!(reimported.regex_scripts[0]
            .placement
            .contains(&crate::domain::stage::RegexPlacement::SlashCommand));
        assert!(reimported.regex_scripts[0].run_on_edit);
        assert!(reimported.spreset.is_some());
        assert_eq!(reimported.tavern_helper_scripts.len(), 1);
    }

    #[test]
    fn export_worldbook_roundtrips_use_regex_and_entry_extensions() {
        let raw_wb = r#"{
            "name": "Regex & Ext Worldbook",
            "description": "Round-trip fidelity test",
            "entries": {
                "0": {
                    "uid": 0,
                    "key": ["/foo\\d+/i"],
                    "comment": "Regex Entry",
                    "content": "Matched regex lore",
                    "useRegex": true,
                    "position": 4,
                    "depth": 3,
                    "role": 0,
                    "extensions": {
                        "display_index": 42,
                        "custom_vendor_meta": { "tier": "gold" },
                        "position": 4,
                        "depth": 3
                    }
                }
            }
        }"#;
        let wb = import_sillytavern_worldbook_json(raw_wb, None).expect("import wb");
        assert!(wb.entries[0].use_regex);
        assert_eq!(
            wb.entries[0].extensions.as_ref().unwrap()["display_index"],
            json!(42)
        );

        let exported = export_sillytavern_worldbook_json(&wb);
        let exported_val: Value = serde_json::from_str(&exported).expect("valid exported json");
        assert_eq!(exported_val["entries"]["0"]["useRegex"], json!(true));
        assert_eq!(
            exported_val["entries"]["0"]["extensions"]["custom_vendor_meta"]["tier"],
            json!("gold")
        );

        let reimported = import_sillytavern_worldbook_json(&exported, None).expect("reimport wb");
        assert!(reimported.entries[0].use_regex);
        assert_eq!(
            reimported.entries[0].extensions.as_ref().unwrap()["display_index"],
            json!(42)
        );
        assert_eq!(
            reimported.entries[0].extensions.as_ref().unwrap()["custom_vendor_meta"]["tier"],
            json!("gold")
        );
    }

    #[test]
    fn export_preset_omits_assistant_prefill_when_prefill_mode_is_disabled() {
        let mut preset = crate::domain::stage::default_direct_narrative_preset();
        preset.name = "Disabled Prefill Preset".into();
        preset.assistant_prefill = "（不应被导出的旧草稿）".into();
        preset.prefill_mode = PrefillMode::Disabled;

        let exported = export_preset_to_st_json(&preset);
        let exported_val: Value = serde_json::from_str(&exported).expect("valid preset json");
        assert!(
            exported_val.get("assistant_prefill").is_none(),
            "assistant_prefill must be omitted when prefill_mode is Disabled"
        );

        let reimported = import_sillytavern_preset_json(&exported, None).expect("reimport");
        assert_eq!(reimported.prefill_mode, PrefillMode::Disabled);
        assert!(reimported.assistant_prefill.is_empty());
    }

    #[test]
    fn import_sillytavern_preset_defaults_missing_context_budget_tokens_to_128k() {
        let raw = r#"{
            "name": "Legacy External Preset Without Max Context",
            "prompts": [
                {"identifier": "main", "name": "Main", "role": "system", "content": "System"},
                {"identifier": "chatHistory", "name": "History", "marker": true}
            ]
        }"#;
        let preset = import_sillytavern_preset_json(raw, None).expect("import preset");
        assert_eq!(preset.sampling.context_budget_tokens, Some(128_000));
        assert_eq!(preset.sampling.context_budget_chars, 384_000);
    }
}
