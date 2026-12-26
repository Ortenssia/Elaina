//! Theater memory ledger maintenance, sidecar sparks/impersonation, and chronicle archiving.

use super::*;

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
            .get_mut(session_id)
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
        self.save_single_session(&mut catalog, session_id)?;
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

        let (
            session,
            card,
            persona,
            preset_framing,
            active_turns,
            resolved_leaf_id,
            base_tables_opt,
        ) = {
            let mut catalog = self.lock_catalog();
            let mut session_clone = catalog
                .sessions
                .get_cloned(session_id)
                .ok_or_else(|| {
                    AppError::NotFound(format!("Theater session '{session_id}' not found"))
                })?;
            session_clone.ensure_story_tree();
            let leaf_id = target_node_id
                .map(ToOwned::to_owned)
                .or_else(|| session_clone.active_leaf_id.clone());
            let active_turns = session_clone.turns_for_node_path(leaf_id.as_deref());
            let branch_tables = session_clone.resolve_branch_memory_tables(leaf_id.as_deref());
            let card = catalog
                .cards
                .get_cloned(&session_clone.card_id)
                .ok_or_else(|| AppError::NotFound("Theater card missing".into()))?;
            let persona = resolve_effective_persona(&catalog, Some(&session_clone));
            let preset_framing =
                resolve_sidecar_preset_framing(&catalog, &session_clone, &card, &persona);
            (
                session_clone,
                card,
                persona,
                preset_framing,
                active_turns,
                leaf_id,
                branch_tables,
            )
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
        let mut messages = build_branch_memory_table_backfill_messages(
            &base_tables,
            &excerpts,
            &active_turns,
            &card,
            &persona.name,
        );
        apply_sidecar_preset_framing(&mut messages, &preset_framing);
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
            return Err(AppError::Other(
                err_kind.sidecar_message_for("记忆表格"),
            ));
        }
        let cleaned_reply = sanitized.clean_text;

        // Replay delta ops inside the catalog lock against the LATEST branch memory tables
        // so manual edits or concurrent turns submitted while Sidecar ran are never clobbered.
        let (updated_session, applied_ops) = {
            let mut catalog = self.lock_catalog();
            let (changed, (cloned, applied_ops)) = catalog
                .sessions
                .mutate_if_changed(session_id, |target| {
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
                    if applied_ops > 0 {
                        target.updated_at = Utc::now().to_rfc3339();
                        (true, (target.clone(), applied_ops))
                    } else {
                        (false, (target.clone(), 0))
                    }
                })
                .ok_or_else(|| {
                    AppError::NotFound(format!("Theater session '{session_id}' not found"))
                })?;
            if changed {
                self.save_single_session(&mut catalog, session_id)?;
            }
            (cloned, applied_ops)
        };
        Ok(json!({
            "session": serialize_session_for_ipc(&updated_session)?,
            "appliedOps": applied_ops,
        }))
    }

    pub(crate) fn session_has_story_node(&self, session_id: &str, node_id: &str) -> bool {
        let mut catalog = self.lock_catalog();
        let Some(session) = catalog.sessions.get(session_id) else {
            return false;
        };
        session.story_nodes.iter().any(|n| n.id == node_id)
            || (session.story_nodes.is_empty() && session.turns.iter().any(|t| t.id == node_id))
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
            let mut session_clone = catalog
                .sessions
                .get_cloned(session_id)
                .ok_or_else(|| {
                    AppError::NotFound(format!("Theater session '{session_id}' not found"))
                })?;
            session_clone.ensure_story_tree();
            let context_turns =
                session_clone.turns_for_node_path(session_clone.active_leaf_id.as_deref());
            let card = catalog
                .cards
                .get_cloned(&session_clone.card_id)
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
            return Err(AppError::Other(
                err_kind.sidecar_message_for("玩家代写"),
            ));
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
        let (session, card, persona, preset_framing, active_turns, resolved_node_id) = {
            let mut catalog = self.lock_catalog();
            let mut session_clone = catalog
                .sessions
                .get_cloned(session_id)
                .ok_or_else(|| {
                    AppError::NotFound(format!("Theater session '{session_id}' not found"))
                })?;
            session_clone.ensure_story_tree();
            let target_nid = node_id
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(ToOwned::to_owned)
                .or_else(|| session_clone.active_leaf_id.clone());
            let turns = session_clone.turns_for_node_path(target_nid.as_deref());
            let card = catalog
                .cards
                .get_cloned(&session_clone.card_id)
                .ok_or_else(|| AppError::NotFound("Theater card missing".into()))?;
            let persona = resolve_effective_persona(&catalog, Some(&session_clone));
            let preset_framing =
                resolve_sidecar_preset_framing(&catalog, &session_clone, &card, &persona);
            (
                session_clone,
                card,
                persona,
                preset_framing,
                turns,
                target_nid,
            )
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

        let mut messages = vec![
            json!({ "role": "system", "content": sys_prompt }),
            json!({ "role": "user", "content": user_payload }),
        ];
        apply_sidecar_preset_framing(&mut messages, &preset_framing);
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
            return Err(AppError::Other(
                err_kind.sidecar_message_for("续写灵感"),
            ));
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
                .get_mut(session_id)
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
            self.save_single_session(&mut catalog, session_id)?;
            cloned
        };

        Ok(json!({
            "sparks": sparks,
            "modelUsed": format!("{eff_provider} · {eff_model}"),
            "session": serialize_session_for_ipc(&updated_session)?,
        }))
    }


    pub async fn summarize_session(
        self: &Arc<Self>,
        session_id: &str,
        config: &RuntimeConfig,
    ) -> Result<Value> {
        let (session, card, persona, preset_framing, active_turns, captured_leaf_id) = {
            let mut catalog = self.lock_catalog();
            let mut session_clone = catalog
                .sessions
                .get_cloned(session_id)
                .ok_or_else(|| {
                    AppError::NotFound(format!("Theater session '{session_id}' not found"))
                })?;
            session_clone.ensure_story_tree();
            let leaf_id = session_clone.active_leaf_id.clone();
            let turns = session_clone.turns_for_node_path(leaf_id.as_deref());
            let card = catalog
                .cards
                .get_cloned(&session_clone.card_id)
                .ok_or_else(|| AppError::NotFound("Theater card missing".into()))?;
            let persona = resolve_effective_persona(&catalog, Some(&session_clone));
            let preset_framing =
                resolve_sidecar_preset_framing(&catalog, &session_clone, &card, &persona);
            (
                session_clone,
                card,
                persona,
                preset_framing,
                turns,
                leaf_id,
            )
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
        let mut summary_messages = vec![
            json!({ "role": "system", "content": sys_prompt }),
            json!({ "role": "user", "content": user_payload }),
        ];
        apply_sidecar_preset_framing(&mut summary_messages, &preset_framing);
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
            return Err(AppError::Other(
                err_kind.sidecar_message_for("剧情摘要"),
            ));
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
                .get_mut(session_id)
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
            self.save_single_session(&mut catalog, session_id)?;
            cloned
        };

        Ok(json!({
            "session": serialize_session_for_ipc(&updated_session)?,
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

        let (session, card, persona, preset_framing, path_nodes) = {
            let mut catalog = self.lock_catalog();
            let mut session_clone = catalog
                .sessions
                .get_cloned(session_id)
                .ok_or_else(|| {
                    AppError::NotFound(format!("Theater session '{session_id}' not found"))
                })?;
            session_clone.ensure_story_tree();
            let path_nodes = session_clone.path_to_node(session_clone.active_leaf_id.as_deref());
            let card = catalog
                .cards
                .get_cloned(&session_clone.card_id)
                .ok_or_else(|| AppError::NotFound("Theater card missing".into()))?;
            let persona = resolve_effective_persona(&catalog, Some(&session_clone));
            let preset_framing =
                resolve_sidecar_preset_framing(&catalog, &session_clone, &card, &persona);
            (session_clone, card, persona, preset_framing, path_nodes)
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
        let mut archive_messages = vec![
            json!({ "role": "system", "content": sys_prompt }),
            json!({ "role": "user", "content": user_payload }),
        ];
        apply_sidecar_preset_framing(&mut archive_messages, &preset_framing);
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
            return Err(AppError::Other(
                err_kind.sidecar_message_for("编年史归档"),
            ));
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
                .get_mut(session_id)
                .ok_or_else(|| {
                    AppError::NotFound(format!("Theater session '{session_id}' not found"))
                })?;
            target.chronicles.push(entry.clone());
            target.updated_at = now;
            let cloned = target.clone();
            self.save_single_session(&mut catalog, session_id)?;
            cloned
        };

        Ok(json!({
            "session": serialize_session_for_ipc(&updated_session)?,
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

        let (session, preset_framing, small_entries) = {
            let mut catalog = self.lock_catalog();
            let (session_clone, smalls) = {
                let mut session = catalog
                    .sessions
                    .get_cloned(session_id)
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
                (session, smalls)
            };
            let card = catalog.cards.get_cloned(&session_clone.card_id);
            let persona = resolve_effective_persona(&catalog, Some(&session_clone));
            let preset_framing = resolve_sidecar_preset_framing_opt(
                &catalog,
                &session_clone,
                card.as_ref(),
                &persona,
            );
            (session_clone, preset_framing, smalls)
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
        let mut consolidate_messages = vec![
            json!({ "role": "system", "content": sys_prompt }),
            json!({ "role": "user", "content": source_text }),
        ];
        apply_sidecar_preset_framing(&mut consolidate_messages, &preset_framing);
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
            return Err(AppError::Other(
                err_kind.sidecar_message_for("编年史大总结"),
            ));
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
                .get_mut(session_id)
                .ok_or_else(|| {
                    AppError::NotFound(format!("Theater session '{session_id}' not found"))
                })?;
            target
                .chronicles
                .retain(|c| !small_ids_to_replace.contains(&c.id));
            target.chronicles.push(grand_entry.clone());
            target.updated_at = now;
            let cloned = target.clone();
            self.save_single_session(&mut catalog, session_id)?;
            cloned
        };

        Ok(json!({
            "session": serialize_session_for_ipc(&updated_session)?,
            "entry": grand_entry,
            "replacedCount": small_ids_to_replace.len(),
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
