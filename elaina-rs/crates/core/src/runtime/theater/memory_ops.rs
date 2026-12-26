//! Theater memory ledger maintenance, sidecar sparks/impersonation, chronicle archiving, and CG generation.

use super::*;

pub(crate) fn map_size_for_non_comfy_provider(raw_sz: &str) -> String {
    let trimmed = raw_sz.trim();
    if trimmed.eq_ignore_ascii_case("auto")
        || matches!(
            trimmed,
            "1024x1024" | "1024x1536" | "1536x1024" | "1024x1792" | "1792x1024"
        )
    {
        return trimmed.to_ascii_lowercase();
    }
    let sep = if trimmed.contains('x') {
        'x'
    } else if trimmed.contains('X') {
        'X'
    } else if trimmed.contains('*') {
        '*'
    } else {
        return "1024x1024".to_string();
    };
    let Some((w_str, h_str)) = trimmed.split_once(sep) else {
        return "1024x1024".to_string();
    };
    let (Ok(w), Ok(h)) = (w_str.trim().parse::<u32>(), h_str.trim().parse::<u32>()) else {
        return "1024x1024".to_string();
    };
    if w == 0 || h == 0 {
        return "1024x1024".to_string();
    }
    let target_ratio = (w as f64) / (h as f64);
    const CANDIDATES: [(&str, f64); 5] = [
        ("1024x1024", 1.0),
        ("1024x1536", 1024.0 / 1536.0),
        ("1536x1024", 1536.0 / 1024.0),
        ("1024x1792", 1024.0 / 1792.0),
        ("1792x1024", 1792.0 / 1024.0),
    ];
    let mut best = CANDIDATES[0].0;
    let mut best_dist = f64::INFINITY;
    for (label, cand_ratio) in CANDIDATES {
        let dist = (target_ratio.ln() - cand_ratio.ln()).abs();
        if dist < best_dist {
            best_dist = dist;
            best = label;
        }
    }
    best.to_string()
}

pub(crate) const PENDING_MEMORY_REFRESH_CAP: usize = 16;

/// Enqueue a node ID into a session's FIFO Sidecar memory-refresh queue (deduplicated and
/// bounded to `cap` pending items). Presence of `session_id` in `queues` tracks whether a
/// background drainer worker is currently active for that session:
/// - Returns `true` when the caller MUST spawn a new drainer worker.
/// - Returns `false` when an active drainer worker is already running and will pick up `turn_id`.
pub(crate) fn enqueue_pending_memory_refresh(
    queues: &mut std::collections::HashMap<String, std::collections::VecDeque<String>>,
    session_id: &str,
    turn_id: &str,
    cap: usize,
) -> bool {
    let cap = cap.max(1);
    if let Some(queue) = queues.get_mut(session_id) {
        if !queue.iter().any(|id| id == turn_id) {
            while queue.len() >= cap {
                queue.pop_front();
            }
            queue.push_back(turn_id.to_string());
        }
        false
    } else {
        let mut queue = std::collections::VecDeque::with_capacity(cap.min(16));
        queue.push_back(turn_id.to_string());
        queues.insert(session_id.to_string(), queue);
        true
    }
}

/// Pop the next pending node ID in FIFO order for an active drainer worker.
/// When the queue is empty, removes `session_id` from `queues` under the same lock so no
/// concurrent enqueue can be stranded without a running worker.
pub(crate) fn pop_next_pending_memory_refresh(
    queues: &mut std::collections::HashMap<String, std::collections::VecDeque<String>>,
    session_id: &str,
) -> Option<String> {
    if let Some(queue) = queues.get_mut(session_id) {
        if let Some(next_tid) = queue.pop_front() {
            return Some(next_tid);
        }
        queues.remove(session_id);
    }
    None
}

/// Replay parsed Sidecar memory-table delta ops against the LATEST branch tables at `target_node_id`,
/// preserving concurrent manual edits and forward-propagating through descendant nodes so fast
/// consecutive turns never shadow earlier Sidecar results (while never leaking to sibling branches).
pub(crate) fn apply_sidecar_delta_and_propagate(
    target: &mut TheaterSession,
    target_node_id: &str,
    cleaned_reply: &str,
) -> usize {
    target.ensure_story_tree();
    if !target.story_nodes.iter().any(|n| n.id == target_node_id) {
        return 0;
    }
    let mut latest_at_tid = target.resolve_branch_memory_tables(Some(target_node_id));
    if latest_at_tid.is_empty() {
        latest_at_tid = default_theater_memory_tables();
    }
    let mut applied_ops = 0usize;
    apply_memory_table_json_body(cleaned_reply, &mut latest_at_tid, &mut applied_ops);
    if applied_ops == 0 {
        return 0;
    }

    if let Some(node) = target
        .story_nodes
        .iter_mut()
        .find(|n| n.id == target_node_id)
    {
        node.memory_tables = Some(latest_at_tid);
    }

    // BFS over descendants of `target_node_id` in the story tree:
    // - Successors with `memory_tables: None` inherit from `target_node_id` automatically.
    // - Successors that already hold `Some(tables)` (e.g. concurrent manual edit or inline mutation)
    //   have the delta ops replayed on top so neither their edits nor this turn's Sidecar ops are lost.
    let mut descendant_ids: std::collections::HashSet<String> = std::collections::HashSet::new();
    descendant_ids.insert(target_node_id.to_string());
    let mut queue: std::collections::VecDeque<String> = std::collections::VecDeque::new();
    queue.push_back(target_node_id.to_string());
    while let Some(parent_id) = queue.pop_front() {
        let child_ids: Vec<String> = target
            .story_nodes
            .iter()
            .filter(|n| n.parent_id.as_deref() == Some(parent_id.as_str()))
            .map(|n| n.id.clone())
            .collect();
        for cid in child_ids {
            if descendant_ids.insert(cid.clone()) {
                if let Some(child_node) = target.story_nodes.iter_mut().find(|n| n.id == cid) {
                    if let Some(ref mut child_tables) = child_node.memory_tables {
                        let mut child_ops = 0usize;
                        apply_memory_table_json_body(cleaned_reply, child_tables, &mut child_ops);
                    }
                }
                queue.push_back(cid);
            }
        }
    }

    if target
        .active_leaf_id
        .as_deref()
        .is_some_and(|leaf| descendant_ids.contains(leaf))
    {
        target.memory_tables = target.resolve_branch_memory_tables(target.active_leaf_id.as_deref());
    }
    applied_ops
}

/// Branch-locked writeback for manual AI memory-table refresh (`target_node_id.is_none()`):
/// - When `captured_leaf_id` is `Some(orig_leaf)`:
///   - If `orig_leaf` was deleted while the LLM ran, discards cleanly (`0` ops, untouched session).
///   - Otherwise applies delta onto `orig_leaf` and propagates to its descendants, updating
///     `target.memory_tables` ONLY if `target.active_leaf_id` is `orig_leaf` or a descendant.
///     An unrelated active branch B stays 100% untouched.
/// - When `captured_leaf_id` is `None` (0-node session): applies only if `target.active_leaf_id`
///   is still `None`.
pub(crate) fn apply_manual_memory_table_refresh(
    target: &mut TheaterSession,
    captured_leaf_id: Option<&str>,
    cleaned_reply: &str,
) -> usize {
    target.ensure_story_tree();
    if let Some(orig_leaf) = captured_leaf_id {
        if !target.story_nodes.iter().any(|n| n.id == orig_leaf) {
            return 0;
        }
        let applied_ops = apply_sidecar_delta_and_propagate(target, orig_leaf, cleaned_reply);
        if applied_ops > 0 {
            target.memory_table_enabled = true;
        }
        applied_ops
    } else {
        if target.active_leaf_id.is_some() {
            return 0;
        }
        let mut latest_tables = target.resolve_branch_memory_tables(None);
        if latest_tables.is_empty() {
            latest_tables = default_theater_memory_tables();
        }
        let mut applied_ops = 0usize;
        apply_memory_table_json_body(cleaned_reply, &mut latest_tables, &mut applied_ops);
        if applied_ops > 0 {
            target.memory_table_enabled = true;
            target.memory_tables = latest_tables;
        }
        applied_ops
    }
}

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

/// Build sidecar/backfill memory-ledger messages for a branch, automatically injecting a
/// bounded read-only MVU `stat_data` summary and non-duplication instruction when the active
/// branch or card lorebook (`[initvar]`) maintains MVU state. Non-MVU cards stay 100% unchanged.
pub(super) fn build_branch_memory_table_backfill_messages(
    tables: &[TheaterMemoryTable],
    excerpts: &[String],
    active_turns: &[TheaterTurn],
    card: &CharacterCard,
    persona_name: &str,
) -> Vec<Value> {
    if let Some(active_stat_data) = resolve_branch_stat_data(active_turns, card) {
        crate::service::performance::memory_table::build_memory_table_backfill_messages_with_mvu(
            tables,
            excerpts,
            &card.name,
            persona_name,
            Some(&active_stat_data),
        )
    } else {
        build_memory_table_backfill_messages(tables, excerpts, &card.name, persona_name)
    }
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
        self.save_single_session(&catalog, session_id)?;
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

        let base_tables = if base_tables_opt.is_empty() {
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
        let messages = build_branch_memory_table_backfill_messages(
            &base_tables,
            &excerpts,
            &active_turns,
            &card,
            &persona.name,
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
        let sanitized = sanitize_output(&raw_reply.content, SanitizeProfile::SidecarStructured);
        if let Some(err_kind) = sanitized.proxy_error {
            return Err(AppError::Other(err_kind.sidecar_message().to_string()));
        }
        let cleaned_reply = sanitized.clean_text;

        // Replay delta ops inside the catalog lock against the LATEST branch memory tables
        // so manual edits or concurrent turns submitted while Sidecar ran are never clobbered.
        let (updated_session, applied_ops) = {
            let mut catalog = self.lock_catalog();
            let target = catalog
                .sessions
                .iter_mut()
                .find(|s| s.id == session_id)
                .ok_or_else(|| {
                    AppError::NotFound(format!("Theater session '{session_id}' not found"))
                })?;
            target.ensure_story_tree();
            let applied_ops = if let Some(tid) = target_node_id {
                apply_sidecar_delta_and_propagate(target, tid, &cleaned_reply)
            } else {
                apply_manual_memory_table_refresh(
                    target,
                    resolved_leaf_id.as_deref(),
                    &cleaned_reply,
                )
            };
            let cloned = if applied_ops > 0 {
                target.updated_at = Utc::now().to_rfc3339();
                let cloned = target.clone();
                self.save_single_session(&catalog, session_id)?;
                cloned
            } else {
                target.clone()
            };
            (cloned, applied_ops)
        };
        Ok(json!({
            "session": updated_session,
            "appliedOps": applied_ops,
        }))
    }

    pub(crate) fn session_has_story_node(&self, session_id: &str, node_id: &str) -> bool {
        let mut catalog = self.lock_catalog();
        let Some(session) = catalog.sessions.iter_mut().find(|s| s.id == session_id) else {
            return false;
        };
        session.ensure_story_tree();
        session.story_nodes.iter().any(|n| n.id == node_id)
    }

    /// Spawn optional fire-and-forget post-turn maintenance tasks:
    /// 1) Zero-intrusion Sidecar memory-table sync (when enabled & mode == Sidecar), serialized
    ///    through a per-session FIFO queue so rapid consecutive turns are never dropped.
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
            let should_spawn = {
                let mut queues = self
                    .pending_memory_refresh_nodes
                    .lock()
                    .unwrap_or_else(|e| e.into_inner());
                enqueue_pending_memory_refresh(
                    &mut queues,
                    &updated_session.id,
                    turn_id,
                    PENDING_MEMORY_REFRESH_CAP,
                )
            };
            if should_spawn {
                let mgr = Arc::clone(self);
                let sid = updated_session.id.clone();
                let cfg = config.clone();
                let bus = event_bus.clone();
                tokio::spawn(async move {
                    struct DrainerPanicGuard<'a> {
                        queues: &'a Mutex<
                            std::collections::HashMap<String, std::collections::VecDeque<String>>,
                        >,
                        session_id: String,
                        armed: bool,
                    }
                    impl Drop for DrainerPanicGuard<'_> {
                        fn drop(&mut self) {
                            if self.armed {
                                let mut map =
                                    self.queues.lock().unwrap_or_else(|e| e.into_inner());
                                map.remove(&self.session_id);
                            }
                        }
                    }

                    let mut guard = DrainerPanicGuard {
                        queues: &mgr.pending_memory_refresh_nodes,
                        session_id: sid.clone(),
                        armed: true,
                    };

                    loop {
                        let next_tid = {
                            let mut queues = mgr
                                .pending_memory_refresh_nodes
                                .lock()
                                .unwrap_or_else(|e| e.into_inner());
                            pop_next_pending_memory_refresh(&mut queues, &sid)
                        };
                        let Some(next_tid) = next_tid else {
                            guard.armed = false;
                            break;
                        };

                        if !mgr.session_has_story_node(&sid, &next_tid) {
                            continue;
                        }

                        // If a manual refresh is currently in-flight for this session, wait briefly
                        // for it to release `refreshing_memory_sessions` instead of dropping this turn.
                        for _ in 0..300 {
                            let busy = mgr
                                .refreshing_memory_sessions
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

                        match mgr
                            .refresh_memory_tables_for_node(&sid, Some(&next_tid), &cfg)
                            .await
                        {
                            Ok(val) => {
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
                                            "turnId": next_tid,
                                            "appliedOps": ops,
                                        }),
                                    );
                                }
                            }
                            Err(err) => {
                                tracing::warn!(
                                    session_id = %sid,
                                    turn_id = %next_tid,
                                    "Theater Sidecar memory table sync failed: {err}"
                                );
                                emit_theater_event(
                                    &bus,
                                    EventKind::StateChanged,
                                    OperationStatus::Delta,
                                    json!({
                                        "domain": "theater",
                                        "event": "memory_tables_error",
                                        "sessionId": sid,
                                        "turnId": next_tid,
                                        "error": err.to_string(),
                                    }),
                                );
                            }
                        }
                    }
                });
            }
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
                    match mgr.archive_batch(&sid, None, None, &cfg).await {
                        Ok(val) => {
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
                                .and_then(|s| {
                                    serde_json::from_value::<TheaterSession>(s.clone()).ok()
                                })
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
                                match mgr.consolidate_chronicles(&sid, &cfg).await {
                                    Ok(grand_val) => {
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
                                    Err(err) => {
                                        tracing::warn!(
                                            session_id = %sid,
                                            "Theater auto chronicle consolidation failed: {err}"
                                        );
                                    }
                                }
                            }
                        }
                        Err(err) => {
                            tracing::warn!(
                                session_id = %sid,
                                "Theater auto chronicle archive failed: {err}"
                            );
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
            Some("disabled")
        };
        let raw_reply = client
            .chat_raw_messages_once(&eff_model, &assembled.messages, None, thinking)
            .await?;
        let sanitized = sanitize_output(&raw_reply.content, SanitizeProfile::SidecarPlainText);
        if let Some(err_kind) = sanitized.proxy_error {
            return Err(AppError::Other(err_kind.sidecar_message().to_string()));
        }
        let draft = strip_direct_narrative_tags_for_stream(&sanitized.clean_text)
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
            max_tokens: Some(1536),
            ..Default::default()
        };
        let thinking = if matches!(
            client.api_type(),
            crate::infra::loader::config::ProviderApiType::Gemini
                | crate::infra::loader::config::ProviderApiType::VertexAi
        ) {
            None
        } else {
            None
        };

        let raw_reply = client
            .chat_raw_messages_once(&eff_model, &messages, Some(&sampling), thinking)
            .await?;
        let sanitized = sanitize_output(&raw_reply.content, SanitizeProfile::SidecarStructured);
        if let Some(err_kind) = sanitized.proxy_error {
            return Err(AppError::Other(err_kind.sidecar_message().to_string()));
        }
        let sparks = parse_generated_sparks_list(&sanitized.clean_text);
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
            self.save_single_session(&catalog, session_id)?;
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
        let (session, card, persona, active_turns, captured_leaf_id) = {
            let mut catalog = self.lock_catalog();
            let session = catalog
                .sessions
                .iter_mut()
                .find(|s| s.id == session_id)
                .ok_or_else(|| {
                    AppError::NotFound(format!("Theater session '{session_id}' not found"))
                })?;
            session.ensure_story_tree();
            let leaf_id = session.active_leaf_id.clone();
            let turns = session.turns_for_node_path(leaf_id.as_deref());
            let session_clone = session.clone();
            let card = catalog
                .cards
                .iter()
                .find(|c| c.id == session_clone.card_id)
                .cloned()
                .ok_or_else(|| AppError::NotFound("Theater card missing".into()))?;
            let persona = resolve_effective_persona(&catalog, Some(&session_clone));
            (session_clone, card, persona, turns, leaf_id)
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
            session.resolve_branch_story_summary(captured_leaf_id.as_deref());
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
            max_tokens: Some(2048),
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
        let sanitized = sanitize_output(&raw_reply.content, SanitizeProfile::SidecarPlainText);
        if let Some(err_kind) = sanitized.proxy_error {
            return Err(AppError::Other(err_kind.sidecar_message().to_string()));
        }
        let final_summary = sanitized.clean_text.trim().to_string();
        if final_summary.is_empty() {
            return Err(AppError::Other("模型返回了空的前情提要，请稍后重试。".into()));
        }

        // Pin the generated summary to `captured_leaf_id` from before the LLM await so switching
        // branches mid-summarization never overwrites another branch's summary.
        let updated_session = {
            let mut catalog = self.lock_catalog();
            let target = catalog
                .sessions
                .iter_mut()
                .find(|s| s.id == session_id)
                .ok_or_else(|| {
                    AppError::NotFound(format!("Theater session '{session_id}' not found"))
                })?;
            target.ensure_story_tree();
            if let Some(ref leaf_id) = captured_leaf_id {
                if target.story_nodes.iter().any(|n| n.id == *leaf_id) {
                    target
                        .branch_summaries
                        .insert(leaf_id.clone(), final_summary.clone());
                }
                if target.active_leaf_id.as_deref() == Some(leaf_id.as_str()) {
                    target.story_summary = final_summary.clone();
                } else if !target.branch_summaries.is_empty() {
                    target.story_summary =
                        target.resolve_branch_story_summary(target.active_leaf_id.as_deref());
                }
            } else {
                target.set_branch_story_summary(final_summary.clone());
            }
            target.updated_at = Utc::now().to_rfc3339();
            let cloned = target.clone();
            self.save_single_session(&catalog, session_id)?;
            cloned
        };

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

    /// Resolve the LLM client & model used for CG prompt distillation, `st-chatu8` multi-image
    /// planning, and 1-click Visual DNA extraction.
    /// Precedence:
    /// 1. Explicit `drawing.distill_provider` + `drawing.distill_model`
    /// 2. Session `compaction.summary_provider` + `compaction.summary_model` (cheap sidecar model)
    /// 3. Session `provider_override` + `model_override`
    /// 4. Global `config.reason_primary`
    pub(super) fn resolve_distill_client_and_model(
        session: &TheaterSession,
        config: &RuntimeConfig,
    ) -> Result<(crate::infra::providers::openai_compat_client::OpenAiCompatClient, String)> {
        let clients = build_clients(config);
        let distill_provider = session
            .drawing
            .distill_provider
            .as_deref()
            .map(str::trim)
            .filter(|p| !p.is_empty() && clients.contains_key(*p));
        let distill_model = session
            .drawing
            .distill_model
            .as_deref()
            .map(str::trim)
            .filter(|m| !m.is_empty());
        if let (Some(p), Some(m)) = (distill_provider, distill_model) {
            if let Some(client) = clients.get(p).cloned() {
                return Ok((client, m.to_string()));
            }
        }
        Self::resolve_summary_client_and_model(session, config)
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
            max_tokens: Some(2048),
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
        let sanitized = sanitize_output(&raw_reply.content, SanitizeProfile::SidecarPlainText);
        if let Some(err_kind) = sanitized.proxy_error {
            return Err(AppError::Other(err_kind.sidecar_message().to_string()));
        }
        let content = sanitized.clean_text.trim().to_string();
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
        {
            let mut active = self
                .archiving_sessions
                .lock()
                .unwrap_or_else(|e| e.into_inner());
            if !active.insert(session_id.to_string()) {
                return Err(AppError::Other("当前篇章正在归档或合并卷宗中，请稍候。".into()));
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
            max_tokens: Some(2560),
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
        let sanitized = sanitize_output(&raw_reply.content, SanitizeProfile::SidecarPlainText);
        if let Some(err_kind) = sanitized.proxy_error {
            return Err(AppError::Other(err_kind.sidecar_message().to_string()));
        }
        let content = sanitized.clean_text.trim().to_string();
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

        let effective_bg_model = drawing_cfg
            .model
            .clone()
            .filter(|m| !m.trim().is_empty())
            .or_else(|| {
                drawing_cfg
                    .comfy_workflow_id
                    .clone()
                    .filter(|w| !w.trim().is_empty())
            })
            .or_else(|| {
                (drawing_cfg.provider.as_deref() == Some(MANAGED_COLAB_PROVIDER_ID))
                    .then(|| MANAGED_COLAB_WORKFLOW_ID.to_string())
            });
        let route_override = match (drawing_cfg.provider.clone(), effective_bg_model) {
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
        let effective_bg_provider = route_override
            .as_ref()
            .map(|r| r.provider.as_str())
            .or_else(|| {
                config
                    .image_primary
                    .is_enabled()
                    .then_some(config.image_primary.provider.as_str())
            });
        let cfg = self.runtime_config_with_managed_colab(config, effective_bg_provider);
        let bus = event_bus.clone();
        let sid = session_id.to_string();
        let tid = turn_id.to_string();
        let stag = spec.scene_tag.clone();
        let lighting_copy = next_lighting.clone();
        let bg_workflow_json = match self.resolve_comfy_workflow_json(
            config,
            effective_bg_provider,
            None,
            drawing_cfg.comfy_workflow_id.as_deref(),
            route_override.as_ref().map(|r| r.model.as_str()),
        ) {
            Ok(v) => v,
            Err(_) => return,
        };
        let opts = DrawingOptions {
            size: drawing_cfg.size.clone().or_else(|| Some("1536x1024".into())),
            quality: drawing_cfg.quality.clone(),
            negative_prompt: (!drawing_cfg.negative_prompt.trim().is_empty())
                .then(|| drawing_cfg.negative_prompt.trim().to_string()),
            comfy_workflow_json: bg_workflow_json,
            seed: None,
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
                            target.ensure_story_tree();
                            target.current_background_path = Some(path_str.clone());
                            if let Some(node) = target.story_nodes.iter_mut().find(|n| n.id == tid) {
                                node.stage_turn.background_path = Some(path_str.clone());
                            }
                            if let Some(turn) = target.turns.iter_mut().find(|t| t.id == tid) {
                                turn.background_path = Some(path_str.clone());
                            }
                            let user_tid = format!("user_{tid}");
                            if let Some(user_turn) = target.turns.iter_mut().find(|t| t.id == user_tid) {
                                user_turn.background_path = Some(path_str.clone());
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

    pub(super) fn runtime_config_with_managed_colab(
        &self,
        config: &RuntimeConfig,
        provider_name: Option<&str>,
    ) -> RuntimeConfig {
        let mut effective = config.clone();
        if provider_name == Some(MANAGED_COLAB_PROVIDER_ID) {
            self.colab_comfy.touch_activity();
            effective.providers.insert(
                MANAGED_COLAB_PROVIDER_ID.to_string(),
                crate::infra::loader::config::ProviderConfig {
                    model_parameters: Default::default(),
                    enabled_models: Vec::new(),
                    api_type: ProviderApiType::ComfyUi,
                    base_url: self.colab_comfy.local_base_url(),
                    api_key: String::new(),
                    api_keys: Vec::new(),
                    api_key_strategy: Default::default(),
                    timeout_seconds: 240,
                    max_tokens: 1024,
                    temperature: 0.0,
                },
            );
        }
        effective
    }

    pub(super) fn resolve_comfy_workflow_json(
        &self,
        config: &RuntimeConfig,
        provider_name: Option<&str>,
        explicit_workflow_id: Option<&str>,
        session_workflow_id: Option<&str>,
        model_fallback: Option<&str>,
    ) -> Result<Option<String>> {
        let Some(prov) = provider_name.map(str::trim).filter(|s| !s.is_empty()) else {
            return Ok(None);
        };
        let is_managed_colab = prov == MANAGED_COLAB_PROVIDER_ID;
        let is_comfy = is_managed_colab
            || config
                .providers
                .get(prov)
                .is_some_and(|cfg| cfg.api_type == ProviderApiType::ComfyUi);
        if !is_comfy {
            return Ok(None);
        }
        let wf_id = explicit_workflow_id
            .or(session_workflow_id)
            .or(model_fallback)
            .or_else(|| is_managed_colab.then_some(MANAGED_COLAB_WORKFLOW_ID))
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .ok_or_else(|| {
                AppError::Config(
                    "已选择 ComfyUI 供应商，请先在「本幕插画工坊」导入并选择一份工作流 JSON 模板。".into(),
                )
            })?;
        match comfyui_image::load_comfy_workflow(&self.project_root, wf_id) {
            Ok(record) => Ok(Some(record.workflow_json)),
            Err(_) if is_managed_colab && wf_id == MANAGED_COLAB_WORKFLOW_ID => {
                let variant = self.colab_comfy.get_config().anima_variant;
                Ok(Some(comfyui_image::starter_anima_workflow_json(Some(
                    &variant,
                ))))
            }
            Err(err) => Err(err),
        }
    }

    pub fn list_comfy_workflows(&self) -> Result<Value> {
        let list = comfyui_image::list_comfy_workflows(&self.project_root)?;
        Ok(json!({ "workflows": list }))
    }

    pub fn import_comfy_workflow(
        &self,
        name: &str,
        description: Option<&str>,
        raw_json: Option<&str>,
        starter_template: Option<&str>,
        explicit_id: Option<&str>,
        auto_map: bool,
    ) -> Result<Value> {
        let starter_owned;
        let payload = if starter_template == Some("anima3") {
            starter_owned = comfyui_image::starter_anima3_workflow_json();
            starter_owned.as_str()
        } else {
            raw_json
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .ok_or_else(|| AppError::Config("请提供 ComfyUI API 格式工作流 JSON。".into()))?
        };
        let (record, summary) = comfyui_image::import_comfy_workflow(
            &self.project_root,
            name,
            description,
            payload,
            explicit_id,
            auto_map,
        )?;
        let node_count = serde_json::from_str::<Value>(&record.workflow_json)
            .ok()
            .and_then(|v| v.as_object().map(|m| m.len()))
            .unwrap_or(0);
        Ok(json!({
            "workflow": {
                "id": record.id,
                "name": record.name,
                "description": record.description,
                "updatedAt": record.updated_at,
                "placeholders": record.placeholders,
                "nodeCount": node_count,
            },
            "autoMapSummary": summary,
        }))
    }

    pub fn delete_comfy_workflow(&self, workflow_id: &str) -> Result<bool> {
        comfyui_image::delete_comfy_workflow(&self.project_root, workflow_id)
    }

    pub async fn probe_comfyui(
        &self,
        config: &RuntimeConfig,
        provider_name: Option<&str>,
        explicit_base_url: Option<&str>,
    ) -> Result<Value> {
        let (base_url, api_key) = if let Some(url) = explicit_base_url
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            (url.to_string(), String::new())
        } else if let Some(prov) = provider_name.map(str::trim).filter(|s| !s.is_empty()) {
            if prov == MANAGED_COLAB_PROVIDER_ID {
                self.colab_comfy.touch_activity();
                (self.colab_comfy.local_base_url(), String::new())
            } else {
                let cfg = config
                    .providers
                    .get(prov)
                    .ok_or_else(|| AppError::NotFound(format!("未找到供应商「{prov}」")))?;
                (cfg.base_url.clone(), cfg.primary_api_key().to_string())
            }
        } else {
            return Err(AppError::Config("请指定要测试的 ComfyUI 供应商或地址。".into()));
        };
        let res = comfyui_image::probe_comfyui_server(&base_url, &api_key).await;
        serde_json::to_value(res).map_err(AppError::from)
    }

    pub(super) fn spawn_post_turn_auto_cg(
        self: &Arc<Self>,
        updated_session: &TheaterSession,
        turn_id: &str,
        config: &RuntimeConfig,
        event_bus: &EventBus,
    ) {
        if !updated_session.drawing.auto_cg {
            return;
        }
        let has_route = updated_session
            .drawing
            .provider
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .is_some_and(|p| {
                if p == MANAGED_COLAB_PROVIDER_ID {
                    return true;
                }
                let is_comfy = config
                    .providers
                    .get(p)
                    .is_some_and(|c| c.api_type == ProviderApiType::ComfyUi);
                if is_comfy {
                    updated_session
                        .drawing
                        .comfy_workflow_id
                        .as_deref()
                        .or(updated_session.drawing.model.as_deref())
                        .is_some_and(|s| !s.trim().is_empty())
                } else {
                    updated_session
                        .drawing
                        .model
                        .as_deref()
                        .is_some_and(|s| !s.trim().is_empty())
                }
            })
            || config.image_primary.is_enabled();
        if !has_route {
            return;
        }

        let mgr = Arc::clone(self);
        let sid = updated_session.id.clone();
        let tid = turn_id.to_string();
        let cfg = config.clone();
        let bus = event_bus.clone();
        let has_chatu8 = updated_session
            .drawing
            .chatu8_preset_id
            .as_deref()
            .map(str::trim)
            .is_some_and(|s| !s.is_empty());

        tokio::spawn(async move {
            {
                let mut active = mgr
                    .generating_cg_sessions
                    .lock()
                    .unwrap_or_else(|e| e.into_inner());
                if !active.insert(sid.clone()) {
                    return;
                }
            }
            struct AutoCgGuard {
                mgr: Arc<TheaterManager>,
                sid: String,
            }
            impl Drop for AutoCgGuard {
                fn drop(&mut self) {
                    let mut active = self
                        .mgr
                        .generating_cg_sessions
                        .lock()
                        .unwrap_or_else(|e| e.into_inner());
                    active.remove(&self.sid);
                }
            }
            let _guard = AutoCgGuard {
                mgr: Arc::clone(&mgr),
                sid: sid.clone(),
            };

            if has_chatu8 {
                match mgr
                    .plan_inline_illustrations_for_turn(&sid, &tid, &cfg, None, None, None)
                    .await
                {
                    Ok(_) => {
                        emit_theater_event(
                            &bus,
                            EventKind::StateChanged,
                            OperationStatus::Delta,
                            json!({
                                "domain": "theater",
                                "event": "inline_cg_updated",
                                "sessionId": sid,
                                "turnId": tid,
                                "phase": "planned",
                            }),
                        );
                        if let Err(err) = mgr
                            .render_all_inline_illustrations(&sid, &tid, &cfg, &bus)
                            .await
                        {
                            tracing::warn!("Theater auto inline-CG render error: {err}");
                        }
                    }
                    Err(err) => {
                        tracing::warn!("Theater auto inline-CG planning failed: {err}");
                        emit_theater_event(
                            &bus,
                            EventKind::StateChanged,
                            OperationStatus::Delta,
                            json!({
                                "domain": "theater",
                                "event": "cg_error",
                                "sessionId": sid,
                                "turnId": tid,
                                "error": err.to_string(),
                            }),
                        );
                    }
                }
                return;
            }

            match mgr
                .generate_cg_for_turn(&sid, &tid, &cfg, TheaterGenerateCgOptions::default())
                .await
            {
                Ok(val) => {
                    if let Some(img_path) = val.get("imagePath").and_then(Value::as_str) {
                        emit_theater_event(
                            &bus,
                            EventKind::StateChanged,
                            OperationStatus::Delta,
                            json!({
                                "domain": "theater",
                                "event": "cg_ready",
                                "sessionId": sid,
                                "turnId": tid,
                                "imagePath": img_path,
                                "status": val.get("status").and_then(Value::as_str).unwrap_or("generated"),
                            }),
                        );
                    }
                }
                Err(err) => {
                    tracing::warn!("Theater auto-CG generation failed: {err}");
                    emit_theater_event(
                        &bus,
                        EventKind::StateChanged,
                        OperationStatus::Delta,
                        json!({
                            "domain": "theater",
                            "event": "cg_error",
                            "sessionId": sid,
                            "turnId": tid,
                            "error": err.to_string(),
                        }),
                    );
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
        let (prompt, used_llm, _) = self
            .resolve_visual_prompt_for_turn_with_overrides(
                session,
                card,
                turn,
                config,
                allow_llm_distill,
                None,
                None,
                None,
            )
            .await;
        (prompt, used_llm)
    }

    pub(super) async fn resolve_visual_prompt_for_turn_with_overrides(
        &self,
        session: &TheaterSession,
        card: &CharacterCard,
        turn: &TheaterTurn,
        config: &RuntimeConfig,
        allow_llm_distill: bool,
        prompt_template_override: Option<&str>,
        style_prefix_override: Option<&str>,
        custom_distill_override: Option<&str>,
    ) -> (String, bool, Option<String>) {
        let effective_style_prefix = style_prefix_override
            .unwrap_or(session.drawing.style_prefix.as_str())
            .trim();
        let mut deterministic = build_deterministic_cg_prompt(
            card,
            turn,
            session.current_scene_tag.as_deref(),
            session.current_lighting.as_deref(),
            effective_style_prefix,
        );
        if session.drawing.use_visual_continuity {
            if let Some(primary_dna) = session
                .drawing
                .visual_dna_map
                .get(card.name.trim())
                .map(String::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
            {
                if !deterministic
                    .to_ascii_lowercase()
                    .contains(&primary_dna.to_ascii_lowercase())
                {
                    deterministic = format!("{primary_dna}, {deterministic}");
                }
            }
        }
        if !allow_llm_distill {
            return (deterministic, false, None);
        }

        let cleaned_prose = extract_clean_turn_prose_for_cg(turn);
        if cleaned_prose.is_empty() {
            return (deterministic, false, None);
        }

        let Ok((client, llm_model)) = Self::resolve_distill_client_and_model(session, config) else {
            return (deterministic, false, None);
        };

        let worldbooks = if session.drawing.use_visual_continuity {
            let catalog = self.lock_catalog();
            collect_active_worldbooks(&catalog, session, Some(card))
        } else {
            Vec::new()
        };

        let template = prompt_template_override
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or(session.drawing.prompt_template.trim());
        let custom_instruction = custom_distill_override
            .unwrap_or(session.drawing.custom_distill_prompt.as_str())
            .trim();
        let style_note = if effective_style_prefix.is_empty() {
            match template {
                "anima3_hybrid" => String::new(),
                "danbooru_tags" => "masterpiece, best quality, anime illustration".to_string(),
                "moss_nl" => "best quality, highres, detailed anime illustration".to_string(),
                _ => "Japanese anime light novel illustration, painterly cinematic lighting, expressive character art, clean composition".to_string(),
            }
        } else {
            effective_style_prefix.to_string()
        };
        let continuity_pack = if session.drawing.use_visual_continuity {
            build_visual_continuity_context(session, card, &worldbooks, turn, &cleaned_prose)
        } else {
            let char_desc: String = card.description.trim().chars().take(600).collect();
            format!("Character: {}\nAppearance & Bio: {char_desc}", card.name)
        };
        let prose_excerpt: String = cleaned_prose.chars().take(1800).collect();
        let scene = session.current_scene_tag.as_deref().unwrap_or("unspecified");
        let lighting = session.current_lighting.as_deref().unwrap_or("cinematic");

        let (system_prompt, user_msg) = match template {
            "anima3_hybrid" => (
                "You are an expert anime image-prompt engineer following the Anima3 V89 single-line protocol. Output ONLY one lowercase English prompt line with no preamble, no markdown fences, and no negative prompt terms.",
                format!(
                    "{continuity_pack}\nScene Tag: {scene}\nOptional Style Prefix: {style_note}\n\nStory Passage:\n{prose_excerpt}\n\nWrite ONE Anima3 V89-compliant single-line lowercase English prompt (comma+space separated, spaces not underscores in multi-word tags):\n- Strict slot order: sfw/nsfw -> count/gender (e.g. 1girl, solo or 1girl, 1boy) -> camera/shot/angle/focal -> LEADING natural-language sentence (subjects, spatial relation & composition ONLY, ending with a period, NO environment in NL) -> character group(s) (immutable appearance DNA + CURRENT story clothing/state, pose, expression) -> environment/weather/mood tags AT THE VERY END.\n- FORBIDDEN: quality tags (masterpiece, best quality, score_*), artist names, weight syntax `(tag:1.2)`, underscores in Danbooru tags, and lighting/color-grade/optical tags (no sidelighting, natural lighting, bokeh, dramatic shadows; keep weather like rain/snow/fog/steam only).\n- Strictly visual positive prompt only—no speech bubbles, no UI, no watermarks. Output ONLY the single prompt line.",
                ),
            ),
            "moss_nl" => (
                "You are an expert visual-novel prompt engineer following the Moss V22 natural-language protocol. Output ONLY one lowercase English prompt line with no preamble, no markdown fences, and no negative prompt terms.",
                format!(
                    "{continuity_pack}\nScene Tag: {scene}\nLighting: {lighting}\nDesired Style: {style_note}\n\nStory Passage:\n{prose_excerpt}\n\nWrite ONE Moss V22-compliant single-line lowercase English prompt:\n- Slot order: optional quality -> subject count (1girl / 1boy / etc.) -> character name(s) -> camera/shot/angle tag -> cohesive natural-language description covering immutable appearance DNA, CURRENT story clothing/state, concrete pose & body-part interactions, vivid facial expression & gaze, and setting/lighting/atmosphere.\n- Use spaces instead of underscores for multi-word tags. Lighting and atmospheric tags ARE allowed.\n- Strictly visual positive prompt only—no speech bubbles, no UI, no meta-commentary, no watermarks. Output ONLY the single prompt line.",
                ),
            ),
            "danbooru_tags" => (
                "You are an expert anime Danbooru tag prompt engineer for Illustrious/NoobAI/SDXL models. Output ONLY comma-separated English Danbooru tags with no preamble, no prose paragraphs, no markdown fences, and no negative tags.",
                format!(
                    "{continuity_pack}\nScene Tag: {scene}\nLighting: {lighting}\nDesired Style: {style_note}\n\nStory Passage:\n{prose_excerpt}\n\nConvert the most iconic visual moment of this passage into 25-45 comma-separated English Danbooru tags covering: quality tags, subject count (e.g. 1girl / 1boy), immutable hair/eye color & traits from Visual DNA, CURRENT story outfit/state details, pose, facial expression, camera angle/framing, background setting, lighting, and atmosphere. Strictly visual positive tags only—no speech bubbles, no text/UI, no negative tags. Output ONLY the comma-separated tag list.",
                ),
            ),
            "custom" if !custom_instruction.is_empty() => (
                "You are an expert visual-novel art director converting story passages into image-generation prompts. Follow the user's custom formatting instructions strictly and output ONLY the final prompt text with no preamble or markdown fences.",
                format!(
                    "{continuity_pack}\nScene Tag: {scene}\nLighting: {lighting}\nDesired Style: {style_note}\n\nStory Passage:\n{prose_excerpt}\n\nCustom Prompt Formatting Instructions:\n{custom_instruction}\n\nOutput ONLY the final visual prompt text.",
                ),
            ),
            _ => (
                "You are an expert visual-novel art director who converts narrative passages into crisp, vivid, self-contained image-generation prompts. Output only the raw visual prompt with no preamble or markdown fences.",
                format!(
                    "{continuity_pack}\nScene Tag: {scene}\nLighting: {lighting}\nDesired Style: {style_note}\n\nStory Passage:\n{prose_excerpt}\n\nWrite ONE rich, concrete English image-generation prompt (90-180 words) depicting the single most iconic visual moment of this passage. Describe: immutable subject appearance (hair/eyes/build), CURRENT clothing & physical state from the story, posture, facial expression, camera framing, environment details, color palette, and lighting. Keep it strictly visual—no speech bubbles, no UI, no captions, no meta-commentary, no watermarks. Output ONLY the prompt text.",
                ),
            ),
        };
        let messages = vec![
            json!({
                "role": "system",
                "content": system_prompt
            }),
            json!({
                "role": "user",
                "content": user_msg
            }),
        ];
        let sampling = crate::domain::stage::SamplingParams {
            max_tokens: Some(2048),
            temperature: Some(0.42),
            ..Default::default()
        };
        match client
            .chat_raw_messages_once(&llm_model, &messages, Some(&sampling), None)
            .await
        {
            Ok(reply) => sanitize_distilled_cg_prompt_reply(
                &reply.content,
                effective_style_prefix,
                &deterministic,
                &llm_model,
            ),
            Err(err) => (
                deterministic,
                false,
                Some(format!(
                    "提炼模型「{llm_model}」调用失败（{err}），已自动回退为本地规则提示词。"
                )),
            ),
        }
    }

    pub async fn draft_cg_prompt_for_turn(
        &self,
        session_id: &str,
        turn_id: &str,
        config: &RuntimeConfig,
    ) -> Result<Value> {
        self.draft_cg_prompt_for_turn_with_overrides(
            session_id, turn_id, config, None, None, None,
        )
        .await
    }

    pub async fn draft_cg_prompt_for_turn_with_overrides(
        &self,
        session_id: &str,
        turn_id: &str,
        config: &RuntimeConfig,
        prompt_template_override: Option<&str>,
        style_prefix_override: Option<&str>,
        custom_distill_override: Option<&str>,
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

        let (prompt, used_llm, warning) = self
            .resolve_visual_prompt_for_turn_with_overrides(
                &session,
                &card,
                &turn,
                config,
                session.drawing.distill_prompt_with_llm,
                prompt_template_override,
                style_prefix_override,
                custom_distill_override,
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
            "warning": warning,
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
        let explicit_workflow_id = opts
            .comfy_workflow_id
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .or_else(|| {
                session
                    .drawing
                    .comfy_workflow_id
                    .as_deref()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
            });
        let explicit_model = opts
            .model
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .or_else(|| session.drawing.model.as_deref().filter(|s| !s.trim().is_empty()))
            .or(explicit_workflow_id);
        let route_override = match (explicit_provider, explicit_model) {
            (Some(p), Some(m)) => Some(DrawingRoute {
                provider: p.to_string(),
                model: m.to_string(),
            }),
            _ => None,
        };
        let effective_provider = route_override
            .as_ref()
            .map(|r| r.provider.as_str())
            .or_else(|| {
                config
                    .image_primary
                    .is_enabled()
                    .then_some(config.image_primary.provider.as_str())
            });
        let comfy_workflow_json = self.resolve_comfy_workflow_json(
            config,
            effective_provider,
            opts.comfy_workflow_id.as_deref(),
            session.drawing.comfy_workflow_id.as_deref(),
            explicit_model.or_else(|| {
                config
                    .image_primary
                    .is_enabled()
                    .then_some(config.image_primary.model.as_str())
            }),
        )?;
        let effective_negative_prompt = opts
            .negative_prompt
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .or_else(|| {
                let saved = session.drawing.negative_prompt.trim();
                (!saved.is_empty()).then_some(saved)
            })
            .map(ToOwned::to_owned);

        let is_comfy = effective_provider == Some(MANAGED_COLAB_PROVIDER_ID)
            || effective_provider
                .and_then(|p| config.providers.get(p))
                .is_some_and(|c| c.api_type == ProviderApiType::ComfyUi);
        let desired_cg_size = opts
            .size
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .or(session.drawing.size.as_deref())
            .map(|raw_sz| {
                if is_comfy {
                    raw_sz.to_string()
                } else {
                    map_size_for_non_comfy_provider(raw_sz)
                }
            })
            .or_else(|| Some("1536x1024".into()));

        let drawing_options = DrawingOptions {
            size: desired_cg_size,
            quality: opts
                .quality
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(ToOwned::to_owned)
                .or_else(|| session.drawing.quality.clone()),
            negative_prompt: effective_negative_prompt,
            comfy_workflow_json,
            seed: None,
        };

        let is_elaina_card = card.id == BUILTIN_ELAINA_CARD_ID;
        let use_card_ref = opts
            .use_card_reference
            .unwrap_or(session.drawing.use_card_reference);
        let use_elaina_settei = is_elaina_card && use_card_ref && !is_comfy;
        let extra_references = if !use_elaina_settei && use_card_ref {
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
            use_elaina_settei,
            force_regenerate: opts.force || opts.prompt.is_some(),
            extra_references,
        };

        let effective_config =
            self.runtime_config_with_managed_colab(config, effective_provider);
        let resolution = self
            .scene_visuals
            .resolve_or_generate_with_params(
                &effective_config,
                &key,
                &prompt,
                &drawing_options,
                &gen_params,
            )
            .await?;

        if let Some(path) = &resolution.image_path {
            let path_str = path.to_string_lossy().to_string();
            let mut catalog = self.lock_catalog();
            if let Some(session) = catalog.sessions.iter_mut().find(|s| s.id == session_id) {
                if let Some(t) = session.turns.iter_mut().find(|t| t.id == turn_id) {
                    t.cg_path = Some(path_str.clone());
                    t.cg_prompt = Some(prompt.clone());
                }
                for node in &mut session.story_nodes {
                    if node.stage_turn.id == turn_id || node.id == turn_id {
                        node.stage_turn.cg_path = Some(path_str.clone());
                        node.stage_turn.cg_prompt = Some(prompt.clone());
                    }
                }
                session.updated_at = Utc::now().to_rfc3339();
            }
            self.save_single_session(&catalog, session_id)?;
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

    pub fn list_chatu8_presets(&self) -> Result<Value> {
        let presets = chatu8_preset::list_chatu8_presets(&self.project_root)?;
        Ok(json!({ "presets": presets }))
    }

    pub fn import_chatu8_preset(
        &self,
        raw_json: &str,
        name_override: Option<&str>,
        explicit_id: Option<&str>,
    ) -> Result<Value> {
        let summary = chatu8_preset::import_chatu8_preset(
            &self.project_root,
            raw_json,
            name_override,
            explicit_id,
        )?;
        Ok(json!({ "preset": summary }))
    }

    pub fn delete_chatu8_preset(&self, preset_id: &str) -> Result<bool> {
        chatu8_preset::delete_chatu8_preset(&self.project_root, preset_id)
    }

    /// Run an imported `st-chatu8` multi-image prompt preset against a turn's prose,
    /// parse `<images><image><regex>/<title_styled>/<size>/<prompts>` blocks, and persist
    /// them as `inline_illustrations` (`status: "planned"`) on the turn.
    pub async fn plan_inline_illustrations_for_turn(
        &self,
        session_id: &str,
        turn_id: &str,
        config: &RuntimeConfig,
        preset_id_override: Option<&str>,
        image_count_override: Option<u32>,
        user_requirement: Option<&str>,
    ) -> Result<Value> {
        let (session, card, worldbooks, turn) = {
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
            let worldbooks = collect_active_worldbooks(&catalog, &session, Some(&card));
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
            (session, card, worldbooks, turn)
        };

        let preset_id = preset_id_override
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .or_else(|| {
                session
                    .drawing
                    .chatu8_preset_id
                    .as_deref()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
            })
            .ok_or_else(|| {
                AppError::Config("未选择 st-chatu8 多图预设，请先在插画工坊导入并选择预设。".into())
            })?;
        let preset = chatu8_preset::load_chatu8_preset(&self.project_root, preset_id)?;

        let prose = extract_clean_turn_prose_for_cg(&turn);
        if prose.trim().is_empty() {
            return Err(AppError::Parse("当前页面没有可供分镜规划的正文内容。".into()));
        }

        let visual_ctx = if session.drawing.use_visual_continuity {
            Some(build_visual_continuity_context(
                &session,
                &card,
                &worldbooks,
                &turn,
                &prose,
            ))
        } else {
            None
        };

        let count_opt = image_count_override.or(session.drawing.chatu8_image_count);
        let compiled = chatu8_preset::compile_chatu8_messages_with_context(
            &preset,
            &prose,
            user_requirement.unwrap_or(""),
            count_opt,
            visual_ctx.as_deref(),
            Some(&session.drawing.visual_dna_map),
        );

        let (client, llm_model) = Self::resolve_distill_client_and_model(&session, config)?;

        let sampling = crate::domain::stage::SamplingParams {
            max_tokens: Some(4096),
            temperature: Some(0.55),
            ..Default::default()
        };
        let reply = client
            .chat_raw_messages_once(&llm_model, &compiled.messages, Some(&sampling), None)
            .await?;
        if let Some(reason) = super::persona_analyzer::detect_proxy_empty_or_html_error(
            &reply.content,
        ) {
            return Err(AppError::Other(format!(
                "多图分镜规划模型「{llm_model}」返回异常：{reason}"
            )));
        }

        let planned = chatu8_preset::parse_chatu8_images_output_with_dna(
            &reply.content,
            Some(&compiled.payload_tag),
            Some(&session.drawing.visual_dna_map),
        );
        if planned.is_empty() {
            return Err(AppError::Parse(
                "LLM 未输出可解析的 <image><prompts>...</prompts></image> 块，请检查所选对话模型或重试。".into(),
            ));
        }

        let illustrations: Vec<TheaterInlineIllustration> = planned
            .into_iter()
            .enumerate()
            .map(|(idx, item)| TheaterInlineIllustration {
                id: format!("icg_{}_{}", Utc::now().timestamp_millis(), idx + 1),
                anchor_text: item.anchor_text,
                title: item.title,
                prompt: item.prompt,
                size: item.size,
                layout_json: item.layout_json,
                image_path: None,
                status: "planned".into(),
                error: None,
            })
            .collect();

        let updated_session = {
            let mut catalog = self.lock_catalog();
            let target = catalog
                .sessions
                .iter_mut()
                .find(|s| s.id == session_id)
                .ok_or_else(|| {
                    AppError::NotFound(format!("Theater session '{session_id}' not found"))
                })?;
            if let Some(t) = target.turns.iter_mut().find(|t| t.id == turn_id) {
                t.inline_illustrations = illustrations.clone();
            }
            for node in &mut target.story_nodes {
                if node.stage_turn.id == turn_id || node.id == turn_id {
                    node.stage_turn.inline_illustrations = illustrations.clone();
                }
            }
            target.updated_at = Utc::now().to_rfc3339();
            let cloned = target.clone();
            self.save_single_session(&catalog, session_id)?;
            cloned
        };

        Ok(json!({
            "session": updated_session,
            "illustrations": illustrations,
            "activeEntries": compiled.active_entry_count,
            "triggeredEntries": compiled.triggered_entry_count,
        }))
    }

    /// Render one planned inline illustration via the active drawing backend (ComfyUI / OpenAI / Gemini / Vertex).
    pub async fn render_inline_illustration(
        &self,
        session_id: &str,
        turn_id: &str,
        illustration_id: &str,
        config: &RuntimeConfig,
        opts: TheaterGenerateCgOptions,
        event_bus: Option<&EventBus>,
    ) -> Result<Value> {
        let (session, card, turn, target_item) = {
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
            let item = turn
                .inline_illustrations
                .iter()
                .find(|i| i.id == illustration_id)
                .cloned()
                .ok_or_else(|| AppError::NotFound("未找到目标内嵌插图条目".into()))?;
            (session, card, turn, item)
        };

        let prompt = opts
            .prompt
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or(target_item.prompt.as_str())
            .to_string();

        let explicit_provider = opts
            .provider
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .or_else(|| session.drawing.provider.as_deref().filter(|s| !s.trim().is_empty()));
        let explicit_workflow_id = opts
            .comfy_workflow_id
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .or_else(|| {
                session
                    .drawing
                    .comfy_workflow_id
                    .as_deref()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
            });
        let explicit_model = opts
            .model
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .or_else(|| session.drawing.model.as_deref().filter(|s| !s.trim().is_empty()))
            .or(explicit_workflow_id);
        let route_override = match (explicit_provider, explicit_model) {
            (Some(p), Some(m)) => Some(DrawingRoute {
                provider: p.to_string(),
                model: m.to_string(),
            }),
            _ => None,
        };
        let effective_provider = route_override
            .as_ref()
            .map(|r| r.provider.as_str())
            .or_else(|| {
                config
                    .image_primary
                    .is_enabled()
                    .then_some(config.image_primary.provider.as_str())
            });
        let is_comfy = effective_provider == Some(MANAGED_COLAB_PROVIDER_ID)
            || effective_provider
                .and_then(|p| config.providers.get(p))
                .is_some_and(|c| c.api_type == ProviderApiType::ComfyUi);
        let comfy_workflow_json = self.resolve_comfy_workflow_json(
            config,
            effective_provider,
            opts.comfy_workflow_id.as_deref(),
            session.drawing.comfy_workflow_id.as_deref(),
            explicit_model.or_else(|| {
                config
                    .image_primary
                    .is_enabled()
                    .then_some(config.image_primary.model.as_str())
            }),
        )?;

        let desired_size = opts
            .size
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .or(target_item.size.as_deref())
            .or(session.drawing.size.as_deref())
            .map(|raw_sz| {
                if is_comfy {
                    raw_sz.to_string()
                } else {
                    map_size_for_non_comfy_provider(raw_sz)
                }
            });

        let effective_negative_prompt = opts
            .negative_prompt
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .or_else(|| {
                let saved = session.drawing.negative_prompt.trim();
                (!saved.is_empty()).then_some(saved)
            })
            .map(ToOwned::to_owned);

        let drawing_options = DrawingOptions {
            size: desired_size,
            quality: opts
                .quality
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(ToOwned::to_owned)
                .or_else(|| session.drawing.quality.clone()),
            negative_prompt: effective_negative_prompt,
            comfy_workflow_json,
            seed: None,
        };

        let is_elaina_card = card.id == BUILTIN_ELAINA_CARD_ID;
        let use_card_ref = opts
            .use_card_reference
            .unwrap_or(session.drawing.use_card_reference);
        let use_elaina_settei = is_elaina_card && use_card_ref && !is_comfy;
        let extra_references = if !use_elaina_settei && use_card_ref {
            let emotion = turn.beats.last().map(|b| b.emotion.as_str());
            load_card_reference_image(&card, emotion).into_iter().collect()
        } else {
            Vec::new()
        };

        let cg_tag = format!("icg_{}_{}", turn.id, illustration_id);
        let key = SceneCacheKey::new(
            SceneVisualKind::EventCg,
            &cg_tag,
            session.current_lighting.as_deref(),
            Some("inline_cg"),
        );
        let effective_config =
            self.runtime_config_with_managed_colab(config, effective_provider);
        let gen_params = SceneGenerationParams {
            route_override,
            use_elaina_settei,
            force_regenerate: opts.force || target_item.image_path.is_some(),
            extra_references,
        };

        let gen_res = self
            .scene_visuals
            .resolve_or_generate_with_params(
                &effective_config,
                &key,
                &prompt,
                &drawing_options,
                &gen_params,
            )
            .await;

        let (next_status, next_path, next_err) = match gen_res {
            Ok(res) if res.image_path.is_some() => (
                "ready".to_string(),
                res.image_path.map(|p| p.to_string_lossy().to_string()),
                None,
            ),
            Ok(res) => (
                "error".to_string(),
                None,
                Some(
                    res.detail
                        .unwrap_or_else(|| "未配置绘图模型或工作流".into()),
                ),
            ),
            Err(err) => ("error".to_string(), None, Some(err.to_string())),
        };

        let mut updated_item = target_item.clone();
        updated_item.prompt = prompt;
        updated_item.status = next_status.clone();
        if next_path.is_some() {
            updated_item.image_path = next_path.clone();
        }
        updated_item.error = next_err.clone();

        let updated_session = {
            let mut catalog = self.lock_catalog();
            let target = catalog
                .sessions
                .iter_mut()
                .find(|s| s.id == session_id)
                .ok_or_else(|| {
                    AppError::NotFound(format!("Theater session '{session_id}' not found"))
                })?;
            if let Some(t) = target.turns.iter_mut().find(|t| t.id == turn_id) {
                if let Some(slot) = t
                    .inline_illustrations
                    .iter_mut()
                    .find(|i| i.id == illustration_id)
                {
                    *slot = updated_item.clone();
                }
            }
            for node in &mut target.story_nodes {
                if node.stage_turn.id == turn_id || node.id == turn_id {
                    if let Some(slot) = node
                        .stage_turn
                        .inline_illustrations
                        .iter_mut()
                        .find(|i| i.id == illustration_id)
                    {
                        *slot = updated_item.clone();
                    }
                }
            }
            target.updated_at = Utc::now().to_rfc3339();
            let cloned = target.clone();
            self.save_single_session(&catalog, session_id)?;
            cloned
        };

        if let Some(bus) = event_bus {
            emit_theater_event(
                bus,
                EventKind::StateChanged,
                OperationStatus::Delta,
                json!({
                    "domain": "theater",
                    "event": "inline_cg_updated",
                    "sessionId": session_id,
                    "turnId": turn_id,
                    "illustrationId": illustration_id,
                    "status": next_status,
                }),
            );
        }

        if let Some(err_msg) = next_err {
            return Err(AppError::Api(err_msg));
        }

        Ok(json!({
            "session": updated_session,
            "illustration": updated_item,
        }))
    }

    pub async fn render_all_inline_illustrations(
        &self,
        session_id: &str,
        turn_id: &str,
        config: &RuntimeConfig,
        event_bus: &EventBus,
    ) -> Result<Value> {
        let pending_ids: Vec<String> = {
            let catalog = self.lock_catalog();
            let session = catalog
                .sessions
                .iter()
                .find(|s| s.id == session_id)
                .ok_or_else(|| {
                    AppError::NotFound(format!("Theater session '{session_id}' not found"))
                })?;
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
                .ok_or_else(|| AppError::NotFound("Theater turn not found".into()))?;
            turn.inline_illustrations
                .iter()
                .filter(|i| i.status != "ready" || i.image_path.is_none())
                .map(|i| i.id.clone())
                .collect()
        };

        let mut rendered = 0usize;
        let mut failed = 0usize;
        for id in pending_ids {
            match self
                .render_inline_illustration(
                    session_id,
                    turn_id,
                    &id,
                    config,
                    TheaterGenerateCgOptions::default(),
                    Some(event_bus),
                )
                .await
            {
                Ok(_) => rendered += 1,
                Err(_) => failed += 1,
            }
        }
        let session = self.get_session(session_id)?;
        Ok(json!({
            "session": session,
            "rendered": rendered,
            "failed": failed,
        }))
    }

    pub fn delete_inline_illustration(
        &self,
        session_id: &str,
        turn_id: &str,
        illustration_id: &str,
    ) -> Result<TheaterSession> {
        let mut catalog = self.lock_catalog();
        let target = catalog
            .sessions
            .iter_mut()
            .find(|s| s.id == session_id)
            .ok_or_else(|| {
                AppError::NotFound(format!("Theater session '{session_id}' not found"))
            })?;
        if let Some(t) = target.turns.iter_mut().find(|t| t.id == turn_id) {
            t.inline_illustrations.retain(|i| i.id != illustration_id);
        }
        for node in &mut target.story_nodes {
            if node.stage_turn.id == turn_id || node.id == turn_id {
                node.stage_turn
                    .inline_illustrations
                    .retain(|i| i.id != illustration_id);
            }
        }
        target.updated_at = Utc::now().to_rfc3339();
        let cloned = target.clone();
        self.save_single_session(&catalog, session_id)?;
        Ok(cloned)
    }

    /// 1-click AI extraction of immutable character appearance anchors (Visual DNA) from the
    /// character card, embedded/linked worldbooks, and recent story turns. Merges extracted
    /// entries into `session.drawing.visual_dna_map` and persists via `save_single_session`.
    pub async fn extract_visual_dna_for_session(
        &self,
        session_id: &str,
        config: &RuntimeConfig,
    ) -> Result<Value> {
        let (session, card, worldbooks, recent_prose) = {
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
            let worldbooks = collect_active_worldbooks(&catalog, &session, Some(&card));
            let path = session.path_to_node(session.active_leaf_id.as_deref());
            let recent: String = path
                .iter()
                .rev()
                .take(4)
                .rev()
                .map(|n| extract_clean_turn_prose_for_cg(&n.stage_turn))
                .filter(|s| !s.is_empty())
                .collect::<Vec<_>>()
                .join("\n---\n");
            (session, card, worldbooks, recent)
        };

        let (client, llm_model) = Self::resolve_distill_client_and_model(&session, config)?;

        let mut corpus_sections = Vec::new();
        corpus_sections.push(format!("Primary Card Name: {}", card.name));
        if !card.description.trim().is_empty() {
            let desc: String = card.description.trim().chars().take(4000).collect();
            corpus_sections.push(format!("### Card Description\n{desc}"));
        }
        if !card.personality.trim().is_empty() {
            let pers: String = card.personality.trim().chars().take(1000).collect();
            corpus_sections.push(format!("### Personality / Traits\n{pers}"));
        }
        if !card.scenario.trim().is_empty() {
            let scen: String = card.scenario.trim().chars().take(1000).collect();
            corpus_sections.push(format!("### Scenario\n{scen}"));
        }

        // Gather appearance-related lorebook entries from both embedded card lorebook and active worldbooks.
        let mut lore_snippets = Vec::new();
        let mut lore_chars = 0usize;
        let all_entries = card
            .lorebook
            .iter()
            .chain(worldbooks.iter().flat_map(|wb| wb.entries.iter()));
        for entry in all_entries {
            if !entry.enabled || entry.content.trim().is_empty() {
                continue;
            }
            if !looks_like_appearance_entry(&entry.name, &entry.keys, &entry.content) {
                continue;
            }
            let snippet: String = entry.content.trim().chars().take(600).collect();
            let line = format!("- [{}]: {snippet}", entry.name.trim());
            let len = line.chars().count();
            if lore_chars + len > 3200 {
                break;
            }
            lore_chars += len;
            lore_snippets.push(line);
        }
        if !lore_snippets.is_empty() {
            corpus_sections.push(format!(
                "### Character / Appearance Worldbook Entries\n{}",
                lore_snippets.join("\n")
            ));
        }
        if !recent_prose.trim().is_empty() {
            let excerpt: String = recent_prose.trim().chars().take(1600).collect();
            corpus_sections.push(format!("### Recent Story Excerpts\n{excerpt}"));
        }

        let system_prompt = "You extract immutable visual appearance anchors (Visual DNA) for anime/visual-novel image generation. Output ONLY a valid JSON object mapping each named character (using their exact canonical name as key, e.g. Chinese or English name from the source) to a concise lowercase English comma-separated visual tag string (10-28 words). STRICTLY include ONLY permanent physical traits: gender/age impression, hair color & hairstyle, eye color & gaze shape, skin tone, body build/height, and permanent distinguishing features (ears, horns, scars, moles, glasses if iconic). STRICTLY EXCLUDE transient clothing/outfits, poses, expressions, actions, and backgrounds so story-driven outfit changes are never overridden. Return raw JSON only with no markdown fences or commentary.";
        let user_prompt = format!(
            "Extract immutable Visual DNA for all named main/recurring characters in this story (up to 10 characters):\n\n{}",
            corpus_sections.join("\n\n")
        );

        let messages = vec![
            json!({ "role": "system", "content": system_prompt }),
            json!({ "role": "user", "content": user_prompt }),
        ];
        let sampling = crate::domain::stage::SamplingParams {
            max_tokens: Some(2048),
            temperature: Some(0.2),
            ..Default::default()
        };
        let reply = client
            .chat_raw_messages_once(&llm_model, &messages, Some(&sampling), None)
            .await?;
        if let Some(reason) = super::persona_analyzer::detect_proxy_empty_or_html_error(
            &reply.content,
        ) {
            return Err(AppError::Other(format!(
                "外观 DNA 提取模型「{llm_model}」返回异常：{reason}"
            )));
        }

        let extracted = parse_visual_dna_json_reply(&reply.content);
        if extracted.is_empty() {
            return Err(AppError::Parse(
                "未能从模型返回中解析出角色外观 DNA JSON，请检查所选提炼模型或稍后重试。".into(),
            ));
        }

        let extracted_count = extracted.len();
        let (merged_map, updated_session) = {
            let mut catalog = self.lock_catalog();
            let target = catalog
                .sessions
                .iter_mut()
                .find(|s| s.id == session_id)
                .ok_or_else(|| {
                    AppError::NotFound(format!("Theater session '{session_id}' not found"))
                })?;
            for (name, dna) in extracted {
                target.drawing.visual_dna_map.insert(name, dna);
            }
            if target.drawing.visual_dna_map.len() > 32 {
                target.drawing.visual_dna_map = target
                    .drawing
                    .visual_dna_map
                    .clone()
                    .into_iter()
                    .take(32)
                    .collect();
            }
            target.updated_at = Utc::now().to_rfc3339();
            let merged = target.drawing.visual_dna_map.clone();
            let cloned = target.clone();
            self.save_single_session(&catalog, session_id)?;
            (merged, cloned)
        };

        Ok(json!({
            "visualDnaMap": merged_map,
            "extractedCount": extracted_count,
            "model": llm_model,
            "session": updated_session,
        }))
    }
}

fn looks_like_appearance_entry(name: &str, keys: &[String], content: &str) -> bool {
    const APPEARANCE_HINTS: &[&str] = &[
        "外貌", "外观", "发色", "发型", "瞳色", "眼瞳", "身材", "身高", "长相", "特征",
        "体态", "容貌", "气质", "角色", "人物", "立绘", "衣着", "服饰", "hair", "eyes",
        "appearance", "build", "physique", "visual", "portrait", "character",
    ];
    let combined = format!(
        "{} {} {}",
        name.to_lowercase(),
        keys.join(" ").to_lowercase(),
        content.chars().take(400).collect::<String>().to_lowercase()
    );
    APPEARANCE_HINTS.iter().any(|h| combined.contains(h))
}

fn is_visual_state_key(path: &str) -> bool {
    const STATE_HINTS: &[&str] = &[
        "衣", "服", "装", "穿", "饰", "鞋", "袜", "裙", "帽", "位", "地", "场景",
        "时间", "天气", "状态", "心情", "情绪", "表情", "姿态", "姿势", "伤", "湿",
        "外貌", "发型", "胎记", "血", "脏", "汗", "outfit", "cloth", "dress", "wear",
        "attire", "costume", "loc", "place", "scene", "room", "time", "weather",
        "state", "status", "mood", "emotion", "pose", "condition", "appearance", "hair",
    ];
    let lower = path.to_lowercase();
    STATE_HINTS.iter().any(|h| lower.contains(h))
}

fn flatten_stat_data_for_visual(stat: &Value, max_chars: usize) -> String {
    fn walk(prefix: &str, val: &Value, priority: &mut Vec<String>, normal: &mut Vec<String>) {
        match val {
            Value::Null => {}
            Value::Bool(b) => {
                if !prefix.is_empty() {
                    let line = format!("{prefix}: {b}");
                    if is_visual_state_key(prefix) {
                        priority.push(line);
                    } else {
                        normal.push(line);
                    }
                }
            }
            Value::Number(n) => {
                if !prefix.is_empty() {
                    let line = format!("{prefix}: {n}");
                    if is_visual_state_key(prefix) {
                        priority.push(line);
                    } else {
                        normal.push(line);
                    }
                }
            }
            Value::String(s) => {
                let t = s.trim();
                if t.is_empty() || prefix.is_empty() {
                    return;
                }
                let capped: String = t.chars().take(120).collect();
                let line = format!("{prefix}: {capped}");
                if is_visual_state_key(prefix) {
                    priority.push(line);
                } else {
                    normal.push(line);
                }
            }
            Value::Array(arr) => {
                if arr.is_empty() || prefix.is_empty() {
                    return;
                }
                let scalars: Vec<String> = arr
                    .iter()
                    .take(8)
                    .filter_map(|item| match item {
                        Value::String(s) if !s.trim().is_empty() => Some(s.trim().to_string()),
                        Value::Number(n) => Some(n.to_string()),
                        Value::Bool(b) => Some(b.to_string()),
                        _ => None,
                    })
                    .collect();
                if !scalars.is_empty() {
                    let line = format!("{prefix}: [{}]", scalars.join(", "));
                    if is_visual_state_key(prefix) {
                        priority.push(line);
                    } else {
                        normal.push(line);
                    }
                }
            }
            Value::Object(map) => {
                for (k, v) in map {
                    if k.starts_with('$') || k.starts_with('_') {
                        continue;
                    }
                    let next = if prefix.is_empty() {
                        k.clone()
                    } else {
                        format!("{prefix}.{k}")
                    };
                    walk(&next, v, priority, normal);
                }
            }
        }
    }

    let mut priority = Vec::new();
    let mut normal = Vec::new();
    walk("", stat, &mut priority, &mut normal);

    let mut out = String::new();
    for line in priority.into_iter().chain(normal.into_iter()) {
        let len = line.chars().count() + 1;
        if !out.is_empty() && out.chars().count() + len > max_chars {
            break;
        }
        if !out.is_empty() {
            out.push('\n');
        }
        out.push_str(&line);
    }
    out
}

fn format_memory_tables_for_visual(tables: &[TheaterMemoryTable], max_chars: usize) -> String {
    let mut out = String::new();
    for table in tables {
        if table.rows.is_empty() {
            continue;
        }
        let header = table.columns.join(" | ");
        let mut block = format!("[{}]", table.name.trim());
        if !header.trim().is_empty() {
            block.push_str(&format!(" ({header})"));
        }
        let mut added_row = false;
        for row in table.rows.iter().take(8) {
            let joined = row
                .iter()
                .map(|c| c.trim())
                .filter(|c| !c.is_empty())
                .collect::<Vec<_>>()
                .join(" | ");
            if joined.is_empty() {
                continue;
            }
            let capped_row: String = joined.chars().take(160).collect();
            let candidate_len = out.chars().count() + block.chars().count() + capped_row.chars().count() + 4;
            if candidate_len > max_chars {
                break;
            }
            block.push_str("\n- ");
            block.push_str(&capped_row);
            added_row = true;
        }
        if added_row {
            if !out.is_empty() {
                out.push('\n');
            }
            out.push_str(&block);
        }
        if out.chars().count() >= max_chars {
            break;
        }
    }
    out
}

fn find_previous_turn_visual_prompt(session: &TheaterSession, turn_id: &str) -> Option<String> {
    let path = session.path_to_node(Some(turn_id));
    if path.len() >= 2 {
        for prev in path[..path.len() - 1].iter().rev().take(3) {
            if let Some(p) = prev
                .stage_turn
                .cg_prompt
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
            {
                return Some(p.chars().take(480).collect());
            }
            if let Some(ill_p) = prev
                .stage_turn
                .inline_illustrations
                .iter()
                .rev()
                .find_map(|i| {
                    let t = i.prompt.trim();
                    (!t.is_empty()).then_some(t)
                })
            {
                return Some(ill_p.chars().take(480).collect());
            }
        }
    }
    if let Some(pos) = session.turns.iter().position(|t| t.id == turn_id) {
        for prev in session.turns[..pos].iter().rev() {
            if prev.role != "stage" {
                continue;
            }
            if let Some(p) = prev
                .cg_prompt
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
            {
                return Some(p.chars().take(480).collect());
            }
            if let Some(ill_p) = prev.inline_illustrations.iter().rev().find_map(|i| {
                let t = i.prompt.trim();
                (!t.is_empty()).then_some(t)
            }) {
                return Some(ill_p.chars().take(480).collect());
            }
        }
    }
    None
}

fn resolve_turn_stat_data(session: &TheaterSession, turn: &TheaterTurn) -> Option<Value> {
    if let Some(stat) = turn.stat_data.as_ref().filter(|v| !v.is_null()) {
        return Some(stat.clone());
    }
    let path = session.path_to_node(Some(&turn.id));
    for node in path.iter().rev() {
        if let Some(stat) = node
            .stage_turn
            .stat_data
            .as_ref()
            .or(node.stat_data.as_ref())
            .filter(|v| !v.is_null())
        {
            return Some(stat.clone());
        }
    }
    None
}

/// Build the unified Visual Continuity Context Pack shared by both Single-CG prompt distillation
/// and `st-chatu8` multi-image planning:
/// 1. Static Character Visual DNA (persisted anchors + full card bio + prose-matched worldbook appearance entries)
/// 2. Dynamic Story State (current turn MVU `statData` + active-branch Memory Tables + previous turn visual prompt)
/// 3. Explicit Priority Rules (immutable traits follow Visual DNA; clothing/damage/pose/setting strictly follow current story & state)
pub(crate) fn build_visual_continuity_context(
    session: &TheaterSession,
    card: &CharacterCard,
    worldbooks: &[Worldbook],
    turn: &TheaterTurn,
    prose: &str,
) -> String {
    let mut sections: Vec<String> = Vec::new();
    let prose_lower = prose.to_lowercase();

    // Layer 1A: Immutable Character Visual DNA Map
    let dna_map = &session.drawing.visual_dna_map;
    let mut matched_dna_lines: Vec<String> = Vec::new();
    let mut has_primary_dna = false;
    let include_all_dna = dna_map.len() <= 8;
    for (name, dna) in dna_map {
        let name_t = name.trim();
        let dna_t = dna.trim();
        if name_t.is_empty() || dna_t.is_empty() {
            continue;
        }
        let is_primary = name_t.eq_ignore_ascii_case(card.name.trim())
            || card.name.to_lowercase().contains(&name_t.to_lowercase());
        if is_primary {
            has_primary_dna = true;
        }
        if include_all_dna || is_primary || prose_lower.contains(&name_t.to_lowercase()) {
            matched_dna_lines.push(format!("- {name_t}: {dna_t}"));
        }
    }
    if !matched_dna_lines.is_empty() {
        sections.push(format!(
            "### Immutable Character Visual DNA (MUST preserve hair/eyes/build/permanent traits)\n{}",
            matched_dna_lines.join("\n")
        ));
    }

    // Layer 1B: Full Card Appearance & Bio (when Visual DNA is not yet extracted for the primary character)
    let mut bio_parts = Vec::new();
    let desc_cap = if has_primary_dna { 480 } else { 1600 };
    if !card.description.trim().is_empty() {
        let desc: String = card.description.trim().chars().take(desc_cap).collect();
        bio_parts.push(desc);
    }
    if !has_primary_dna && card.description.chars().count() < 800 && !card.personality.trim().is_empty()
    {
        let pers: String = card.personality.trim().chars().take(400).collect();
        bio_parts.push(format!("Traits: {pers}"));
    }
    if !bio_parts.is_empty() {
        sections.push(format!(
            "### Character Reference ({})\n{}",
            card.name.trim(),
            bio_parts.join("\n")
        ));
    } else {
        sections.push(format!("### Primary Character\n{}", card.name.trim()));
    }

    // Layer 1C: Prose-matched Worldbook & Embedded Lorebook Appearance Snippets
    let mut scored_lore: Vec<(u8, String)> = Vec::new();
    let mut seen_names = std::collections::HashSet::new();
    for entry in card
        .lorebook
        .iter()
        .chain(worldbooks.iter().flat_map(|wb| wb.entries.iter()))
    {
        if !entry.enabled || entry.content.trim().is_empty() {
            continue;
        }
        let name_key = entry.name.trim().to_lowercase();
        let matched = (!name_key.is_empty() && prose_lower.contains(&name_key))
            || entry.keys.iter().any(|k| {
                let kt = k.trim().to_lowercase();
                !kt.is_empty() && prose_lower.contains(&kt)
            });
        if !matched {
            continue;
        }
        if !name_key.is_empty() && !seen_names.insert(name_key) {
            continue;
        }
        let is_appearance = looks_like_appearance_entry(&entry.name, &entry.keys, &entry.content);
        let priority = if is_appearance { 0 } else { 1 };
        let snippet: String = entry.content.trim().chars().take(360).collect();
        scored_lore.push((priority, format!("- [{}]: {snippet}", entry.name.trim())));
    }
    scored_lore.sort_by_key(|(p, _)| *p);
    let mut lore_out = String::new();
    for (_, line) in scored_lore.into_iter().take(4) {
        if !lore_out.is_empty() && lore_out.chars().count() + line.chars().count() + 1 > 1200 {
            break;
        }
        if !lore_out.is_empty() {
            lore_out.push('\n');
        }
        lore_out.push_str(&line);
    }
    if !lore_out.is_empty() {
        sections.push(format!(
            "### Active Worldbook Character & Setting Notes\n{lore_out}"
        ));
    }

    // Layer 2A: Dynamic MVU statData (clothing/location/state/time/mood)
    if let Some(stat) = resolve_turn_stat_data(session, turn) {
        let formatted_stat = flatten_stat_data_for_visual(&stat, 900);
        if !formatted_stat.is_empty() {
            sections.push(format!(
                "### Current Turn Live State (MVU statData — OVERRIDES default outfit/location/condition)\n{formatted_stat}"
            ));
        }
    }

    // Layer 2B: Active-branch Memory Tables
    let branch_tables = session.resolve_branch_memory_tables(Some(&turn.id));
    if !branch_tables.is_empty() {
        let formatted_tables = format_memory_tables_for_visual(&branch_tables, 900);
        if !formatted_tables.is_empty() {
            sections.push(format!(
                "### Active Story Memory Tables (Current Characters / Outfits / Locations)\n{formatted_tables}"
            ));
        }
    }

    // Layer 2C: Previous Turn Visual Prompt (continuity reference for ongoing outfit/weather/setting)
    if let Some(prev_prompt) = find_previous_turn_visual_prompt(session, &turn.id) {
        sections.push(format!(
            "### Previous Turn Visual Reference (keep ongoing outfit/damage/weather/setting continuity unless current passage changes them; choose a fresh camera angle/pose)\n{prev_prompt}"
        ));
    }

    // Layer 3: Explicit Visual Consistency & Dynamic Override Directive
    sections.push(
        "### Visual Continuity Priority Rules\n\
         1. IMMUTABLE TRAITS (hair color/style, eye color, build, permanent marks): strictly follow Immutable Character Visual DNA & Character Reference.\n\
         2. DYNAMIC STATE (clothing, undress/wetness/damage, accessories, pose, expression, location, weather, time of day): strictly follow the Current Story Passage + Current Turn Live State (MVU statData) + Memory Tables. NEVER revert a character back to their default card outfit if the story or state changed it.\n\
         3. CONTINUITY: carry forward ongoing outfit/condition/setting details from Previous Turn Visual Reference whenever the current passage does not explicitly change them, while composing a new shot for the current moment."
            .to_string(),
    );

    sections.join("\n\n")
}

pub(crate) fn sanitize_distilled_cg_prompt_reply(
    raw_content: &str,
    effective_style_prefix: &str,
    deterministic_fallback: &str,
    model_name: &str,
) -> (String, bool, Option<String>) {
    let sanitized = sanitize_output(raw_content, SanitizeProfile::SidecarPlainText);
    if sanitized.proxy_error.is_some() {
        return (
            deterministic_fallback.to_string(),
            false,
            Some(format!(
                "提炼模型「{model_name}」返回了空响应/中转站提示页（常见于思考模型额度耗尽或安全策略拦截），已自动拦截并回退为本地规则提示词。可在上方「角色外观 DNA 与画面提炼模型」切换不易空回的副模型。"
            )),
        );
    }
    let stripped = sanitized.clean_text;
    let trimmed = stripped
        .trim()
        .trim_matches('`')
        .trim_matches('"')
        .trim();
    if trimmed.chars().count() >= 24 {
        let final_prompt = if !effective_style_prefix.is_empty()
            && !trimmed
                .to_ascii_lowercase()
                .contains(&effective_style_prefix.to_ascii_lowercase())
        {
            format!("{effective_style_prefix}, {trimmed}")
        } else {
            trimmed.to_string()
        };
        (final_prompt, true, None)
    } else {
        (
            deterministic_fallback.to_string(),
            false,
            Some(format!(
                "提炼模型「{model_name}」未返回有效画面描述，已自动回退为本地规则提示词。"
            )),
        )
    }
}

pub(crate) fn parse_visual_dna_json_reply(raw: &str) -> BTreeMap<String, String> {
    let sanitized = sanitize_output(raw, SanitizeProfile::SidecarStructured);
    if sanitized.proxy_error.is_some() {
        return BTreeMap::new();
    }
    let trimmed = sanitized.clean_text.trim();
    let stripped_fence = trimmed
        .strip_prefix("```json")
        .or_else(|| trimmed.strip_prefix("```JSON"))
        .or_else(|| trimmed.strip_prefix("```"))
        .map(str::trim)
        .and_then(|s| s.strip_suffix("```"))
        .map(str::trim)
        .unwrap_or(trimmed);

    let json_slice = match (stripped_fence.find('{'), stripped_fence.rfind('}')) {
        (Some(start), Some(end)) if end > start => &stripped_fence[start..=end],
        _ => stripped_fence,
    };

    let Ok(Value::Object(map)) = serde_json::from_str::<Value>(json_slice) else {
        return BTreeMap::new();
    };
    let mut out = BTreeMap::new();
    for (k, v) in map {
        let name: String = k.trim().chars().take(64).collect();
        let val_str = match v {
            Value::String(s) => s,
            Value::Array(arr) => arr
                .iter()
                .filter_map(Value::as_str)
                .collect::<Vec<_>>()
                .join(", "),
            _ => continue,
        };
        let dna: String = val_str.trim().chars().take(500).collect();
        if !name.is_empty() && !dna.is_empty() {
            out.insert(name, dna);
        }
        if out.len() >= 32 {
            break;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maps_arbitrary_aspect_ratios_to_valid_non_comfy_sizes() {
        assert_eq!(map_size_for_non_comfy_provider("832x1216"), "1024x1536");
        assert_eq!(map_size_for_non_comfy_provider("1024x1280"), "1024x1536");
        assert_eq!(map_size_for_non_comfy_provider("1216x832"), "1536x1024");
        assert_eq!(map_size_for_non_comfy_provider("1344x768"), "1792x1024");
        assert_eq!(map_size_for_non_comfy_provider("768x1344"), "1024x1792");
        assert_eq!(map_size_for_non_comfy_provider("1024x1024"), "1024x1024");
        assert_eq!(map_size_for_non_comfy_provider("auto"), "auto");
        assert_eq!(map_size_for_non_comfy_provider("invalid"), "1024x1024");
    }

    #[test]
    fn sidecar_delta_replay_preserves_manual_edits_propagates_to_none_successors_and_isolates_branches() {
        let root = std::env::temp_dir().join(format!(
            "elaina_sidecar_replay_test_{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&root);
        let mgr = TheaterManager::new(&root);
        let mut sess = mgr.create_session(BUILTIN_ELAINA_CARD_ID, None, None).unwrap();
        sess.ensure_story_tree();

        let root_node_id = sess.story_nodes[0].id.clone();
        let mut init_tables = default_theater_memory_tables();
        init_tables[0].rows.push(vec!["手动保留行".into(), "保留值".into()]);
        sess.story_nodes[0].memory_tables = Some(init_tables.clone());
        sess.memory_tables = init_tables.clone();

        // Turn N (`node_n`) has `memory_tables: None`; Turn N+1 (`node_n1`) arrives before Sidecar finishes (`memory_tables: None`).
        // Sibling branch (`node_sib`) forks off root and must NOT receive Turn N's Sidecar updates.
        let template_node = sess.story_nodes[0].clone();
        let make_node = |id: &str, parent: &str, mt: Option<Vec<TheaterMemoryTable>>| {
            let mut n = template_node.clone();
            n.id = id.into();
            n.parent_id = Some(parent.into());
            n.user_input = Some("continue".into());
            n.stage_turn.id = id.into();
            n.memory_tables = mt;
            n.variables = None;
            n.lorebook_state = None;
            n
        };

        sess.story_nodes.push(make_node("node_n", &root_node_id, None));
        sess.story_nodes.push(make_node("node_n1", "node_n", None));
        sess.story_nodes.push(make_node("node_sib", &root_node_id, None));
        sess.active_leaf_id = Some("node_n1".into());

        // Simulate Sidecar completing for `node_n` after `node_n1` is already active.
        let table_id = sess.memory_tables[0].id.clone();
        let delta_json = json!([
            {
                "op": "add",
                "table": table_id,
                "row": ["Sidecar新增行", "新状态"]
            }
        ])
        .to_string();

        let applied = apply_sidecar_delta_and_propagate(&mut sess, "node_n", &delta_json);
        assert_eq!(applied, 1);

        // Both the pre-existing manual row AND the new Sidecar row must exist on active leaf `node_n1` and `session.memory_tables`.
        let resolved_n1 = sess.resolve_branch_memory_tables(Some("node_n1"));
        assert!(resolved_n1[0].rows.iter().any(|r| r.first().map(String::as_str) == Some("手动保留行")));
        assert!(resolved_n1[0].rows.iter().any(|r| r.first().map(String::as_str) == Some("Sidecar新增行")));
        assert!(sess.memory_tables[0].rows.iter().any(|r| r.first().map(String::as_str) == Some("Sidecar新增行")));

        // Sibling branch must NOT see `node_n`'s Sidecar row.
        let resolved_sib = sess.resolve_branch_memory_tables(Some("node_sib"));
        assert!(!resolved_sib[0].rows.iter().any(|r| r.first().map(String::as_str) == Some("Sidecar新增行")));

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn visual_continuity_context_merges_dna_worldbook_stat_tables_and_prev_prompt() {
        let root = std::env::temp_dir().join(format!(
            "elaina_visual_continuity_test_{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&root);
        let mgr = TheaterManager::new(&root);
        let mut sess = mgr.create_session(BUILTIN_ELAINA_CARD_ID, None, None).unwrap();
        sess.ensure_story_tree();
        sess.drawing.visual_dna_map.insert(
            "伊蕾娜".into(),
            "long ashen silver hair, violet eyes, slender witch".into(),
        );
        sess.drawing.visual_dna_map.insert(
            "芙兰".into(),
            "short dark purple hair, golden eyes, mature woman".into(),
        );

        // Previous node has a saved cg_prompt for outfit/weather continuity.
        sess.story_nodes[0].stage_turn.cg_prompt =
            Some("1girl, wet black travel cloak, heavy rain in cobbled alley".into());
        let root_id = sess.story_nodes[0].id.clone();

        // Current node has updated MVU statData & Memory Table outfit/location.
        let mut tables = default_theater_memory_tables();
        tables[0].rows.push(vec![
            "伊蕾娜".into(),
            "淋湿的白色衬衫与披肩".into(),
            "老城旅馆阁楼".into(),
        ]);
        let mut cur_node = sess.story_nodes[0].clone();
        cur_node.id = "node_cur".into();
        cur_node.parent_id = Some(root_id);
        cur_node.stage_turn.id = "node_cur".into();
        cur_node.stage_turn.cg_prompt = None;
        cur_node.stage_turn.stat_data = Some(json!({
            "角色": {
                "当前服装": "换上了干燥的米色针织毛衣",
                "位置": "壁炉旁的木椅",
                "天气": "窗外暴雨倾盆"
            }
        }));
        cur_node.stat_data = cur_node.stage_turn.stat_data.clone();
        cur_node.memory_tables = Some(tables);
        sess.story_nodes.push(cur_node.clone());
        sess.active_leaf_id = Some("node_cur".into());

        let card = CharacterCard {
            id: BUILTIN_ELAINA_CARD_ID.into(),
            name: "伊蕾娜".into(),
            character_version: String::new(),
            source_update_url: None,
            description: "灰之魔女伊蕾娜，平日戴着黑色三角帽。".into(),
            personality: "自信从容".into(),
            scenario: String::new(),
            first_mes: String::new(),
            mes_example: String::new(),
            system_prompt: String::new(),
            creator_notes: String::new(),
            post_history_instructions: String::new(),
            alternate_greetings: Vec::new(),
            tags: Vec::new(),
            visual_kind: crate::domain::stage::CharacterVisualKind::LayeredRig,
            avatar_path: None,
            expression_sprites: BTreeMap::new(),
            voice_binding: None,
            memory_scope: MemoryScope::Isolated,
            lorebook: Vec::new(),
            linked_worldbooks: Vec::new(),
            regex_scripts: Vec::new(),
            tavern_helper_scripts: Vec::new(),
            ruby_analyzer_config: None,
        };
        let lore_entry: LorebookEntry = serde_json::from_value(json!({
            "id": "e1",
            "name": "沙耶外貌",
            "keys": ["沙耶"],
            "content": "沙耶留着齐肩黑发，戴着星辰胸针。",
            "enabled": true
        }))
        .unwrap();
        let wb = Worldbook {
            id: "wb_test".into(),
            name: "人物外貌".into(),
            description: String::new(),
            scope_tag: String::new(),
            tags: Vec::new(),
            enabled_globally: true,
            use_semantic: false,
            scan_depth: 4,
            max_entries: 6,
            max_chars: 4000,
            entries: vec![lore_entry],
            updated_at: Utc::now().to_rfc3339(),
        };

        let ctx = build_visual_continuity_context(
            &sess,
            &card,
            &[wb],
            &cur_node.stage_turn,
            "伊蕾娜与沙耶坐在壁炉边烘烤毛衣。",
        );
        assert!(ctx.contains("long ashen silver hair, violet eyes"));
        assert!(ctx.contains("沙耶留着齐肩黑发"));
        assert!(ctx.contains("换上了干燥的米色针织毛衣"));
        assert!(ctx.contains("老城旅馆阁楼"));
        assert!(ctx.contains("wet black travel cloak, heavy rain"));
        assert!(ctx.contains("NEVER revert a character back to their default card outfit"));

        let parsed = parse_visual_dna_json_reply(
            "<think>reasoning</think>\n```json\n{\"伊蕾娜\": \"long silver hair, violet eyes\", \"沙耶\": [\"short black hair\", \"dark eyes\"]}\n```",
        );
        assert_eq!(
            parsed.get("伊蕾娜").map(String::as_str),
            Some("long silver hair, violet eyes")
        );
        assert_eq!(
            parsed.get("沙耶").map(String::as_str),
            Some("short black hair, dark eyes")
        );

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn resolve_distill_client_prefers_drawing_distill_then_summary_then_primary() {
        let mut cfg = RuntimeConfig::default();
        for (name, url, key) in [
            ("p_primary", "https://primary.example/v1", "k1"),
            ("p_sidecar", "https://sidecar.example/v1", "k2"),
            ("p_distill", "https://distill.example/v1", "k3"),
        ] {
            let pcfg: crate::infra::loader::config::ProviderConfig = serde_json::from_value(json!({
                "base_url": url,
                "api_key": key
            }))
            .unwrap();
            cfg.providers.insert(name.into(), pcfg);
        }
        cfg.reason_primary.provider = "p_primary".into();
        cfg.reason_primary.model = "primary-model".into();

        let root = std::env::temp_dir().join(format!(
            "elaina_distill_route_test_{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&root);
        let mgr = TheaterManager::new(&root);
        let mut sess = mgr.create_session(BUILTIN_ELAINA_CARD_ID, None, None).unwrap();

        // 1. Default falls back to primary
        let (_, m1) = TheaterManager::resolve_distill_client_and_model(&sess, &cfg).unwrap();
        assert_eq!(m1, "primary-model");

        // 2. When summary sidecar is configured, distillation automatically uses it
        sess.compaction.summary_provider = Some("p_sidecar".into());
        sess.compaction.summary_model = Some("sidecar-flash".into());
        let (_, m2) = TheaterManager::resolve_distill_client_and_model(&sess, &cfg).unwrap();
        assert_eq!(m2, "sidecar-flash");

        // 3. Explicit drawing.distill_* overrides summary sidecar
        sess.drawing.distill_provider = Some("p_distill".into());
        sess.drawing.distill_model = Some("distill-mini".into());
        let (_, m3) = TheaterManager::resolve_distill_client_and_model(&sess, &cfg).unwrap();
        assert_eq!(m3, "distill-mini");

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn cg_prompt_sanitizer_blocks_relay_empty_html_banner_and_falls_back_cleanly() {
        let poisoned = "<!-- 响应内容为空,本条免费——小忆API交流群：1107821347 -->\n<div>\n<style>\n.xy6{position:relative;overflow:hidden;}\n</style></div>";
        let (prompt, used_llm, warning) = sanitize_distilled_cg_prompt_reply(
            poisoned,
            "",
            "anime illustration, character by the window",
            "[官Ais]gemini-4-hydrogen",
        );
        assert!(!used_llm);
        assert_eq!(prompt, "anime illustration, character by the window");
        assert!(warning
            .as_deref()
            .is_some_and(|w| w.contains("空响应/中转站提示页") && w.contains("gemini-4-hydrogen")));
    }

    #[test]
    fn branch_memory_table_backfill_injects_mvu_context_only_when_stat_data_exists() {
        let tables = default_theater_memory_tables();
        let excerpts = vec!["【伊蕾娜】她把钥匙放回柜台，转身走向二楼。".to_string()];
        let mut card = CharacterCard {
            id: "card_mvu_test".into(),
            name: "伊蕾娜".into(),
            character_version: String::new(),
            source_update_url: None,
            description: String::new(),
            personality: String::new(),
            scenario: String::new(),
            first_mes: String::new(),
            mes_example: String::new(),
            system_prompt: String::new(),
            creator_notes: String::new(),
            post_history_instructions: String::new(),
            alternate_greetings: Vec::new(),
            tags: Vec::new(),
            visual_kind: crate::domain::stage::CharacterVisualKind::LayeredRig,
            avatar_path: None,
            expression_sprites: BTreeMap::new(),
            voice_binding: None,
            memory_scope: MemoryScope::Isolated,
            lorebook: Vec::new(),
            linked_worldbooks: Vec::new(),
            regex_scripts: Vec::new(),
            tavern_helper_scripts: Vec::new(),
            ruby_analyzer_config: None,
        };

        // 1. Non-MVU card + no turn stat_data -> byte-identical to legacy backfill prompt
        let non_mvu_msgs =
            build_branch_memory_table_backfill_messages(&tables, &excerpts, &[], &card, "旅人");
        let legacy_msgs =
            build_memory_table_backfill_messages(&tables, &excerpts, &card.name, "旅人");
        assert_eq!(non_mvu_msgs, legacy_msgs);

        // 2. MVU card with [initvar] lorebook fallback -> injects bounded MVU context + non-duplication rule
        let initvar_entry: LorebookEntry = serde_json::from_value(json!({
            "id": "initvar_1",
            "name": "[initvar] 状态初始化",
            "keys": [],
            "content": "```json\n{\"$meta\":{\"extensible\":true},\"伊蕾娜\":{\"好感度\":[55,\"初始值\"],\"金币\":120}}\n```",
            "enabled": false
        }))
        .unwrap();
        card.lorebook.push(initvar_entry);

        let initvar_msgs =
            build_branch_memory_table_backfill_messages(&tables, &excerpts, &[], &card, "旅人");
        let sys = initvar_msgs[0]["content"].as_str().unwrap_or("");
        let usr = initvar_msgs[1]["content"].as_str().unwrap_or("");
        assert!(sys.contains("MVU"));
        assert!(sys.contains("tbl_characters"));
        assert!(usr.contains("好感度=55"));
        assert!(usr.contains("金币=120"));
        assert!(!usr.contains("$meta"));

        // 3. Branch turn with live stat_data takes precedence over [initvar]
        let live_turn: TheaterTurn = serde_json::from_value(json!({
            "id": "turn_live",
            "role": "stage",
            "statData": {
                "$meta": { "extensible": true },
                "伊蕾娜": { "好感度": 88, "金币": 45 }
            },
            "createdAt": ""
        }))
        .unwrap();
        let live_msgs = build_branch_memory_table_backfill_messages(
            &tables,
            &excerpts,
            &[live_turn],
            &card,
            "旅人",
        );
        let live_usr = live_msgs[1]["content"].as_str().unwrap_or("");
        assert!(live_usr.contains("好感度=88"));
        assert!(live_usr.contains("金币=45"));
        assert!(!live_usr.contains("好感度=55"));
    }
}
