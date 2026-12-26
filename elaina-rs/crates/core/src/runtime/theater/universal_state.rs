//! Runtime Sidecar Runner, Branch-Isolated Persistence, and KV-Cache-Safe `@D2`
//! Injection for the Theater Universal Fallback Status Bar & Persistent World Engine.

use super::*;

pub use crate::domain::stage::{
    apply_universal_state_patch, format_universal_state_d2_projection, infer_universal_theme,
    parse_universal_state_patch, TheaterUniversalCharacterPatch, TheaterUniversalCharacterState,
    TheaterUniversalEventPatch, TheaterUniversalEventRecord, TheaterUniversalLocationNode,
    TheaterUniversalLocationPatch, TheaterUniversalRelationship, TheaterUniversalRelationshipPatch,
    TheaterUniversalScenePatch, TheaterUniversalSceneState, TheaterUniversalStatePatch,
    TheaterUniversalStatusConfig, TheaterUniversalStatusUpdateMode, TheaterUniversalTheme,
    TheaterUniversalWorldState,
};

const MAX_UNIVERSAL_INCREMENTAL_FLOORS: usize = 12;
const MAX_UNIVERSAL_INCREMENTAL_CHARS: usize = 10_000;
const UNIVERSAL_STREAM_TIMEOUT_SECS: u64 = 75;
const PENDING_UNIVERSAL_REFRESH_CAP: usize = 16;
const UNIVERSAL_NEUTRAL_FRAMING: &str = "以下为虚构交互小说的后台世界状态客观归档任务，仅输出符合 JSON 结构的增量状态补丁，严禁输出客套寒暄、解释文字或露骨内容。";

fn unix_now_secs() -> u64 {
    Utc::now().timestamp().max(0) as u64
}

fn resolve_card_theme(
    cfg: &TheaterUniversalStatusConfig,
    card: &CharacterCard,
    worldbooks: &[Worldbook],
) -> TheaterUniversalTheme {
    if cfg.theme != TheaterUniversalTheme::Auto {
        return cfg.theme;
    }
    let mut hints: Vec<String> = Vec::new();
    for entry in card.lorebook.iter().take(12) {
        if !entry.name.trim().is_empty() {
            hints.push(entry.name.clone());
        }
    }
    for wb in worldbooks.iter().take(6) {
        if !wb.name.trim().is_empty() {
            hints.push(wb.name.clone());
        }
        if !wb.description.trim().is_empty() {
            hints.push(wb.description.clone());
        }
        for entry in wb.entries.iter().take(8) {
            if !entry.name.trim().is_empty() {
                hints.push(entry.name.clone());
            }
        }
    }
    infer_universal_theme(&card.name, &card.tags, &card.description, &hints)
}

/// Build KV-cache-safe `@D2` (`depth: 2`, `order: 77`, `role: System`) world-state
/// projection hit for the active branch. Returns `Vec::new()` when disabled or empty
/// so prompt prefix stays byte-identical with zero KV-cache penalty.
pub(crate) fn build_universal_state_lorebook_hits(
    session: &TheaterSession,
    card: &CharacterCard,
    worldbooks: &[Worldbook],
    leaf_id: Option<&str>,
) -> Vec<AttributedLoreHit> {
    let Some(cfg) = session.universal_status_config.as_ref() else {
        return Vec::new();
    };
    if !cfg.enabled || !cfg.inject_d2_projection {
        return Vec::new();
    }
    let state = session.resolve_branch_universal_state(leaf_id);
    let resolved_theme = resolve_card_theme(cfg, card, worldbooks);
    let Some(content) = format_universal_state_d2_projection(&state, resolved_theme) else {
        return Vec::new();
    };

    vec![AttributedLoreHit {
        worldbook_name: "通用世界状态档案".into(),
        hit: crate::domain::stage::LorebookMatch {
            id: "__elaina_universal_world_state_d2__".into(),
            name: "通用世界状态档案".into(),
            content,
            priority: 12,
            order: 77,
            position: crate::domain::stage::LorebookPosition::AtDepth,
            depth: 2,
            role: PromptRole::System,
            outlet_name: None,
            score: 1.0,
            matched_by_keyword: false,
            matched_by_semantic: false,
            matched_by_recursion: false,
            matched_by_sticky: false,
            constant: true,
        },
    }]
}

fn strip_html_blocks_for_universal(input: &str) -> String {
    use std::sync::OnceLock;
    static BLOCK_RE: OnceLock<regex::Regex> = OnceLock::new();
    static TAG_RE: OnceLock<regex::Regex> = OnceLock::new();
    if !input.contains('<') {
        return input.to_string();
    }
    let block_re = BLOCK_RE.get_or_init(|| {
        regex::Regex::new(r"(?is)<(?:style|script|details|iframe|svg)\b[^>]*>.*?</(?:style|script|details|iframe|svg)>")
            .expect("valid static block strip regex")
    });
    let tag_re = TAG_RE
        .get_or_init(|| regex::Regex::new(r"(?is)<[^>]+>").expect("valid static HTML strip regex"));
    let without_blocks = block_re.replace_all(input, "");
    tag_re.replace_all(&without_blocks, "").into_owned()
}

fn clean_turn_prose_for_universal(raw: &str) -> String {
    let (no_think, _) = extract_thinking_blocks(raw);
    let mut text = strip_mvu_tags_for_display_and_history(&no_think);
    text = strip_memory_table_tags(&text);
    text = strip_status_blocks_for_prompt(&text);
    text = strip_html_blocks_for_universal(&text);
    text.lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .collect::<Vec<_>>()
        .join("\n")
}

fn collect_universal_incremental_turns(
    branch_nodes: &[&TheaterStoryNode],
    last_analyzed_node_id: Option<&str>,
    card_name: &str,
    persona_name: &str,
) -> Vec<String> {
    let start_idx = last_analyzed_node_id
        .and_then(|bm| branch_nodes.iter().position(|n| n.id == bm))
        .map(|i| i + 1)
        .unwrap_or(0);
    let slice = &branch_nodes[start_idx.min(branch_nodes.len())..];
    let window_start = slice.len().saturating_sub(MAX_UNIVERSAL_INCREMENTAL_FLOORS);
    let windowed = &slice[window_start..];
    let floor_base = start_idx + window_start;

    let mut excerpts = Vec::new();
    let mut used_chars = 0usize;
    for (rel_idx, &node) in windowed.iter().enumerate() {
        let floor_no = floor_base + rel_idx + 1;
        let mut parts = Vec::new();
        if let Some(u) = node
            .user_input
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            parts.push(format!("【第{floor_no}幕 · {persona_name}】{u}"));
        }
        let raw_ai = node
            .stage_turn
            .raw_output
            .as_deref()
            .filter(|s| !s.trim().is_empty())
            .map(ToOwned::to_owned)
            .unwrap_or_else(|| {
                node.stage_turn
                    .beats
                    .iter()
                    .map(|b| b.display_text.trim())
                    .filter(|s| !s.is_empty())
                    .collect::<Vec<_>>()
                    .join("\n")
            });
        let cleaned = clean_turn_prose_for_universal(&raw_ai);
        if !cleaned.is_empty() {
            parts.push(format!("【第{floor_no}幕 · {card_name}】{cleaned}"));
        }
        if parts.is_empty() {
            continue;
        }
        let block = parts.join("\n");
        let len = block.chars().count();
        if !excerpts.is_empty() && used_chars + len > MAX_UNIVERSAL_INCREMENTAL_CHARS {
            break;
        }
        used_chars += len;
        excerpts.push(block);
    }
    excerpts
}

fn build_universal_state_messages(
    theme: TheaterUniversalTheme,
    card: &CharacterCard,
    persona: &UserPersona,
    current_state: &TheaterUniversalWorldState,
    incremental_turns: &[String],
) -> Vec<Value> {
    let theme_hint = match theme {
        TheaterUniversalTheme::Xianxia => {
            "古代修仙/武侠题材：`themeStats` 可记录如 境界、灵力/内力、宗门声望、灵石、伤势状态 等简洁键值。"
        }
        TheaterUniversalTheme::Fantasy => {
            "西幻奇幻题材：`themeStats` 可记录如 魔力、职业/位阶、金币、所属阵营、状态效果 等简洁键值。"
        }
        TheaterUniversalTheme::Modern | TheaterUniversalTheme::Auto => {
            "近现代/都市题材：`themeStats` 可记录如 体力、日程/身份、资金/零钱、手机电量/联系状态 等简洁键值。"
        }
    };

    let sys_prompt = format!(
        "{UNIVERSAL_NEUTRAL_FRAMING}\n\n\
你是互动剧场的持久化世界与状态引擎。请根据【当前已有世界状态】与【最新增量剧情】，严格输出一个紧凑的 JSON 对象（增量补丁 `TheaterUniversalStatePatch`），仅填写本轮新出现或发生变化的字段。\n\n\
## 非破坏性增量规则（极其重要）\n\
1. 未发生变化的字段、未变动的内衣/外装/配饰/体态/体征、未离开原地的角色、未改动的房间陈设，**直接省略**，绝不要用空字符串覆盖已有信息。\n\
2. `locations` 支持两级地图：`kind` 为 `\"region\"` | `\"building\"` | `\"room\"` | `\"landmark\"`；室内房间通过 `parentId` 挂在建筑/区域之下；相邻地点用 `connectTo` 连接（系统会自动补全双向连线）。\n\
3. 房间环境描写填 `persistentDesc`，物品/痕迹变化用 `appendDetails`（新增）与 `removeDetails`（移走/清除），确保之后回到旧房间时陈设与留痕完整还原。\n\
4. `characters` 追踪主要角色（含在场 `present: true` 与离场 `present: false`）；衣着分 `outfitOuter`、`outfitInner`、`outfitAccessories`、`outfitCondition`；身体分 `bodyPosture`、`bodyCondition`；物品用 `addInventory`/`removeInventory`；`themeStats` 只写变动键值。\n\
5. `relationships` 记录关键人际关系（`sourceName`、`targetName`、`roleLabel`、`addressTerm`、`affinity`/`trust`/`tension` 整数、`summary`、`addPromises`/`removePromises`）。\n\
6. `scene.addEvents` 仅追加 1~2 条简明客观的本轮关键事件。\n\
7. {theme_hint}\n\n\
## 严格输出 JSON Schema（仅输出单个 JSON 对象，不要输出额外说明）\n\
```json\n\
{{\n\
  \"scene\": {{\n\
    \"timeLabel\": \"可选\",\n\
    \"weatherLabel\": \"可选\",\n\
    \"atmosphere\": \"可选\",\n\
    \"currentLocationId\": \"可选稳定ID如 room_study\",\n\
    \"currentLocationName\": \"当前地点名\",\n\
    \"addEvents\": [{{\"timeLabel\":\"\",\"locationName\":\"\",\"summary\":\"事件摘要\",\"participants\":[\"角色名\"]}}]\n\
  }},\n\
  \"locations\": [{{\n\
    \"id\": \"稳定ID\",\n\
    \"name\": \"地点名\",\n\
    \"parentId\": \"可选上级区域或建筑ID\",\n\
    \"kind\": \"region|building|room|landmark\",\n\
    \"connectTo\": [\"相连地点ID或名称\"],\n\
    \"persistentDesc\": \"长期环境陈设\",\n\
    \"appendDetails\": [\"新增物件或痕迹\"],\n\
    \"removeDetails\": [\"移除的旧痕迹\"],\n\
    \"visited\": true\n\
  }}],\n\
  \"characters\": [{{\n\
    \"id\": \"可选稳定ID\",\n\
    \"name\": \"角色名\",\n\
    \"present\": true,\n\
    \"locationId\": \"可选\",\n\
    \"locationName\": \"所在地点名\",\n\
    \"mood\": \"当下心境\",\n\
    \"outfitOuter\": \"外装\",\n\
    \"outfitInner\": \"内着\",\n\
    \"outfitAccessories\": \"配饰鞋袜\",\n\
    \"outfitCondition\": \"衣物状态\",\n\
    \"bodyPosture\": \"体态动作神情\",\n\
    \"bodyCondition\": \"身体状态细节\",\n\
    \"addInventory\": [\"新获得物品\"],\n\
    \"removeInventory\": [\"消耗或移出物品\"],\n\
    \"themeStats\": {{\"键\": \"值\"}}\n\
  }}],\n\
  \"relationships\": [{{\n\
    \"sourceName\": \"角色A\",\n\
    \"targetName\": \"角色B\",\n\
    \"roleLabel\": \"关系标签\",\n\
    \"addressTerm\": \"称呼\",\n\
    \"affinity\": 60,\n\
    \"trust\": 60,\n\
    \"tension\": 20,\n\
    \"summary\": \"简短关系现状\",\n\
    \"addPromises\": [\"新增约定或矛盾\"],\n\
    \"removePromises\": [\"已履约或解除项\"]\n\
  }}]\n\
}}\n\
```"
    );

    let mut user_sections = Vec::new();
    let card_desc: String = card.description.chars().take(1200).collect();
    user_sections.push(format!(
        "### 主角与玩家\n- 角色卡：{}\n- 玩家：{}\n- 简介摘要：{}",
        card.name,
        persona.name,
        if card_desc.trim().is_empty() {
            "（无）"
        } else {
            card_desc.trim()
        }
    ));

    if !current_state.is_empty_world() {
        if let Ok(snapshot_json) = serde_json::to_string(current_state) {
            let capped: String = snapshot_json.chars().take(4800).collect();
            user_sections.push(format!(
                "### 当前已有世界状态快照（请沿用已有地点/角色 ID，仅输出增量改动）\n```json\n{capped}\n```"
            ));
        }
    }

    user_sections.push(format!(
        "### 最新增量剧情（共 {} 幕）\n{}",
        incremental_turns.len(),
        incremental_turns.join("\n\n")
    ));

    vec![
        json!({ "role": "system", "content": sys_prompt }),
        json!({ "role": "user", "content": user_sections.join("\n\n") }),
    ]
}

fn is_unsupported_stream_err(err: &AppError) -> bool {
    if matches!(err, AppError::Unsupported(_)) {
        return true;
    }
    let lower = err.to_string().to_ascii_lowercase();
    lower.contains("stream")
        && (lower.contains("unsupported")
            || lower.contains("not support")
            || lower.contains("invalid_request")
            || lower.contains("disabled"))
}

async fn call_universal_llm_streaming_with_timeout(
    client: &crate::infra::providers::openai_compat_client::OpenAiCompatClient,
    model_name: &str,
    messages: &[Value],
    sampling: &crate::domain::stage::SamplingParams,
) -> Result<String> {
    let fut = async {
        match client
            .chat_raw_messages_stream(model_name, messages, Some(sampling), None)
            .await
        {
            Ok(mut stream) => {
                let mut acc = String::new();
                while let Some(item) = stream.next().await {
                    match item {
                        Ok(delta) => acc.push_str(&delta),
                        Err(err) => return Err(err),
                    }
                }
                Ok(acc)
            }
            Err(err) if is_unsupported_stream_err(&err) => client
                .chat_raw_messages_once(model_name, messages, Some(sampling), None)
                .await
                .map(|r| r.content),
            Err(err) => Err(err),
        }
    };

    tokio::time::timeout(
        std::time::Duration::from_secs(UNIVERSAL_STREAM_TIMEOUT_SECS),
        fut,
    )
    .await
    .map_err(|_| {
        AppError::Other(format!(
            "通用世界状态推演请求超时（{UNIVERSAL_STREAM_TIMEOUT_SECS}s）。"
        ))
    })?
}

fn validate_universal_sidecar_output(raw: &str) -> Result<String> {
    let sanitized = sanitize_output(raw, SanitizeProfile::SidecarStructured);
    if let Some(err_kind) = sanitized.proxy_error {
        return Err(AppError::Other(err_kind.sidecar_message_for("通用状态栏")));
    }
    if sanitized.clean_text.trim().is_empty() {
        return Err(AppError::Other("通用世界状态旁路模型返回空内容。".into()));
    }
    Ok(sanitized.clean_text)
}

fn emit_universal_state_event(
    event_bus: &EventBus,
    session_id: &str,
    status: &str,
    node_id: Option<&str>,
    error: Option<&str>,
) {
    let mut payload = json!({
        "domain": "theater",
        "event": "universal_state_updated",
        "sessionId": session_id,
        "status": status,
    });
    if let Some(obj) = payload.as_object_mut() {
        if let Some(nid) = node_id.filter(|s| !s.trim().is_empty()) {
            obj.insert("nodeId".into(), json!(nid));
        }
        if let Some(err) = error.filter(|s| !s.trim().is_empty()) {
            obj.insert("error".into(), json!(err));
        }
    }
    emit_theater_event(
        event_bus,
        EventKind::OutputDelta,
        OperationStatus::Delta,
        payload,
    );
}

impl TheaterManager {
    #[allow(clippy::too_many_arguments)]
    pub fn update_universal_status(
        &self,
        session_id: &str,
        enabled: Option<bool>,
        theme: Option<TheaterUniversalTheme>,
        update_mode: Option<TheaterUniversalStatusUpdateMode>,
        provider_override: Option<Option<String>>,
        model_override: Option<Option<String>>,
        inject_d2_projection: Option<bool>,
        state_override: Option<TheaterUniversalWorldState>,
    ) -> Result<TheaterSession> {
        self.update_universal_status_with_map_image(
            session_id,
            enabled,
            theme,
            update_mode,
            provider_override,
            model_override,
            inject_d2_projection,
            None,
            state_override,
            None,
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn update_universal_status_with_map_image(
        &self,
        session_id: &str,
        enabled: Option<bool>,
        theme: Option<TheaterUniversalTheme>,
        update_mode: Option<TheaterUniversalStatusUpdateMode>,
        provider_override: Option<Option<String>>,
        model_override: Option<Option<String>>,
        inject_d2_projection: Option<bool>,
        custom_map_image_path: Option<Option<String>>,
        state_override: Option<TheaterUniversalWorldState>,
        target_node_id: Option<&str>,
    ) -> Result<TheaterSession> {
        let mut catalog = self.lock_catalog();
        let (card_id, cfg, cloned) = {
            let target = catalog
                .sessions
                .get_mut(session_id)
                .ok_or_else(|| {
                    AppError::NotFound(format!("Theater session '{session_id}' not found"))
                })?;
            let card_id = target.card_id.clone();
            target.ensure_story_tree();

            let mut cfg = target
                .universal_status_config
                .clone()
                .unwrap_or_default();
            if let Some(flag) = enabled {
                cfg.enabled = flag;
            }
            if let Some(next_theme) = theme {
                cfg.theme = next_theme;
            }
            if let Some(mode) = update_mode {
                cfg.update_mode = mode;
            }
            if let Some(prov) = provider_override {
                cfg.provider_override = prov
                    .map(|s| s.trim().to_string())
                    .filter(|s| !s.is_empty());
            }
            if let Some(model) = model_override {
                cfg.model_override = model
                    .map(|s| s.trim().to_string())
                    .filter(|s| !s.is_empty());
            }
            if let Some(inject) = inject_d2_projection {
                cfg.inject_d2_projection = inject;
            }
            if let Some(map_img) = custom_map_image_path {
                cfg.custom_map_image_path = map_img
                    .map(|s| s.trim().to_string())
                    .filter(|s| !s.is_empty());
            }
            target.universal_status_config = Some(cfg.clone());

            if let Some(mut next_state) = state_override {
                let leaf_id = target_node_id
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(ToOwned::to_owned)
                    .or_else(|| target.active_leaf_id.clone())
                    .unwrap_or_else(|| "__root__".to_string());
                next_state.last_updated_at = Some(unix_now_secs());
                next_state.last_error = None;
                target.set_branch_universal_state(&leaf_id, next_state);
            }

            target.updated_at = Utc::now().to_rfc3339();
            (card_id, cfg, target.clone())
        };
        catalog.card_universal_status_prefs.insert(card_id, cfg);
        self.save_session_and_meta(&mut catalog, session_id)?;
        Ok(cloned)
    }

    fn resolve_universal_status_client_and_model(
        session: &TheaterSession,
        status_cfg: &TheaterUniversalStatusConfig,
        config: &RuntimeConfig,
    ) -> Result<(
        crate::infra::providers::openai_compat_client::OpenAiCompatClient,
        String,
        String,
    )> {
        let clients = build_clients(config);
        if let Some(prov) = status_cfg
            .provider_override
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            if let Some(client) = clients.get(prov) {
                let model = status_cfg
                    .model_override
                    .as_deref()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(ToOwned::to_owned)
                    .unwrap_or_else(|| config.reason_primary.model.clone());
                return Ok((client.clone(), prov.to_string(), model));
            }
        }
        let dedicated_provider = session
            .compaction
            .summary_provider
            .as_deref()
            .map(str::trim)
            .filter(|p| !p.is_empty() && clients.contains_key(*p));
        let dedicated_model = session
            .compaction
            .summary_model
            .as_deref()
            .map(str::trim)
            .filter(|m| !m.is_empty());
        if let (Some(p), Some(m)) = (dedicated_provider, dedicated_model) {
            if let Some(client) = clients.get(p).cloned() {
                return Ok((client, p.to_string(), m.to_string()));
            }
        }
        let (client, model) = Self::resolve_summary_client_and_model(session, config)?;
        let provider = session
            .provider_override
            .as_deref()
            .map(str::trim)
            .filter(|p| !p.is_empty() && clients.contains_key(*p))
            .unwrap_or(config.reason_primary.provider.as_str())
            .to_string();
        Ok((client, provider, model))
    }

    async fn invoke_universal_status_llm(
        session: &TheaterSession,
        config: &RuntimeConfig,
        primary_client: &crate::infra::providers::openai_compat_client::OpenAiCompatClient,
        primary_provider: &str,
        primary_model: &str,
        messages: &[Value],
        sampling: &crate::domain::stage::SamplingParams,
    ) -> Result<String> {
        let mut last_err: Option<AppError> = None;
        for attempt in 1..=2 {
            match call_universal_llm_streaming_with_timeout(
                primary_client,
                primary_model,
                messages,
                sampling,
            )
            .await
            .and_then(|raw| validate_universal_sidecar_output(&raw))
            {
                Ok(clean) => return Ok(clean),
                Err(err) => {
                    tracing::warn!(
                        provider = %primary_provider,
                        model = %primary_model,
                        attempt,
                        "Universal world state sidecar primary attempt failed: {err}"
                    );
                    last_err = Some(err);
                }
            }
        }

        if let Some((fb_client, fb_provider, fb_model)) =
            Self::resolve_fallback_analyzer_client_and_model(
                session,
                config,
                primary_provider,
                primary_model,
            )
        {
            tracing::warn!(
                primary_provider = %primary_provider,
                primary_model = %primary_model,
                fallback_provider = %fb_provider,
                fallback_model = %fb_model,
                "Universal world state sidecar switching to fallback provider/model"
            );
            match call_universal_llm_streaming_with_timeout(
                &fb_client,
                &fb_model,
                messages,
                sampling,
            )
            .await
            .and_then(|raw| validate_universal_sidecar_output(&raw))
            {
                Ok(clean) => return Ok(clean),
                Err(err) => {
                    tracing::warn!(
                        fallback_provider = %fb_provider,
                        fallback_model = %fb_model,
                        "Universal world state sidecar fallback attempt failed: {err}"
                    );
                    last_err = Some(err);
                }
            }
        }

        Err(last_err.unwrap_or_else(|| AppError::Other("通用世界状态推演请求失败。".into())))
    }

    fn persist_universal_state_patch(
        &self,
        session_id: &str,
        resolved_leaf_id: &str,
        patch: Option<&TheaterUniversalStatePatch>,
        now_ts: u64,
        last_error: Option<String>,
        enable_if_unconfigured: bool,
    ) -> Result<(TheaterSession, TheaterUniversalWorldState, usize)> {
        let mut catalog = self.lock_catalog();
        // Guard against deleted branch node while the sidecar LLM was in-flight (clean read first
        // so missing-node early return never leaks a dirty LRU pin).
        if resolved_leaf_id != "__root__" {
            let mut session_check = catalog
                .sessions
                .get_cloned(session_id)
                .ok_or_else(|| {
                    AppError::NotFound(format!("Theater session '{session_id}' not found"))
                })?;
            session_check.ensure_story_tree();
            if !session_check
                .story_nodes
                .iter()
                .any(|n| n.id == resolved_leaf_id)
            {
                let fallback_state = session_check
                    .resolve_branch_universal_state(session_check.active_leaf_id.as_deref());
                return Ok((session_check, fallback_state, 0));
            }
        }
        let target = catalog
            .sessions
            .get_mut(session_id)
            .ok_or_else(|| {
                AppError::NotFound(format!("Theater session '{session_id}' not found"))
            })?;
        target.ensure_story_tree();

        let mut latest_state = target.resolve_branch_universal_state(Some(resolved_leaf_id));
        let mut applied_changes = 0usize;
        if let Some(p) = patch {
            applied_changes = apply_universal_state_patch(&mut latest_state, p, now_ts);
            latest_state.last_analyzed_node_id = Some(resolved_leaf_id.to_string());
            latest_state.last_updated_at = Some(now_ts);
            latest_state.last_error = None;
            if enable_if_unconfigured && target.universal_status_config.is_none() {
                target.universal_status_config = Some(TheaterUniversalStatusConfig {
                    enabled: true,
                    ..Default::default()
                });
            }
        } else {
            latest_state.last_error = last_error.clone();
        }
        target.set_branch_universal_state(resolved_leaf_id, latest_state.clone());

        // Forward-propagate patch onto any descendant node that already has its own
        // `branch_universal_states` snapshot (e.g. concurrent manual edit on a newer turn)
        // while keeping sibling branches 100% isolated.
        if let Some(p) = patch {
            if target.branch_universal_states.len() > 1 {
                for cid in target.descendant_ids_of(resolved_leaf_id) {
                    if let Some(desc_state) = target.branch_universal_states.get_mut(&cid) {
                        let _ = apply_universal_state_patch(desc_state, p, now_ts);
                        desc_state.last_error = None;
                    }
                }
            }
        }

        target.updated_at = Utc::now().to_rfc3339();
        let cloned = target.clone();
        self.save_single_session(&mut catalog, session_id)?;
        Ok((cloned, latest_state, applied_changes))
    }

    /// Collect incremental active-branch turns after `last_analyzed_node_id`, run the
    /// resilient streaming sidecar LLM to produce a compact `TheaterUniversalStatePatch`,
    /// apply it non-destructively to the locked target branch node, persist, and emit
    /// `universal_state_updated` (`"running"` -> `"done"` / `"error"`).
    pub async fn run_universal_status_for_node(
        &self,
        session_id: &str,
        target_node_id: Option<&str>,
        config: &RuntimeConfig,
        event_bus: &EventBus,
    ) -> Result<Value> {
        self.run_universal_status_for_node_inner(
            session_id,
            target_node_id,
            true,
            config,
            event_bus,
        )
        .await
    }

    async fn run_universal_status_for_node_inner(
        &self,
        session_id: &str,
        target_node_id: Option<&str>,
        allow_rescan_same_leaf: bool,
        config: &RuntimeConfig,
        event_bus: &EventBus,
    ) -> Result<Value> {
        {
            let mut active = self
                .analyzing_universal_sessions
                .lock()
                .unwrap_or_else(|e| e.into_inner());
            if !active.insert(session_id.to_string()) {
                return Err(AppError::Other("当前篇章正在推演通用世界状态，请稍候。".into()));
            }
        }
        struct UniversalGuard<'a> {
            set: &'a Mutex<std::collections::HashSet<String>>,
            id: String,
        }
        impl Drop for UniversalGuard<'_> {
            fn drop(&mut self) {
                let mut active = self.set.lock().unwrap_or_else(|e| e.into_inner());
                active.remove(&self.id);
            }
        }
        let _guard = UniversalGuard {
            set: &self.analyzing_universal_sessions,
            id: session_id.to_string(),
        };

        let (
            session,
            card,
            persona,
            preset_framing,
            worldbooks,
            leaf_id,
            status_cfg,
            current_state,
        ) = {
            let mut catalog = self.lock_catalog();
            let (leaf_id, current_state, status_cfg, session_clone) = {
                let mut session = catalog
                    .sessions
                    .get_cloned(session_id)
                    .ok_or_else(|| {
                        AppError::NotFound(format!("Theater session '{session_id}' not found"))
                    })?;
                session.ensure_story_tree();
                let leaf_id = target_node_id
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(ToOwned::to_owned)
                    .or_else(|| session.active_leaf_id.clone());
                let current_state = session.resolve_branch_universal_state(leaf_id.as_deref());
                let status_cfg = session
                    .universal_status_config
                    .clone()
                    .unwrap_or_default();
                (leaf_id, current_state, status_cfg, session)
            };
            let card = catalog
                .cards
                .get_cloned(&session_clone.card_id)
                .ok_or_else(|| AppError::NotFound("Theater card missing".into()))?;
            let persona = resolve_effective_persona(&catalog, Some(&session_clone));
            let preset_framing =
                resolve_sidecar_preset_framing(&catalog, &session_clone, &card, &persona);
            let worldbooks = collect_active_worldbooks(&catalog, &session_clone, Some(&card));
            (
                session_clone,
                card,
                persona,
                preset_framing,
                worldbooks,
                leaf_id,
                status_cfg,
                current_state,
            )
        };

        let branch_nodes = session.path_node_refs(leaf_id.as_deref());
        if branch_nodes.is_empty() {
            return Err(AppError::Parse("当前篇章尚无可供采集世界状态的剧情节点。".into()));
        }
        let resolved_leaf_id = leaf_id.unwrap_or_else(|| branch_nodes.last().unwrap().id.clone());

        // When manually triggered on an already-analyzed leaf, re-scan recent window so
        // manual "更新状态" always refreshes cleanly.
        let raw_bookmark = current_state.last_analyzed_node_id.as_deref();
        let effective_bookmark =
            if allow_rescan_same_leaf && raw_bookmark == Some(resolved_leaf_id.as_str()) {
                None
            } else {
                raw_bookmark
            };

        let incremental_turns = collect_universal_incremental_turns(
            &branch_nodes,
            effective_bookmark,
            &card.name,
            &persona.name,
        );
        if incremental_turns.is_empty() {
            return Ok(json!({
                "ok": true,
                "session": serialize_session_for_ipc(&session)?,
                "worldState": current_state,
                "appliedChanges": 0,
            }));
        }

        let (client, primary_provider, model_name) =
            match Self::resolve_universal_status_client_and_model(&session, &status_cfg, config) {
                Ok(triple) => triple,
                Err(err) => {
                    let msg = err.to_string();
                    let _ = self.persist_universal_state_patch(
                        session_id,
                        &resolved_leaf_id,
                        None,
                        unix_now_secs(),
                        Some(msg.clone()),
                        false,
                    );
                    emit_universal_state_event(
                        event_bus,
                        session_id,
                        "error",
                        Some(&resolved_leaf_id),
                        Some(&msg),
                    );
                    return Err(err);
                }
            };

        emit_universal_state_event(
            event_bus,
            session_id,
            "running",
            Some(&resolved_leaf_id),
            None,
        );

        let resolved_theme = resolve_card_theme(&status_cfg, &card, &worldbooks);
        let mut messages = build_universal_state_messages(
            resolved_theme,
            &card,
            &persona,
            &current_state,
            &incremental_turns,
        );
        apply_sidecar_preset_framing(&mut messages, &preset_framing);
        let mut sampling = crate::domain::stage::SamplingParams::default();
        sampling.temperature = Some(0.25);
        sampling.max_tokens = Some(2400);

        let clean_text = match Self::invoke_universal_status_llm(
            &session,
            config,
            &client,
            &primary_provider,
            &model_name,
            &messages,
            &sampling,
        )
        .await
        {
            Ok(text) => text,
            Err(err) => {
                let msg = err.to_string();
                let _ = self.persist_universal_state_patch(
                    session_id,
                    &resolved_leaf_id,
                    None,
                    unix_now_secs(),
                    Some(msg.clone()),
                    false,
                );
                emit_universal_state_event(
                    event_bus,
                    session_id,
                    "error",
                    Some(&resolved_leaf_id),
                    Some(&msg),
                );
                return Err(err);
            }
        };

        let patch = match parse_universal_state_patch(&clean_text) {
            Ok(p) => p,
            Err(err_msg) => {
                let _ = self.persist_universal_state_patch(
                    session_id,
                    &resolved_leaf_id,
                    None,
                    unix_now_secs(),
                    Some(err_msg.clone()),
                    false,
                );
                emit_universal_state_event(
                    event_bus,
                    session_id,
                    "error",
                    Some(&resolved_leaf_id),
                    Some(&err_msg),
                );
                return Err(AppError::Parse(err_msg));
            }
        };

        let now_ts = unix_now_secs();
        let (updated_session, persisted_state, applied_changes) = self
            .persist_universal_state_patch(
                session_id,
                &resolved_leaf_id,
                Some(&patch),
                now_ts,
                None,
                allow_rescan_same_leaf,
            )?;

        emit_universal_state_event(
            event_bus,
            session_id,
            "done",
            Some(&resolved_leaf_id),
            None,
        );

        Ok(json!({
            "ok": true,
            "session": serialize_session_for_ipc(&updated_session)?,
            "worldState": persisted_state,
            "appliedChanges": applied_changes,
        }))
    }

    /// Fire-and-forget post-turn background Universal World State refresh serialized
    /// through a bounded per-session FIFO queue (`pending_universal_refresh_nodes`) so
    /// rapid consecutive turns never drop updates.
    pub(super) fn spawn_post_turn_universal_status_refresh(
        self: &Arc<Self>,
        updated_session: &TheaterSession,
        turn_id: &str,
        config: &RuntimeConfig,
        event_bus: &EventBus,
    ) {
        let Some(cfg) = updated_session.universal_status_config.as_ref() else {
            return;
        };
        if !cfg.enabled || cfg.update_mode != TheaterUniversalStatusUpdateMode::Sidecar {
            return;
        }

        let should_spawn = {
            let mut queues = self
                .pending_universal_refresh_nodes
                .lock()
                .unwrap_or_else(|e| e.into_inner());
            memory_ops::enqueue_pending_memory_refresh(
                &mut queues,
                &updated_session.id,
                turn_id,
                PENDING_UNIVERSAL_REFRESH_CAP,
            )
        };
        if !should_spawn {
            return;
        }

        let mgr = Arc::clone(self);
        let sid = updated_session.id.clone();
        let rt_cfg = config.clone();
        let bus = event_bus.clone();
        tokio::spawn(async move {
            struct DrainerPanicGuard<'a> {
                queues:
                    &'a Mutex<std::collections::HashMap<String, std::collections::VecDeque<String>>>,
                session_id: String,
                armed: bool,
            }
            impl Drop for DrainerPanicGuard<'_> {
                fn drop(&mut self) {
                    if self.armed {
                        let mut map = self.queues.lock().unwrap_or_else(|e| e.into_inner());
                        map.remove(&self.session_id);
                    }
                }
            }

            let mut guard = DrainerPanicGuard {
                queues: &mgr.pending_universal_refresh_nodes,
                session_id: sid.clone(),
                armed: true,
            };

            loop {
                let next_tid = {
                    let mut queues = mgr
                        .pending_universal_refresh_nodes
                        .lock()
                        .unwrap_or_else(|e| e.into_inner());
                    memory_ops::pop_next_pending_memory_refresh(&mut queues, &sid)
                };
                let Some(next_tid) = next_tid else {
                    guard.armed = false;
                    break;
                };

                if !mgr.session_has_story_node(&sid, &next_tid) {
                    continue;
                }

                // Wait briefly if a manual universal status run is in-flight for this session
                // rather than dropping this queued turn.
                for _ in 0..300 {
                    let busy = mgr
                        .analyzing_universal_sessions
                        .lock()
                        .unwrap_or_else(|e| e.into_inner())
                        .contains(&sid);
                    if !busy {
                        break;
                    }
                    tokio::time::sleep(std::time::Duration::from_millis(200)).await;
                }

                if !mgr.session_has_story_node(&sid, &next_tid) {
                    continue;
                }

                if let Err(err) = mgr
                    .run_universal_status_for_node_inner(&sid, Some(&next_tid), false, &rt_cfg, &bus)
                    .await
                {
                    tracing::warn!(
                        session_id = %sid,
                        turn_id = %next_tid,
                        "Background universal world state refresh failed: {err}"
                    );
                }
            }
        });
    }
}

#[cfg(test)]
mod runtime_tests {
    use super::*;

    #[test]
    fn universal_status_config_persists_per_card_and_projects_at_d2_when_enabled() {
        let tmp = std::env::temp_dir().join(format!(
            "elaina_univ_rt_test_{}_{}",
            std::process::id(),
            Utc::now().timestamp_nanos_opt().unwrap_or(0)
        ));
        let mgr = TheaterManager::new(&tmp);
        let sess = mgr
            .create_session(BUILTIN_ELAINA_CARD_ID, None, None)
            .expect("create session");
        assert!(sess.universal_status_config.is_none());

        let card = mgr
            .lock_catalog()
            .cards
            .get_cloned(BUILTIN_ELAINA_CARD_ID)
            .expect("builtin card");

        // Disabled / unset -> 0 lorebook hits (zero KV-cache impact).
        assert!(
            build_universal_state_lorebook_hits(&sess, &card, &[], sess.active_leaf_id.as_deref())
                .is_empty()
        );

        // Enable + save world state override on active branch.
        let mut ws = TheaterUniversalWorldState::default();
        let patch = parse_universal_state_patch(
            r#"{
                "scene": { "timeLabel": "黄昏", "currentLocationId": "loc_inn", "currentLocationName": "旅馆大厅" },
                "locations": [{ "id": "loc_inn", "name": "旅馆大厅", "kind": "room", "persistentDesc": "暖黄煤油灯照着木质吧台。" }],
                "characters": [{ "name": "伊蕾娜", "present": true, "outfitOuter": "黑色旅行长袍" }]
            }"#,
        )
        .unwrap();
        apply_universal_state_patch(&mut ws, &patch, 100);

        let updated = mgr
            .update_universal_status(
                &sess.id,
                Some(true),
                Some(TheaterUniversalTheme::Fantasy),
                Some(TheaterUniversalStatusUpdateMode::Sidecar),
                None,
                None,
                Some(true),
                Some(ws),
            )
            .expect("update universal status");

        let hits = build_universal_state_lorebook_hits(
            &updated,
            &card,
            &[],
            updated.active_leaf_id.as_deref(),
        );
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].hit.position, crate::domain::stage::LorebookPosition::AtDepth);
        assert_eq!(hits[0].hit.depth, 2);
        assert_eq!(hits[0].hit.order, 77);
        assert_eq!(hits[0].hit.role, PromptRole::System);
        assert!(hits[0].hit.content.contains("旅馆大厅"));
        assert!(hits[0].hit.content.contains("黑色旅行长袍"));

        // New session for the same card inherits saved `card_universal_status_prefs`.
        let sess2 = mgr
            .create_session(BUILTIN_ELAINA_CARD_ID, None, None)
            .expect("create second session");
        let inherited = sess2
            .universal_status_config
            .expect("should inherit card universal status pref");
        assert!(inherited.enabled);
        assert_eq!(inherited.theme, TheaterUniversalTheme::Fantasy);

        let _ = std::fs::remove_dir_all(&tmp);
    }
}
