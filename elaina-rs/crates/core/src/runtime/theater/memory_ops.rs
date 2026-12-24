//! Theater memory ledger maintenance, sidecar sparks/impersonation, chronicle archiving, and CG generation.

use super::*;

pub(super) fn collect_memory_table_turn_excerpts(
    active_turns: &[TheaterTurn],
    card_name: &str,
    persona_name: &str,
    is_incremental_sidecar: bool,
) -> Vec<String> {
    // Sidecar auto-update only feeds the latest 1-2 turns (with status blocks stripped) alongside
    // the current 6-table snapshot so background token cost stays minimal; manual full rebuild
    // retains the full 24,000-char scan window.
    let max_excerpt_chars = if is_incremental_sidecar { 6_000 } else { 24_000 };
    let max_stage_turns = if is_incremental_sidecar { 2 } else { usize::MAX };
    let mut excerpts: Vec<String> = Vec::new();
    let mut used_chars = 0usize;
    let mut stage_turns_seen = 0usize;
    for turn in active_turns.iter().rev() {
        if turn.role == "stage" {
            if stage_turns_seen >= max_stage_turns {
                break;
            }
            stage_turns_seen += 1;
        }
        let line = if turn.role == "user" {
            turn.user_input
                .as_deref()
                .map(|u| format!("【{persona_name}】{}", u.trim()))
                .unwrap_or_default()
        } else {
            let text = turn
                .beats
                .iter()
                .map(|b| strip_status_blocks_for_prompt(b.display_text.trim()))
                .filter(|s| !s.is_empty())
                .collect::<Vec<_>>()
                .join("\n");
            if text.is_empty() {
                String::new()
            } else {
                format!("【{card_name}】{text}")
            }
        };
        if line.is_empty() {
            continue;
        }
        let len = line.chars().count();
        if !excerpts.is_empty() && used_chars + len > max_excerpt_chars {
            break;
        }
        used_chars += len;
        excerpts.push(line);
    }
    excerpts.reverse();
    excerpts
}

impl TheaterManager {
    /// One-click AI distillation of the active story branch into `session.story_summary`.
    /// Never called automatically behind the user's back.
    pub fn update_memory_tables(
        &self,
        session_id: &str,
        tables: Option<Vec<TheaterMemoryTable>>,
        enabled: Option<bool>,
        auto_extract: Option<bool>,
        update_mode: Option<TheaterMemoryTableUpdateMode>,
        init_default: bool,
        upgrade_template: bool,
    ) -> Result<TheaterSession> {
        let mut catalog = self.lock_catalog();
        let target = catalog
            .sessions
            .iter_mut()
            .find(|s| s.id == session_id)
            .ok_or_else(|| AppError::NotFound(format!("Theater session '{session_id}' not found")))?;
        target.ensure_story_tree();
        if init_default {
            target.memory_tables = default_theater_memory_tables();
        } else if upgrade_template {
            target.memory_tables = upgrade_memory_tables_to_six_sheet_template(&target.memory_tables);
        } else if let Some(next_tables) = tables {
            target.memory_tables = next_tables;
        }
        if let Some(flag) = enabled {
            target.memory_table_enabled = flag;
            if flag && target.memory_tables.is_empty() {
                target.memory_tables = default_theater_memory_tables();
            }
        }
        if let Some(mode) = update_mode {
            target.memory_table_update_mode = mode;
            target.memory_table_auto_extract = mode != TheaterMemoryTableUpdateMode::Manual;
        } else if let Some(auto) = auto_extract {
            target.memory_table_auto_extract = auto;
            if !auto {
                target.memory_table_update_mode = TheaterMemoryTableUpdateMode::Manual;
            } else if target.memory_table_update_mode == TheaterMemoryTableUpdateMode::Manual {
                target.memory_table_update_mode = TheaterMemoryTableUpdateMode::Sidecar;
            }
        }
        // Keep the active leaf node snapshot synchronized so manual/backfill edits stay branch-bound.
        if let Some(leaf_id) = target.active_leaf_id.clone() {
            if let Some(node) = target.story_nodes.iter_mut().find(|n| n.id == leaf_id) {
                node.memory_tables = Some(target.memory_tables.clone());
            }
        }
        target.updated_at = Utc::now().to_rfc3339();
        let cloned = target.clone();
        self.save_catalog(&catalog)?;
        Ok(cloned)
    }

    /// Use the summary/sidecar (or primary) LLM to distill recent active-branch chapters into
    /// incremental row updates for the session's structured Memory Ledger.
    pub async fn refresh_memory_tables(
        &self,
        session_id: &str,
        config: &RuntimeConfig,
    ) -> Result<Value> {
        self.refresh_memory_tables_for_node(session_id, None, config)
            .await
    }

    /// Branch-safe sidecar Memory Ledger sync. When `target_node_id` is supplied (post-turn
    /// background mode), updates that node's snapshot directly and only refreshes session-level
    /// `memory_tables` if the user is still on that branch.
    pub async fn refresh_memory_tables_for_node(
        &self,
        session_id: &str,
        target_node_id: Option<&str>,
        config: &RuntimeConfig,
    ) -> Result<Value> {
        {
            let mut active = self
                .refreshing_memory_sessions
                .lock()
                .unwrap_or_else(|e| e.into_inner());
            if !active.insert(session_id.to_string()) {
                return Err(AppError::Other("当前篇章正在同步记忆表册，请稍候。".into()));
            }
        }
        struct RefreshGuard<'a> {
            set: &'a Mutex<std::collections::HashSet<String>>,
            id: String,
        }
        impl Drop for RefreshGuard<'_> {
            fn drop(&mut self) {
                let mut active = self.set.lock().unwrap_or_else(|e| e.into_inner());
                active.remove(&self.id);
            }
        }
        let _guard = RefreshGuard {
            set: &self.refreshing_memory_sessions,
            id: session_id.to_string(),
        };

        let (session, card, persona, active_turns, resolved_leaf_id, base_tables_opt) = {
            let mut catalog = self.lock_catalog();
            let session = catalog
                .sessions
                .iter_mut()
                .find(|s| s.id == session_id)
                .ok_or_else(|| {
                    AppError::NotFound(format!("Theater session '{session_id}' not found"))
                })?;
            session.ensure_story_tree();
            let leaf_id = target_node_id
                .map(ToOwned::to_owned)
                .or_else(|| session.active_leaf_id.clone());
            let active_turns = session.turns_for_node_path(leaf_id.as_deref());
            let branch_tables = session.resolve_branch_memory_tables(leaf_id.as_deref());
            let session_clone = session.clone();
            let card = catalog
                .cards
                .iter()
                .find(|c| c.id == session_clone.card_id)
                .cloned()
                .ok_or_else(|| AppError::NotFound("Theater card missing".into()))?;
            let persona = resolve_effective_persona(&catalog, Some(&session_clone));
            (session_clone, card, persona, active_turns, leaf_id, branch_tables)
        };

        let mut base_tables = if base_tables_opt.is_empty() {
            default_theater_memory_tables()
        } else {
            base_tables_opt
        };

        let excerpts = collect_memory_table_turn_excerpts(
            &active_turns,
            &card.name,
            &persona.name,
            target_node_id.is_some(),
        );
        if excerpts.is_empty() {
            return Err(AppError::Parse("当前篇章尚无可供梳理的剧情正文。".into()));
        }

        let (client, model_name) = Self::resolve_summary_client_and_model(&session, config)?;
        let messages = build_memory_table_backfill_messages(
            &base_tables,
            &excerpts,
            &card.name,
            &persona.name,
        );
        let summary_thinking = if matches!(
            client.api_type(),
            crate::infra::loader::config::ProviderApiType::Gemini
                | crate::infra::loader::config::ProviderApiType::VertexAi
        ) {
            None
        } else {
            Some("off")
        };
        let mut ledger_sampling = crate::domain::stage::SamplingParams::default();
        ledger_sampling.temperature = Some(0.25);
        ledger_sampling.max_tokens = Some(2048);
        let raw_reply = client
            .chat_raw_messages_once(
                &model_name,
                &messages,
                Some(&ledger_sampling),
                summary_thinking,
            )
            .await?;
        let (cleaned_reply, _) = extract_thinking_blocks(&raw_reply.content);
        let mut applied_ops = 0usize;
        apply_memory_table_json_body(&cleaned_reply, &mut base_tables, &mut applied_ops);

        let updated_session = if let Some(tid) = target_node_id {
            let mut catalog = self.lock_catalog();
            let target = catalog
                .sessions
                .iter_mut()
                .find(|s| s.id == session_id)
                .ok_or_else(|| {
                    AppError::NotFound(format!("Theater session '{session_id}' not found"))
                })?;
            if let Some(node) = target.story_nodes.iter_mut().find(|n| n.id == tid) {
                node.memory_tables = Some(base_tables.clone());
            }
            if target.active_leaf_id.as_deref() == Some(tid) {
                target.memory_tables = base_tables;
            }
            target.updated_at = Utc::now().to_rfc3339();
            let cloned = target.clone();
            self.save_catalog(&catalog)?;
            cloned
        } else {
            let _ = resolved_leaf_id;
            self.update_memory_tables(
                session_id,
                Some(base_tables),
                Some(true),
                None,
                None,
                false,
                false,
            )?
        };
        Ok(json!({
            "session": updated_session,
            "appliedOps": applied_ops,
        }))
    }

    /// Spawn optional fire-and-forget post-turn maintenance tasks:
    /// 1) Zero-intrusion Sidecar memory-table sync (when enabled & mode == Sidecar).
    /// 2) Auto-archive batch + automatic `small` -> `grand` chronicle consolidation (when enabled).
    pub(super) fn spawn_post_turn_memory_maintenance(
        self: &Arc<Self>,
        updated_session: &TheaterSession,
        turn_id: &str,
        config: &RuntimeConfig,
        event_bus: &EventBus,
    ) {
        if updated_session.memory_table_enabled
            && updated_session.effective_memory_table_mode()
                == TheaterMemoryTableUpdateMode::Sidecar
        {
            let mgr = Arc::clone(self);
            let sid = updated_session.id.clone();
            let tid = turn_id.to_string();
            let cfg = config.clone();
            let bus = event_bus.clone();
            tokio::spawn(async move {
                if let Ok(val) = mgr
                    .refresh_memory_tables_for_node(&sid, Some(&tid), &cfg)
                    .await
                {
                    let ops = val.get("appliedOps").and_then(Value::as_u64).unwrap_or(0);
                    if ops > 0 {
                        emit_theater_event(
                            &bus,
                            EventKind::OutputDelta,
                            OperationStatus::Delta,
                            json!({
                                "domain": "theater",
                                "event": "memory_tables_updated",
                                "sessionId": sid,
                                "turnId": tid,
                                "appliedOps": ops,
                            }),
                        );
                    }
                }
            });
        }

        if updated_session.compaction.auto_archive_enabled {
            let path_nodes =
                updated_session.path_to_node(updated_session.active_leaf_id.as_deref());
            let ordered_ids: Vec<&str> = path_nodes.iter().map(|n| n.id.as_str()).collect();
            let hidden = updated_session.hidden_node_ids_for_stage_order(&ordered_ids);
            let unarchived_count = path_nodes
                .iter()
                .filter(|n| !hidden.contains(n.id.as_str()))
                .count();
            let trigger_threshold = updated_session
                .compaction
                .keep_recent_raw_chapters
                .saturating_add(updated_session.compaction.archive_batch_size);
            if unarchived_count >= trigger_threshold {
                let mgr = Arc::clone(self);
                let sid = updated_session.id.clone();
                let cfg = config.clone();
                let bus = event_bus.clone();
                let consolidate_threshold =
                    updated_session.compaction.auto_consolidate_threshold.max(2);
                tokio::spawn(async move {
                    if let Ok(val) = mgr.archive_batch(&sid, None, None, &cfg).await {
                        emit_theater_event(
                            &bus,
                            EventKind::OutputDelta,
                            OperationStatus::Delta,
                            json!({
                                "domain": "theater",
                                "event": "chronicle_archived",
                                "sessionId": sid,
                                "entry": val.get("entry").cloned().unwrap_or(Value::Null),
                            }),
                        );
                        // Auto-roll small chronicles into a grand arc when threshold is reached.
                        let small_count = val
                            .get("session")
                            .and_then(|s| serde_json::from_value::<TheaterSession>(s.clone()).ok())
                            .map(|s| {
                                let pnodes = s.path_to_node(s.active_leaf_id.as_deref());
                                let nset: std::collections::HashSet<&str> =
                                    pnodes.iter().map(|n| n.id.as_str()).collect();
                                s.active_chronicles_for_nodes(&nset)
                                    .into_iter()
                                    .filter(|c| c.tier == "small")
                                    .count()
                            })
                            .unwrap_or(0);
                        if small_count >= consolidate_threshold {
                            if let Ok(grand_val) = mgr.consolidate_chronicles(&sid, &cfg).await {
                                emit_theater_event(
                                    &bus,
                                    EventKind::OutputDelta,
                                    OperationStatus::Delta,
                                    json!({
                                        "domain": "theater",
                                        "event": "chronicle_consolidated",
                                        "sessionId": sid,
                                        "entry": grand_val.get("entry").cloned().unwrap_or(Value::Null),
                                    }),
                                );
                            }
                        }
                    }
                });
            }
        }
    }
    /// Draft an in-character `{{user}}` reply / action into the composer (Impersonate).
    pub async fn impersonate_reply(
        &self,
        session_id: &str,
        hint: Option<&str>,
        config: &RuntimeConfig,
        local_e5: LocalE5Embedder,
        repo: &Arc<dyn MemoryRepo>,
    ) -> Result<Value> {
        let (
            session,
            card,
            preset,
            persona,
            worldbooks,
            global_regex,
            mut global_vars,
            _inject_typography_guide,
            context_turns,
        ) = {
            let mut catalog = self.lock_catalog();
            let session = catalog
                .sessions
                .iter_mut()
                .find(|s| s.id == session_id)
                .ok_or_else(|| {
                    AppError::NotFound(format!("Theater session '{session_id}' not found"))
                })?;
            session.ensure_story_tree();
            let context_turns = session.turns_for_node_path(session.active_leaf_id.as_deref());
            let session_clone = session.clone();
            let card = catalog
                .cards
                .iter()
                .find(|c| c.id == session_clone.card_id)
                .cloned()
                .ok_or_else(|| AppError::NotFound("Theater card missing".into()))?;
            let base_preset = resolve_effective_preset(&catalog, &session_clone, &card);
            let eff_prov = session_clone
                .provider_override
                .as_deref()
                .filter(|p| !p.trim().is_empty())
                .unwrap_or(config.reason_primary.provider.as_str());
            let eff_mod = session_clone
                .model_override
                .as_deref()
                .filter(|m| !m.trim().is_empty())
                .unwrap_or(config.reason_primary.model.as_str());
            let preset = resolve_model_profile(&catalog, eff_prov, eff_mod)
                .map(|prof| apply_model_profile_to_preset(&base_preset, &prof))
                .unwrap_or(base_preset);
            let persona = resolve_effective_persona(&catalog, Some(&session_clone));
            let active_wbs = collect_active_worldbooks(&catalog, &session_clone, Some(&card));
            (
                session_clone,
                card,
                preset,
                persona,
                active_wbs,
                catalog.regex_scripts.clone(),
                catalog.global_vars.clone(),
                catalog.inject_typography_guide,
                context_turns,
            )
        };

        let hint_clean = hint.map(str::trim).filter(|s| !s.is_empty());
        let user_directive = match hint_clean {
            Some(h) => format!(
                "【替玩家代写下一句发言/行动】请完全站在玩家角色「{}」的第一人称或动作视角，结合前文剧情与下列意图提示，写出一段自然贴合人设的回复或行动（80~220字）：\n意图提示：{h}\n要求：直接输出玩家要说的话与动作描写，不要输出任何状态栏、思维链、舞台标签或元解释。",
                persona.name
            ),
            None => format!(
                "【替玩家代写下一句发言/行动】请完全站在玩家角色「{}」的视角，紧接上一幕剧情，写出一段自然、生动、推动剧情发展的回复或行动（80~220字）。直接输出玩家正文，不要输出任何状态栏、思维链、舞台标签或元解释。",
                persona.name
            ),
        };

        let mut local_vars = session.resolve_branch_variables(session.active_leaf_id.as_deref());
        let branch_memory_tables =
            session.resolve_branch_memory_tables(session.active_leaf_id.as_deref());
        let mut lorebook_state =
            session.resolve_branch_lorebook_state(session.active_leaf_id.as_deref());
        let mut assembled = build_turn_assembly(
            &session,
            &card,
            &preset,
            &persona,
            &worldbooks,
            &global_regex,
            &context_turns,
            &branch_memory_tables,
            &user_directive,
            None,
            "impersonate",
            false,
            &[],
            config,
            local_e5,
            &self.lorebook_embedding_cache,
            &self.history_embedding_cache,
            repo,
            &mut local_vars,
            &mut global_vars,
            &mut lorebook_state,
        )
        .await;

        // Strip trailing assistant prefill if present so the model writes cleanly as {{user}}
        if !assembled.prefill_prefix.is_empty()
            && assembled
                .messages
                .last()
                .and_then(|m| m.get("role"))
                .and_then(Value::as_str)
                == Some("assistant")
        {
            assembled.messages.pop();
        }

        let clients = build_clients(config);
        let eff_provider = session
            .provider_override
            .as_deref()
            .filter(|p| !p.trim().is_empty() && clients.contains_key(*p))
            .unwrap_or(config.reason_primary.provider.as_str())
            .to_string();
        let eff_model = session
            .model_override
            .as_deref()
            .filter(|m| !m.trim().is_empty())
            .unwrap_or(config.reason_primary.model.as_str())
            .to_string();
        let client = clients
            .get(&eff_provider)
            .ok_or_else(|| AppError::Config("请先在设置中配置可用推理模型后再使用替我发言。".into()))?;
        let thinking = if matches!(
            client.api_type(),
            crate::infra::loader::config::ProviderApiType::Gemini
                | crate::infra::loader::config::ProviderApiType::VertexAi
        ) {
            None
        } else {
            Some("off")
        };
        let raw_reply = client
            .chat_raw_messages_once(&eff_model, &assembled.messages, None, thinking)
            .await?;
        let draft = strip_direct_narrative_tags_for_stream(&raw_reply.content)
            .trim()
            .to_string();
        if draft.is_empty() {
            return Err(AppError::Parse("模型未能生成有效的代写草稿，请重试。".into()));
        }
        Ok(json!({ "draft": draft }))
    }

    /// Generate 3–4 plot-grounded continuation sparks via the lightweight sidecar/summary
    /// model (falling back to the active model) without polluting the main story Prompt Cache,
    /// and persist them onto the target story node.
    pub async fn generate_sparks(
        &self,
        session_id: &str,
        node_id: Option<&str>,
        style_hint: Option<&str>,
        config: &RuntimeConfig,
    ) -> Result<Value> {
        let (session, card, persona, active_turns, resolved_node_id) = {
            let mut catalog = self.lock_catalog();
            let session = catalog
                .sessions
                .iter_mut()
                .find(|s| s.id == session_id)
                .ok_or_else(|| {
                    AppError::NotFound(format!("Theater session '{session_id}' not found"))
                })?;
            session.ensure_story_tree();
            let target_nid = node_id
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(ToOwned::to_owned)
                .or_else(|| session.active_leaf_id.clone());
            let turns = session.turns_for_node_path(target_nid.as_deref());
            let session_clone = session.clone();
            let card = catalog
                .cards
                .iter()
                .find(|c| c.id == session_clone.card_id)
                .cloned()
                .ok_or_else(|| AppError::NotFound("Theater card missing".into()))?;
            let persona = resolve_effective_persona(&catalog, Some(&session_clone));
            (session_clone, card, persona, turns, target_nid)
        };

        if active_turns.is_empty() {
            return Err(AppError::Parse("当前篇章尚无正文可供生成续写灵感。".into()));
        }

        let clients = build_clients(config);
        let summary_provider = session
            .compaction
            .summary_provider
            .as_deref()
            .map(str::trim)
            .filter(|p| !p.is_empty() && clients.contains_key(*p));
        let summary_model = session
            .compaction
            .summary_model
            .as_deref()
            .map(str::trim)
            .filter(|m| !m.is_empty());

        let (eff_provider, eff_model) = match (summary_provider, summary_model) {
            (Some(p), Some(m)) => (p.to_string(), m.to_string()),
            _ => {
                let p = session
                    .provider_override
                    .as_deref()
                    .filter(|p| !p.trim().is_empty() && clients.contains_key(*p))
                    .unwrap_or(config.reason_primary.provider.as_str())
                    .to_string();
                let m = session
                    .model_override
                    .as_deref()
                    .filter(|m| !m.trim().is_empty())
                    .unwrap_or(config.reason_primary.model.as_str())
                    .to_string();
                (p, m)
            }
        };

        let client = clients.get(&eff_provider).ok_or_else(|| {
            AppError::Config("请先在设置中配置可用推理模型或专用摘要模型后再生成续写灵感。".into())
        })?;

        // Collect only the last 3 turns (up to ~3,600 chars) so sidecar generation is fast & cheap.
        let mut recent_parts: Vec<String> = Vec::new();
        let mut used_chars = 0usize;
        for turn in active_turns.iter().rev() {
            if recent_parts.len() >= 4 {
                break;
            }
            let entry = if turn.role == "user" {
                turn.user_input
                    .as_deref()
                    .map(|u| format!("【玩家 {}】{}", persona.name, u.trim()))
                    .unwrap_or_default()
            } else {
                let text = turn
                    .beats
                    .iter()
                    .map(|b| strip_direct_narrative_tags_for_stream(&b.display_text))
                    .filter(|s| !s.trim().is_empty())
                    .collect::<Vec<_>>()
                    .join("\n");
                let trimmed = text.trim();
                if trimmed.is_empty() {
                    String::new()
                } else {
                    let snippet: String = trimmed.chars().take(1400).collect();
                    format!("【剧情】{snippet}")
                }
            };
            if entry.is_empty() {
                continue;
            }
            let len = entry.chars().count();
            if !recent_parts.is_empty() && used_chars + len > 3_800 {
                break;
            }
            used_chars += len;
            recent_parts.push(entry);
        }
        recent_parts.reverse();

        let style_clean = style_hint
            .map(str::trim)
            .filter(|s| !s.is_empty() && *s != "综合")
            .unwrap_or("综合（兼顾情感互动、观察试探、推动剧情与制造小变数）");

        let card_brief: String = card.description.trim().chars().take(240).collect();
        let sys_prompt = "你是互动剧场的续写灵感策划助手。根据最近几幕剧情，为玩家构思 4 条贴合当下情境、彼此走向截然不同的简短续写灵感。\n要求：\n1. 严格输出纯 JSON 字符串数组，例如：[\"[顺势回应] 轻声应下，顺势凑近观察对方的反应\", \"[试探反问] 故意挑眉反问，把话题引向方才藏起的细节\", ...]。\n2. 每条以 2~4 字方括号方向标签开头（如 [顺势回应] / [试探拉扯] / [推动剧情] / [意外变数]），后接 14~38 字具体可执行的玩家行动或台词。\n3. 紧密承接最后一幕的物件、情绪、对话和未解伏笔，绝不写空洞万金油。\n4. 不要输出任何解释、Markdown 代码块外的文字或思维链。";

        let user_payload = format!(
            "角色卡：{}（{}）\n玩家称呼：{}\n当前场景：{}\n期望方向：{}\n\n## 最近剧情\n{}",
            card.name,
            if card_brief.is_empty() { "无简述" } else { &card_brief },
            persona.name,
            session.current_scene_tag.as_deref().unwrap_or("当前场景"),
            style_clean,
            recent_parts.join("\n\n"),
        );

        let messages = vec![
            json!({ "role": "system", "content": sys_prompt }),
            json!({ "role": "user", "content": user_payload }),
        ];
        let sampling = crate::domain::stage::SamplingParams {
            temperature: Some(0.82),
            max_tokens: Some(480),
            ..Default::default()
        };
        let thinking = if matches!(
            client.api_type(),
            crate::infra::loader::config::ProviderApiType::Gemini
                | crate::infra::loader::config::ProviderApiType::VertexAi
        ) {
            None
        } else {
            Some("off")
        };

        let raw_reply = client
            .chat_raw_messages_once(&eff_model, &messages, Some(&sampling), thinking)
            .await?;
        let sparks = parse_generated_sparks_list(&raw_reply.content);
        if sparks.is_empty() {
            return Err(AppError::Parse(
                "副模型未返回有效选项（疑似被上游渠道拦截或返回了非选项 HTML 页面），请换用其他副模型或重试。".into(),
            ));
        }

        // Persist sparks onto the target node so flipping pages / reopening retains them.
        let updated_session = {
            let mut catalog = self.lock_catalog();
            let sess = catalog
                .sessions
                .iter_mut()
                .find(|s| s.id == session_id)
                .ok_or_else(|| {
                    AppError::NotFound(format!("Theater session '{session_id}' not found"))
                })?;
            sess.ensure_story_tree();
            if let Some(ref nid) = resolved_node_id {
                if let Some(node) = sess.story_nodes.iter_mut().find(|n| n.id == *nid) {
                    node.stage_turn.suggested_actions = sparks.clone();
                }
            } else if let Some(last_node) = sess.story_nodes.last_mut() {
                last_node.stage_turn.suggested_actions = sparks.clone();
            }
            sess.rebuild_active_turns();
            let cloned = sess.clone();
            self.save_catalog(&catalog)?;
            cloned
        };

        Ok(json!({
            "sparks": sparks,
            "modelUsed": format!("{eff_provider} · {eff_model}"),
            "session": updated_session,
        }))
    }


    pub async fn summarize_session(
        self: &Arc<Self>,
        session_id: &str,
        config: &RuntimeConfig,
    ) -> Result<Value> {
        let (session, card, persona, active_turns) = {
            let mut catalog = self.lock_catalog();
            let session = catalog
                .sessions
                .iter_mut()
                .find(|s| s.id == session_id)
                .ok_or_else(|| {
                    AppError::NotFound(format!("Theater session '{session_id}' not found"))
                })?;
            session.ensure_story_tree();
            let turns = session.turns_for_node_path(session.active_leaf_id.as_deref());
            let session_clone = session.clone();
            let card = catalog
                .cards
                .iter()
                .find(|c| c.id == session_clone.card_id)
                .cloned()
                .ok_or_else(|| AppError::NotFound("Theater card missing".into()))?;
            let persona = resolve_effective_persona(&catalog, Some(&session_clone));
            (session_clone, card, persona, turns)
        };

        if active_turns.is_empty() {
            return Err(AppError::Parse("当前篇章尚无对话记录可供提炼摘要。".into()));
        }

        let clients = build_clients(config);
        let effective_provider = session
            .provider_override
            .as_deref()
            .filter(|p| !p.trim().is_empty() && clients.contains_key(*p))
            .unwrap_or(config.reason_primary.provider.as_str())
            .to_string();
        let effective_model = session
            .model_override
            .as_deref()
            .filter(|m| !m.trim().is_empty())
            .unwrap_or(config.reason_primary.model.as_str())
            .to_string();
        let client = clients
            .get(&effective_provider)
            .ok_or_else(|| AppError::Config("请先在设置中配置主推理模型后再提炼前情提要。".into()))?;

        // Collect recent active transcript up to ~18,000 chars with status blocks stripped
        // so repeated status panels never distort or bloat the summary.
        let mut transcript_parts: Vec<String> = Vec::new();
        let mut used_chars = 0usize;
        for turn in active_turns.iter().rev() {
            let entry = if turn.role == "user" {
                turn.user_input
                    .as_deref()
                    .map(|u| format!("【{}】{}", persona.name, u.trim()))
                    .unwrap_or_default()
            } else {
                let text = turn
                    .beats
                    .iter()
                    .map(|b| strip_status_blocks_for_prompt(b.display_text.trim()))
                    .filter(|s| !s.is_empty())
                    .collect::<Vec<_>>()
                    .join("\n");
                if text.is_empty() {
                    String::new()
                } else {
                    format!("【{}】{}", card.name, text)
                }
            };
            if entry.is_empty() {
                continue;
            }
            let len = entry.chars().count();
            if !transcript_parts.is_empty() && used_chars + len > 18_000 {
                break;
            }
            used_chars += len;
            transcript_parts.push(entry);
        }
        transcript_parts.reverse();

        let sys_prompt = "你是资深的互动小说剧情书记官。请根据既有前情提要与最新对话记录，提炼一份精炼、客观、高信息密度的「前情提要」（控制在 250~500 字以内），用于长期剧情记忆维持。\n请分条列出：\n1. 核心剧情进展（按时间线）\n2. 人物关系与态度变化\n3. 关键地点、物品、约定与数值/状态变化\n4. 当前悬念与未完待续的目标\n严格客观事实要求：只记录中立、可核验的事件与状态事实，严禁照搬或复述正文中的感官形容词、比喻、修辞意象或文学抒情描写（防止记忆回声循环）。\n只输出纯中文摘要正文，不要输出任何客套话、不要输出 <think> 或多余标记。";
        let mut user_payload = String::new();
        let existing_branch_summary =
            session.resolve_branch_story_summary(session.active_leaf_id.as_deref());
        if !existing_branch_summary.trim().is_empty() {
            user_payload.push_str("## 既有前情提要\n");
            user_payload.push_str(existing_branch_summary.trim());
            user_payload.push_str("\n\n");
        }
        user_payload.push_str("## 当前剧情对话记录\n");
        user_payload.push_str(&transcript_parts.join("\n\n"));

        let summary_thinking = if matches!(
            client.api_type(),
            crate::infra::loader::config::ProviderApiType::Gemini
                | crate::infra::loader::config::ProviderApiType::VertexAi
        ) {
            None
        } else {
            Some("disabled")
        };
        let summary_messages = vec![
            json!({ "role": "system", "content": sys_prompt }),
            json!({ "role": "user", "content": user_payload }),
        ];
        let summary_sampling = crate::domain::stage::SamplingParams {
            temperature: Some(0.25),
            max_tokens: Some(1024),
            ..Default::default()
        };
        let raw_reply = client
            .chat_raw_messages_once(
                &effective_model,
                &summary_messages,
                Some(&summary_sampling),
                summary_thinking,
            )
            .await?;
        let (cleaned_summary, _) = extract_thinking_blocks(&raw_reply.content);
        let final_summary = cleaned_summary.trim().to_string();
        if final_summary.is_empty() {
            return Err(AppError::Other("模型返回了空的前情提要，请稍后重试。".into()));
        }

        let updated_session = self.update_session_narrative_meta(
            session_id,
            None,
            None,
            None,
            None,
            None,
            Some(final_summary.clone()),
        )?;

        Ok(json!({
            "session": updated_session,
            "summary": final_summary,
        }))
    }

    pub(super) fn resolve_summary_client_and_model(
        session: &TheaterSession,
        config: &RuntimeConfig,
    ) -> Result<(crate::infra::providers::openai_compat_client::OpenAiCompatClient, String)> {
        let clients = build_clients(config);
        let dedicated_provider = session
            .compaction
            .summary_provider
            .as_deref()
            .filter(|p| !p.trim().is_empty() && clients.contains_key(*p));
        let dedicated_model = session
            .compaction
            .summary_model
            .as_deref()
            .filter(|m| !m.trim().is_empty());

        let (provider_name, model_name) = if let (Some(p), Some(m)) = (dedicated_provider, dedicated_model) {
            (p.to_string(), m.to_string())
        } else {
            let p = session
                .provider_override
                .as_deref()
                .filter(|p| !p.trim().is_empty() && clients.contains_key(*p))
                .unwrap_or(config.reason_primary.provider.as_str())
                .to_string();
            let m = session
                .model_override
                .as_deref()
                .filter(|m| !m.trim().is_empty())
                .unwrap_or(config.reason_primary.model.as_str())
                .to_string();
            (p, m)
        };
        let client = clients
            .get(&provider_name)
            .cloned()
            .ok_or_else(|| AppError::Config("请先在设置中配置可用推理模型或专用摘要模型。".into()))?;
        Ok((client, model_name))
    }

    /// Batch-archive the oldest unarchived chapters along the active story branch into a
    /// locked `small` chronicle entry and mark those chapters hidden from future `chatHistory`
    /// (preserving a static prompt prefix for high cloud Prompt Cache hit rates).
    pub async fn archive_batch(
        self: &Arc<Self>,
        session_id: &str,
        batch_size_override: Option<usize>,
        keep_recent_override: Option<usize>,
        config: &RuntimeConfig,
    ) -> Result<Value> {
        {
            let mut active = self
                .archiving_sessions
                .lock()
                .unwrap_or_else(|e| e.into_inner());
            if !active.insert(session_id.to_string()) {
                return Err(AppError::Other("当前篇章正在归档卷宗中，请稍候。".into()));
            }
        }
        struct ArchiveGuard<'a> {
            set: &'a Mutex<std::collections::HashSet<String>>,
            id: String,
        }
        impl Drop for ArchiveGuard<'_> {
            fn drop(&mut self) {
                let mut active = self.set.lock().unwrap_or_else(|e| e.into_inner());
                active.remove(&self.id);
            }
        }
        let _guard = ArchiveGuard {
            set: &self.archiving_sessions,
            id: session_id.to_string(),
        };

        let (session, card, persona, path_nodes) = {
            let mut catalog = self.lock_catalog();
            let session = catalog
                .sessions
                .iter_mut()
                .find(|s| s.id == session_id)
                .ok_or_else(|| {
                    AppError::NotFound(format!("Theater session '{session_id}' not found"))
                })?;
            session.ensure_story_tree();
            let path_nodes = session.path_to_node(session.active_leaf_id.as_deref());
            let session_clone = session.clone();
            let card = catalog
                .cards
                .iter()
                .find(|c| c.id == session_clone.card_id)
                .cloned()
                .ok_or_else(|| AppError::NotFound("Theater card missing".into()))?;
            let persona = resolve_effective_persona(&catalog, Some(&session_clone));
            (session_clone, card, persona, path_nodes)
        };

        let keep_recent = keep_recent_override
            .unwrap_or(session.compaction.keep_recent_raw_chapters)
            .clamp(1, 40);
        let batch_size = batch_size_override
            .unwrap_or(session.compaction.archive_batch_size)
            .clamp(2, 50);

        let ordered_ids: Vec<&str> = path_nodes.iter().map(|n| n.id.as_str()).collect();
        let hidden = session.hidden_node_ids_for_stage_order(&ordered_ids);
        let unarchived_indexed: Vec<(usize, &TheaterStoryNode)> = path_nodes
            .iter()
            .enumerate()
            .filter(|(_, n)| !hidden.contains(n.id.as_str()))
            .collect();

        if unarchived_indexed.len() <= keep_recent {
            return Err(AppError::Parse(format!(
                "当前仅有 {} 幕未归档原文，尚未超出保留的最近 {} 幕原文水位。",
                unarchived_indexed.len(),
                keep_recent
            )));
        }
        let eligible_count = unarchived_indexed.len() - keep_recent;
        let take_count = eligible_count.min(batch_size);
        let batch_slice = &unarchived_indexed[..take_count];
        let start_chapter = batch_slice.first().map(|(i, _)| i + 1).unwrap_or(1);
        let end_chapter = batch_slice.last().map(|(i, _)| i + 1).unwrap_or(start_chapter);
        let covered_node_ids: Vec<String> = batch_slice.iter().map(|(_, n)| n.id.clone()).collect();

        let mut transcript_parts = Vec::new();
        for (idx, node) in batch_slice {
            let mut block = format!("--- 第 {} 幕 ---\n", idx + 1);
            if let Some(u) = node.user_input.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
                block.push_str(&format!("【{}】{}\n", persona.name, u));
            }
            let prose = node
                .stage_turn
                .beats
                .iter()
                .map(|b| strip_status_blocks_for_prompt(b.display_text.trim()))
                .filter(|s| !s.is_empty())
                .collect::<Vec<_>>()
                .join("\n");
            if !prose.is_empty() {
                block.push_str(&format!("【{}】{}", card.name, prose));
            }
            transcript_parts.push(block);
        }
        let transcript = transcript_parts.join("\n\n");
        let (client, model_name) = Self::resolve_summary_client_and_model(&session, config)?;
        let default_sys_prompt = "你是互动小说长篇卷宗书记官。请将下面这一阶段连续剧情压制成一段高信息密度、客观准确的「卷宗小结」（控制在 200~380 字），供后续对话在隐藏该阶段原文后维持连贯记忆。\n请包含：\n1. 核心事件与场景推进（按时间先后）\n2. 人物态度、关系与情绪关键转折\n3. 新出现的重要人物、地点、道具、约定或关键数值变化\n4. 尚未解决的伏笔\n严格客观事实要求：仅记录简洁、中立、可核验的状态与事件事实，严禁照搬正文中的感官形容词、比喻、修辞意象或抒情描写（防止记忆回声循环）；严禁脑补未发生的情节，只输出纯中文精炼正文，不要输出客套话或 <think> 标签。";
        let sys_prompt = session
            .compaction
            .custom_summary_prompt
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or(default_sys_prompt);
        let user_payload = format!(
            "待归档区间：第 {start_chapter}–{end_chapter} 幕（共 {take_count} 幕）\n\n{transcript}"
        );
        let summary_thinking = if matches!(
            client.api_type(),
            crate::infra::loader::config::ProviderApiType::Gemini
                | crate::infra::loader::config::ProviderApiType::VertexAi
        ) {
            None
        } else {
            Some("disabled")
        };
        let archive_messages = vec![
            json!({ "role": "system", "content": sys_prompt }),
            json!({ "role": "user", "content": user_payload }),
        ];
        let archive_sampling = crate::domain::stage::SamplingParams {
            temperature: Some(0.25),
            max_tokens: Some(1024),
            ..Default::default()
        };
        let raw_reply = client
            .chat_raw_messages_once(
                &model_name,
                &archive_messages,
                Some(&archive_sampling),
                summary_thinking,
            )
            .await?;
        let (cleaned, _) = extract_thinking_blocks(&raw_reply.content);
        let content = cleaned.trim().to_string();
        if content.is_empty() {
            return Err(AppError::Other("摘要模型返回了空内容，请稍后重试。".into()));
        }

        let now = Utc::now().to_rfc3339();
        let entry = TheaterChronicleEntry {
            id: new_protocol_id("chron"),
            title: format!("第 {start_chapter}–{end_chapter} 幕小结"),
            tier: "small".into(),
            covered_node_ids,
            start_chapter,
            end_chapter,
            content,
            hide_covered_turns: true,
            enabled: true,
            created_at: now.clone(),
        };

        let updated_session = {
            let mut catalog = self.lock_catalog();
            let target = catalog
                .sessions
                .iter_mut()
                .find(|s| s.id == session_id)
                .ok_or_else(|| {
                    AppError::NotFound(format!("Theater session '{session_id}' not found"))
                })?;
            target.chronicles.push(entry.clone());
            target.updated_at = now;
            let cloned = target.clone();
            self.save_single_session(&catalog, session_id)?;
            cloned
        };

        Ok(json!({
            "session": updated_session,
            "entry": entry,
        }))
    }

    /// Consolidate >=2 active `small` chronicles on the active story branch into a single
    /// coherent `grand` arc summary, keeping the union of covered node IDs hidden.
    pub async fn consolidate_chronicles(
        self: &Arc<Self>,
        session_id: &str,
        config: &RuntimeConfig,
    ) -> Result<Value> {
        let (session, small_entries) = {
            let mut catalog = self.lock_catalog();
            let session = catalog
                .sessions
                .iter_mut()
                .find(|s| s.id == session_id)
                .ok_or_else(|| {
                    AppError::NotFound(format!("Theater session '{session_id}' not found"))
                })?;
            session.ensure_story_tree();
            let path_nodes = session.path_to_node(session.active_leaf_id.as_deref());
            let node_set: std::collections::HashSet<&str> =
                path_nodes.iter().map(|n| n.id.as_str()).collect();
            let smalls: Vec<TheaterChronicleEntry> = session
                .active_chronicles_for_nodes(&node_set)
                .into_iter()
                .filter(|c| c.tier == "small")
                .cloned()
                .collect();
            (session.clone(), smalls)
        };

        if small_entries.len() < 2 {
            return Err(AppError::Parse(
                "当前分支至少需要 2 条活跃「小总结」才可合并为阶段「大总结」。".into(),
            ));
        }

        let start_chapter = small_entries
            .iter()
            .filter(|c| c.start_chapter > 0)
            .map(|c| c.start_chapter)
            .min()
            .unwrap_or(1);
        let end_chapter = small_entries
            .iter()
            .map(|c| c.end_chapter)
            .max()
            .unwrap_or(start_chapter);

        let mut merged_ids: Vec<String> = Vec::new();
        let mut seen = std::collections::HashSet::new();
        for c in &small_entries {
            for nid in &c.covered_node_ids {
                if seen.insert(nid.clone()) {
                    merged_ids.push(nid.clone());
                }
            }
        }
        let small_ids_to_replace: std::collections::HashSet<String> =
            small_entries.iter().map(|c| c.id.clone()).collect();

        let source_text = small_entries
            .iter()
            .map(|c| format!("### {}\n{}", c.title, c.content))
            .collect::<Vec<_>>()
            .join("\n\n");

        let (client, model_name) = Self::resolve_summary_client_and_model(&session, config)?;
        let sys_prompt = "你是互动小说总编纂官。请将下面多段「阶段小总结」通盘合并、去重并梳理成一份结构清晰的「阶段大总结」（控制在 350~600 字）。\n保留所有不可逆的关键剧情节点、人物关系定型、长期道具/契约与未解伏笔，剔除琐碎过渡细节。\n严格客观事实要求：仅保留简洁客观的事实记录，严禁照搬正文感官形容词、比喻或修辞意象；严禁编造，只输出纯中文大总结正文，不要输出客套话或 <think> 标签。";
        let summary_thinking = if matches!(
            client.api_type(),
            crate::infra::loader::config::ProviderApiType::Gemini
                | crate::infra::loader::config::ProviderApiType::VertexAi
        ) {
            None
        } else {
            Some("disabled")
        };
        let consolidate_messages = vec![
            json!({ "role": "system", "content": sys_prompt }),
            json!({ "role": "user", "content": source_text }),
        ];
        let consolidate_sampling = crate::domain::stage::SamplingParams {
            temperature: Some(0.25),
            max_tokens: Some(1280),
            ..Default::default()
        };
        let raw_reply = client
            .chat_raw_messages_once(
                &model_name,
                &consolidate_messages,
                Some(&consolidate_sampling),
                summary_thinking,
            )
            .await?;
        let (cleaned, _) = extract_thinking_blocks(&raw_reply.content);
        let content = cleaned.trim().to_string();
        if content.is_empty() {
            return Err(AppError::Other("大总结模型返回了空内容，请稍后重试。".into()));
        }

        let now = Utc::now().to_rfc3339();
        let grand_entry = TheaterChronicleEntry {
            id: new_protocol_id("grand"),
            title: format!("第 {start_chapter}–{end_chapter} 幕阶段大总结"),
            tier: "grand".into(),
            covered_node_ids: merged_ids,
            start_chapter,
            end_chapter,
            content,
            hide_covered_turns: true,
            enabled: true,
            created_at: now.clone(),
        };

        let updated_session = {
            let mut catalog = self.lock_catalog();
            let target = catalog
                .sessions
                .iter_mut()
                .find(|s| s.id == session_id)
                .ok_or_else(|| {
                    AppError::NotFound(format!("Theater session '{session_id}' not found"))
                })?;
            target
                .chronicles
                .retain(|c| !small_ids_to_replace.contains(&c.id));
            target.chronicles.push(grand_entry.clone());
            target.updated_at = now;
            let cloned = target.clone();
            self.save_single_session(&catalog, session_id)?;
            cloned
        };

        Ok(json!({
            "session": updated_session,
            "entry": grand_entry,
            "replacedCount": small_ids_to_replace.len(),
        }))
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn dispatch_async_backdrop(
        self: &Arc<Self>,
        session_id: &str,
        turn_id: &str,
        config: &RuntimeConfig,
        event_bus: &EventBus,
        spec: &crate::service::performance::SceneTransitionSpec,
        forbidden_names: &[&str],
        next_scene_tag: &mut Option<String>,
        next_lighting: &mut Option<String>,
        next_bgm_mood: &mut Option<String>,
        next_bg_path: &mut Option<String>,
        scene_status: &mut Option<String>,
    ) {
        *next_scene_tag = Some(spec.scene_tag.clone());
        if spec.lighting.is_some() {
            *next_lighting = spec.lighting.clone();
        }
        if spec.bgm_mood.is_some() {
            *next_bgm_mood = spec.bgm_mood.clone();
        }

        // Track B: 0 ms instant lighting/weather atmosphere update.
        emit_theater_event(
            event_bus,
            EventKind::StateChanged,
            OperationStatus::Delta,
            json!({
                "domain": "theater",
                "event": "atmosphere_changed",
                "sessionId": session_id,
                "turnId": turn_id,
                "sceneTag": &spec.scene_tag,
                "lighting": &*next_lighting,
                "bgmMood": &*next_bgm_mood,
                "weather": &spec.weather,
            }),
        );

        if !spec.tag_changed && next_bg_path.is_some() {
            return;
        }

        let key = SceneCacheKey::new(
            SceneVisualKind::Background,
            &spec.scene_tag,
            next_lighting.as_deref(),
            Some("anime_vn"),
        );

        // Fast synchronous disk cache check first.
        if let Some(cached) = self.scene_visuals.lookup_cached(&key) {
            let path_str = cached.to_string_lossy().to_string();
            *next_bg_path = Some(path_str.clone());
            *scene_status = Some("CacheHit".into());
            emit_theater_event(
                event_bus,
                EventKind::StateChanged,
                OperationStatus::Delta,
                json!({
                    "domain": "theater",
                    "event": "backdrop_ready",
                    "sessionId": session_id,
                    "turnId": turn_id,
                    "sceneTag": &spec.scene_tag,
                    "lighting": &*next_lighting,
                    "backgroundPath": path_str,
                    "status": "cache_hit",
                }),
            );
            return;
        }

        let (drawing_cfg, is_elaina_card) = {
            let catalog = self.lock_catalog();
            catalog
                .sessions
                .iter()
                .find(|s| s.id == session_id)
                .map(|s| (s.drawing.clone(), s.card_id == BUILTIN_ELAINA_CARD_ID))
                .unwrap_or_else(|| (TheaterDrawingConfig::default(), false))
        };

        if !drawing_cfg.auto_backdrop {
            *scene_status = Some("AutoBackdropDisabled".into());
            return;
        }

        let route_override = match (drawing_cfg.provider.clone(), drawing_cfg.model.clone()) {
            (Some(p), Some(m)) if !p.trim().is_empty() && !m.trim().is_empty() => {
                Some(DrawingRoute {
                    provider: p,
                    model: m,
                })
            }
            _ => None,
        };

        if route_override.is_none() && !config.image_primary.is_enabled() {
            *scene_status = Some("DegradedUnconfigured".into());
            return;
        }

        // Track C: opt-in non-blocking background empty-stage illustration task.
        *scene_status = Some("GeneratingAsync".into());
        let bg_prompt = compile_empty_stage_backdrop_prompt(
            &spec.scene_tag,
            next_lighting.as_deref(),
            Some(&spec.prompt_hint),
            forbidden_names,
        );
        let mgr = Arc::clone(self);
        let cfg = config.clone();
        let bus = event_bus.clone();
        let sid = session_id.to_string();
        let tid = turn_id.to_string();
        let stag = spec.scene_tag.clone();
        let lighting_copy = next_lighting.clone();
        let opts = DrawingOptions {
            size: drawing_cfg.size.clone().or_else(|| Some("1536x1024".into())),
            quality: drawing_cfg.quality.clone(),
        };
        let gen_params = SceneGenerationParams {
            route_override,
            use_elaina_settei: is_elaina_card,
            force_regenerate: false,
            extra_references: Vec::new(),
        };

        tokio::spawn(async move {
            match mgr
                .scene_visuals
                .resolve_or_generate_with_params(&cfg, &key, &bg_prompt, &opts, &gen_params)
                .await
            {
                Ok(res) => {
                    let Some(path) = res.image_path else {
                        return;
                    };
                    let path_str = path.to_string_lossy().to_string();
                    {
                        let mut catalog = mgr.lock_catalog();
                        if let Some(target) = catalog.sessions.iter_mut().find(|s| s.id == sid) {
                            target.current_background_path = Some(path_str.clone());
                            if let Some(turn) = target.turns.iter_mut().find(|t| t.id == tid) {
                                turn.background_path = Some(path_str.clone());
                            }
                            target.updated_at = Utc::now().to_rfc3339();
                        }
                        let _ = mgr.save_single_session(&catalog, &sid);
                    }
                    emit_theater_event(
                        &bus,
                        EventKind::StateChanged,
                        OperationStatus::Delta,
                        json!({
                            "domain": "theater",
                            "event": "backdrop_ready",
                            "sessionId": sid,
                            "turnId": tid,
                            "sceneTag": stag,
                            "lighting": lighting_copy,
                            "backgroundPath": path_str,
                            "status": if res.status == SceneVisualStatus::CacheHit { "cache_hit" } else { "generated" },
                        }),
                    );
                }
                Err(err) => {
                    tracing::warn!("Theater async background generation skipped: {err}");
                }
            }
        });
    }

    pub(super) async fn resolve_visual_prompt_for_turn(
        &self,
        session: &TheaterSession,
        card: &CharacterCard,
        turn: &TheaterTurn,
        config: &RuntimeConfig,
        allow_llm_distill: bool,
    ) -> (String, bool) {
        let deterministic = build_deterministic_cg_prompt(
            card,
            turn,
            session.current_scene_tag.as_deref(),
            session.current_lighting.as_deref(),
            &session.drawing.style_prefix,
        );
        if !allow_llm_distill {
            return (deterministic, false);
        }

        let cleaned_prose = extract_clean_turn_prose_for_cg(turn);
        if cleaned_prose.is_empty() {
            return (deterministic, false);
        }

        let llm_provider = session
            .provider_override
            .as_deref()
            .filter(|s| !s.trim().is_empty())
            .unwrap_or(&config.reason_primary.provider);
        let llm_model = session
            .model_override
            .as_deref()
            .filter(|s| !s.trim().is_empty())
            .unwrap_or(&config.reason_primary.model);

        let clients = build_clients(config);
        let Some(client) = clients.get(llm_provider) else {
            return (deterministic, false);
        };

        let style_note = if session.drawing.style_prefix.trim().is_empty() {
            "Japanese anime light novel illustration, painterly cinematic lighting, expressive character art, clean composition".to_string()
        } else {
            session.drawing.style_prefix.trim().to_string()
        };
        let char_desc: String = card.description.trim().chars().take(420).collect();
        let prose_excerpt: String = cleaned_prose.chars().take(1600).collect();
        let user_msg = format!(
            "Character: {name}\nAppearance & Bio: {char_desc}\nScene Tag: {scene}\nLighting: {lighting}\nDesired Style: {style_note}\n\nStory Passage:\n{prose_excerpt}\n\nWrite ONE rich, concrete English image-generation prompt (90-180 words) depicting the single most iconic visual moment of this passage. Describe: subject appearance, clothing, posture, facial expression, camera framing, environment details, color palette, and lighting. Keep it strictly visual—no speech bubbles, no UI, no captions, no meta-commentary, no watermarks. Output ONLY the prompt text.",
            name = card.name,
            scene = session.current_scene_tag.as_deref().unwrap_or("unspecified"),
            lighting = session.current_lighting.as_deref().unwrap_or("cinematic"),
        );
        let messages = vec![
            json!({
                "role": "system",
                "content": "You are an expert visual-novel art director who converts narrative passages into crisp, vivid, self-contained image-generation prompts. Output only the raw visual prompt with no preamble or markdown fences."
            }),
            json!({
                "role": "user",
                "content": user_msg
            }),
        ];
        let sampling = crate::domain::stage::SamplingParams {
            max_tokens: Some(360),
            temperature: Some(0.45),
            ..Default::default()
        };
        match client
            .chat_raw_messages_once(llm_model, &messages, Some(&sampling), None)
            .await
        {
            Ok(reply) => {
                let (stripped, _) = extract_thinking_blocks(&reply.content);
                let trimmed = stripped
                    .trim()
                    .trim_matches('`')
                    .trim_matches('"')
                    .trim();
                if trimmed.chars().count() >= 24 {
                    let final_prompt = if !session.drawing.style_prefix.trim().is_empty()
                        && !trimmed
                            .to_ascii_lowercase()
                            .contains(&session.drawing.style_prefix.trim().to_ascii_lowercase())
                    {
                        format!("{}, {trimmed}", session.drawing.style_prefix.trim())
                    } else {
                        trimmed.to_string()
                    };
                    (final_prompt, true)
                } else {
                    (deterministic, false)
                }
            }
            Err(_) => (deterministic, false),
        }
    }

    pub async fn draft_cg_prompt_for_turn(
        &self,
        session_id: &str,
        turn_id: &str,
        config: &RuntimeConfig,
    ) -> Result<Value> {
        let (session, card, turn) = {
            let catalog = self.lock_catalog();
            let session = catalog
                .sessions
                .iter()
                .find(|s| s.id == session_id)
                .cloned()
                .ok_or_else(|| {
                    AppError::NotFound(format!("Theater session '{session_id}' not found"))
                })?;
            let card = catalog
                .cards
                .iter()
                .find(|c| c.id == session.card_id)
                .cloned()
                .ok_or_else(|| AppError::NotFound("Theater card missing".into()))?;
            let turn = session
                .turns
                .iter()
                .find(|t| t.id == turn_id)
                .or_else(|| {
                    session
                        .story_nodes
                        .iter()
                        .find(|n| n.id == turn_id || n.stage_turn.id == turn_id)
                        .map(|n| &n.stage_turn)
                })
                .cloned()
                .ok_or_else(|| AppError::NotFound("Theater turn not found".into()))?;
            (session, card, turn)
        };

        let (prompt, used_llm) = self
            .resolve_visual_prompt_for_turn(
                &session,
                &card,
                &turn,
                config,
                session.drawing.distill_prompt_with_llm,
            )
            .await;

        let effective_provider = session
            .drawing
            .provider
            .clone()
            .filter(|s| !s.trim().is_empty())
            .or_else(|| {
                config
                    .image_primary
                    .is_enabled()
                    .then(|| config.image_primary.provider.clone())
            });
        let effective_model = session
            .drawing
            .model
            .clone()
            .filter(|s| !s.trim().is_empty())
            .or_else(|| {
                config
                    .image_primary
                    .is_enabled()
                    .then(|| config.image_primary.model.clone())
            });
        let effective_api_type = effective_provider
            .as_deref()
            .and_then(|p| config.providers.get(p))
            .map(|cfg| cfg.api_type.as_str().to_string());
        let is_elaina = card.id == BUILTIN_ELAINA_CARD_ID;
        let has_card_ref = is_elaina
            || card.avatar_path.as_deref().is_some_and(|p| Path::new(p).is_file())
            || card
                .expression_sprites
                .values()
                .any(|p| Path::new(p).is_file());

        Ok(json!({
            "prompt": prompt,
            "usedLlm": used_llm,
            "effectiveProvider": effective_provider,
            "effectiveModel": effective_model,
            "effectiveApiType": effective_api_type,
            "hasCardReference": has_card_ref,
            "isElainaCard": is_elaina,
        }))
    }

    pub async fn generate_cg_for_turn(
        &self,
        session_id: &str,
        turn_id: &str,
        config: &RuntimeConfig,
        opts: TheaterGenerateCgOptions,
    ) -> Result<Value> {
        let (session, card, turn) = {
            let catalog = self.lock_catalog();
            let session = catalog
                .sessions
                .iter()
                .find(|s| s.id == session_id)
                .cloned()
                .ok_or_else(|| {
                    AppError::NotFound(format!("Theater session '{session_id}' not found"))
                })?;
            let card = catalog
                .cards
                .iter()
                .find(|c| c.id == session.card_id)
                .cloned()
                .ok_or_else(|| AppError::NotFound("Theater card missing".into()))?;
            let turn = session
                .turns
                .iter()
                .find(|t| t.id == turn_id)
                .or_else(|| {
                    session
                        .story_nodes
                        .iter()
                        .find(|n| n.id == turn_id || n.stage_turn.id == turn_id)
                        .map(|n| &n.stage_turn)
                })
                .cloned()
                .ok_or_else(|| AppError::NotFound("Theater turn not found".into()))?;
            (session, card, turn)
        };

        let prompt = match opts.prompt.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
            Some(custom) => custom.to_string(),
            None => {
                let (drafted, _) = self
                    .resolve_visual_prompt_for_turn(
                        &session,
                        &card,
                        &turn,
                        config,
                        session.drawing.distill_prompt_with_llm,
                    )
                    .await;
                drafted
            }
        };

        let explicit_provider = opts
            .provider
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .or_else(|| session.drawing.provider.as_deref().filter(|s| !s.trim().is_empty()));
        let explicit_model = opts
            .model
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .or_else(|| session.drawing.model.as_deref().filter(|s| !s.trim().is_empty()));
        let route_override = match (explicit_provider, explicit_model) {
            (Some(p), Some(m)) => Some(DrawingRoute {
                provider: p.to_string(),
                model: m.to_string(),
            }),
            _ => None,
        };

        let drawing_options = DrawingOptions {
            size: opts
                .size
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(ToOwned::to_owned)
                .or_else(|| session.drawing.size.clone())
                .or_else(|| Some("1536x1024".into())),
            quality: opts
                .quality
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(ToOwned::to_owned)
                .or_else(|| session.drawing.quality.clone()),
        };

        let is_elaina_card = card.id == BUILTIN_ELAINA_CARD_ID;
        let use_card_ref = opts
            .use_card_reference
            .unwrap_or(session.drawing.use_card_reference);
        let extra_references = if !is_elaina_card && use_card_ref {
            let emotion = turn.beats.last().map(|b| b.emotion.as_str());
            load_card_reference_image(&card, emotion).into_iter().collect()
        } else {
            Vec::new()
        };

        let cg_tag = format!(
            "cg_{}_{}",
            turn.id,
            session.current_scene_tag.as_deref().unwrap_or("moment")
        );
        let key = SceneCacheKey::new(
            SceneVisualKind::EventCg,
            &cg_tag,
            session.current_lighting.as_deref(),
            Some("anime_cg"),
        );

        let gen_params = SceneGenerationParams {
            route_override: route_override.clone(),
            use_elaina_settei: is_elaina_card,
            force_regenerate: opts.force || opts.prompt.is_some(),
            extra_references,
        };

        let resolution = self
            .scene_visuals
            .resolve_or_generate_with_params(config, &key, &prompt, &drawing_options, &gen_params)
            .await?;

        if let Some(path) = &resolution.image_path {
            let path_str = path.to_string_lossy().to_string();
            let mut catalog = self.lock_catalog();
            if let Some(session) = catalog.sessions.iter_mut().find(|s| s.id == session_id) {
                if let Some(t) = session.turns.iter_mut().find(|t| t.id == turn_id) {
                    t.cg_path = Some(path_str.clone());
                }
                for node in &mut session.story_nodes {
                    if node.stage_turn.id == turn_id || node.id == turn_id {
                        node.stage_turn.cg_path = Some(path_str.clone());
                    }
                }
                session.updated_at = Utc::now().to_rfc3339();
            }
            self.save_catalog(&catalog)?;
        }

        let used_provider = route_override
            .as_ref()
            .map(|r| r.provider.as_str())
            .or_else(|| config.image_primary.is_enabled().then_some(config.image_primary.provider.as_str()));
        let used_model = route_override
            .as_ref()
            .map(|r| r.model.as_str())
            .or_else(|| config.image_primary.is_enabled().then_some(config.image_primary.model.as_str()));

        Ok(json!({
            "status": match resolution.status {
                SceneVisualStatus::CacheHit => "cache_hit",
                SceneVisualStatus::Generated => "generated",
                SceneVisualStatus::DegradedUnconfigured => "unconfigured",
            },
            "imagePath": resolution.image_path.map(|p| p.to_string_lossy().to_string()),
            "prompt": prompt,
            "provider": used_provider,
            "model": used_model,
            "detail": resolution.detail,
        }))
    }
}
