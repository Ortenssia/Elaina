//! Desktop-owned handbook commands; model output cannot mutate canonical records.
use crate::domain::handbook::{DrawingJob, DrawingStatus, EntryDraft, Handbook, JourneyPage};
use crate::interface::{
    new_protocol_id, AppCommand, CapabilityInput, CommandKind, EventKind, ObjectEvent,
    OperationStatus,
};
use crate::{AppError, Result};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};

impl super::super::AppRuntime {
    pub(super) fn handbook_snapshot(&self, command: &AppCommand) -> Result<Value> {
        desktop(command)?;
        let character = self.get_active_character_id();
        // Idempotent backfill: a story organized before this build, or while
        // the handbook store was unavailable, is archived on the next read.
        self.archive_offline_journey_for(&character);
        // Ensure Elaina's canonical travel belongings are seeded once if her satchel is empty.
        if character.eq_ignore_ascii_case("elaina") {
            let _ = self.handbook.update(&character, |doc| {
                if doc.ensure_elaina_canon_belongings() {
                    doc.revision += 1;
                }
                Ok(())
            });
        }
        // Copy only the newest 100 changes; the full history is unbounded.
        let (document, total_changes, curated) = self.handbook.with(&character, |doc| {
            Ok((
                Handbook {
                    version: doc.version,
                    character_id: doc.character_id.clone(),
                    revision: doc.revision,
                    entries: doc.entries.clone(),
                    history: doc.history.iter().rev().take(100).cloned().collect(),
                    drawings: doc.drawings.clone(),
                    journeys: doc.journeys.clone(),
                },
                doc.history.len(),
                doc.entries
                    .iter()
                    .filter_map(|entry| entry.data.source_ref.clone())
                    .collect::<std::collections::HashSet<_>>(),
            ))
        })?;
        let route = self.current_runtime_config().image_primary;
        let (sources, source_error) = match self.handbook_memory_sources(&character) {
            Ok(mut sources) => {
                for source in &mut sources {
                    let is_curated = source["id"].as_str().is_some_and(|id| curated.contains(id));
                    source["curated"] = json!(is_curated);
                }
                (sources, None)
            }
            Err(error) => (vec![], Some(error.to_string())),
        };
        // Current Lumos and Memora are the Elaina companion's existing stores.
        // Do not present their global state as another character's state.
        let life = if character.eq_ignore_ascii_case("elaina") {
            self.life_state_snapshot()?
        } else {
            Value::Null
        };
        Ok(
            json!({"document":document,"total_changes":total_changes,"sources":sources,
            "source_error":source_error,"life":life,
            "image_model": if route.is_enabled() { format!("{} / {}",route.provider,route.model) } else { String::new() }}),
        )
    }

    fn handbook_memory_sources(&self, character: &str) -> Result<Vec<Value>> {
        if !character.eq_ignore_ascii_case("elaina") {
            return Ok(vec![]);
        }
        let mut sources = vec![];
        for fact in self.repo.get_all_user_facts()?.into_iter().take(60) {
            sources.push(
                json!({"id":format!("fact:{}",fact.key),"title":fact.key,"body":fact.value,
                "group":"user","at":fact.updated_at.to_string(),"label":"Memora · 用户事实"}),
            );
        }
        // Experiences only: audit rows (scheduler, action loops, life-intent
        // resolution) share the table but are not memories. Repeated
        // descriptions collapse to their newest occurrence.
        let mut seen = std::collections::HashSet::new();
        for milestone in self.repo.get_recent_memory_milestones(40)? {
            let body = milestone["event_description"]
                .as_str()
                .unwrap_or_default()
                .trim()
                .to_string();
            if body.is_empty() || !seen.insert(body.clone()) {
                continue;
            }
            let encoded = serde_json::to_vec(&milestone)?;
            sources.push(
                json!({"id":format!("milestone:{:x}",Sha256::digest(encoded)),
                "title":milestone_title(milestone["event_type"].as_str().unwrap_or_default()),
                "body":body,"group":"shared",
                "at":milestone["timestamp"],"label":"Memora · 经历"}),
            );
        }
        Ok(sources)
    }

    /// Unread archived journey pages for the persistent reminder, newest first.
    pub(super) fn journey_inbox(&self, command: &AppCommand) -> Result<Value> {
        desktop(command)?;
        let character = self.get_active_character_id();
        self.archive_offline_journey_for(&character);
        self.handbook.with(&character, |doc| {
            let unread = doc.unread_journeys();
            Ok(json!({"character_id":doc.character_id,"unread":unread,
                "total":doc.journeys.len()}))
        })
    }

    /// Archives the current Lumos offline story into the active character's
    /// handbook. Returns whether a new page was stored.
    ///
    /// The story describes Elaina's travels, so it is archived only while the
    /// Elaina companion is active (the same scope rule as Lumos state).
    pub fn archive_offline_journey(&self) -> bool {
        let character = self.get_active_character_id();
        self.archive_offline_journey_for(&character)
    }

    fn archive_offline_journey_for(&self, character: &str) -> bool {
        if !character.eq_ignore_ascii_case("elaina") {
            return false;
        }
        let bridge = self
            .lumos
            .read()
            .ok()
            .and_then(|engine| engine.state.offline_travel_bridge.clone());
        let Some(bridge) = bridge else { return false };
        let Some(story) = bridge.story.as_ref() else {
            return false;
        };
        let page = JourneyPage {
            id: bridge.resumed_at.to_rfc3339(),
            scene: serde_json::to_value(bridge.scene)
                .ok()
                .and_then(|value| value.as_str().map(str::to_owned))
                .unwrap_or_default(),
            scene_label: bridge.scene.label().to_string(),
            last_observed_at: bridge.last_observed_at.to_rfc3339(),
            resumed_at: bridge.resumed_at.to_rfc3339(),
            premise: story.premise.clone(),
            beats: story.beats.clone(),
            lingering_thought: story.lingering_thought.clone(),
            archived_at: chrono::Utc::now().to_rfc3339(),
            read_at: None,
            endpoint: bridge.endpoint.clone(),
        };
        let already = self
            .handbook
            .with(character, |doc| {
                Ok(doc.journeys.iter().any(|p| p.id == page.id))
            })
            .unwrap_or(true);
        if already {
            return false;
        }
        match self
            .handbook
            .update(character, |doc| Ok(doc.archive_journey(page)))
        {
            Ok(stored) => stored,
            Err(error) => {
                tracing::warn!("Could not archive offline journey page: {error}");
                false
            }
        }
    }

    pub(super) fn write_handbook(&self, action: &str, command: &AppCommand) -> Result<Value> {
        desktop(command)?;
        let character = self.get_active_character_id();
        if command.payload["character_id"].as_str() != Some(character.as_str()) {
            return Err(AppError::Other("角色已切换，请重新打开手记。".into()));
        }
        if action == "illustrate_handbook" {
            return self.start_handbook_drawing(command, &character);
        }
        if action == "mark_journey_read" {
            // Reading is not an edit: no revision check, idempotent.
            let id = super::super::helpers::payload_str(command, "journey_id")?;
            let now = chrono::Utc::now().to_rfc3339();
            self.handbook
                .update(&character, |doc| doc.mark_journey_read(id, &now))?;
            self.emit_handbook_change(command, &character);
            return self.journey_inbox(command);
        }
        let revision = command.payload["revision"]
            .as_u64()
            .ok_or_else(|| AppError::Parse("Missing revision".into()))?;
        if action == "save_handbook_entry" {
            let draft: EntryDraft = serde_json::from_value(command.payload["entry"].clone())?;
            if let Some(reference) = &draft.source_ref {
                let preserved = self.handbook.with(&character, |existing| {
                    Ok(existing.entries.iter().any(|e| {
                        e.data.id == draft.id && e.data.source_ref.as_ref() == Some(reference)
                    }))
                })?;
                if !preserved
                    && !self
                        .handbook_memory_sources(&character)?
                        .iter()
                        .any(|s| s["id"].as_str() == Some(reference))
                {
                    return Err(AppError::Parse("原始记忆已变化，请刷新后重新选择。".into()));
                }
            }
            self.handbook.update(&character, |doc| {
                doc.check_revision(revision)?;
                doc.save(draft, &command.source)
            })?;
        } else {
            let id = super::super::helpers::payload_str(command, "entry_id")?;
            let flag = super::super::helpers::payload_str(command, "flag")?;
            let value = command.payload["value"]
                .as_bool()
                .ok_or_else(|| AppError::Parse("Missing flag value".into()))?;
            self.handbook.update(&character, |doc| {
                doc.check_revision(revision)?;
                doc.flag(id, flag, value, &command.source)
            })?;
        }
        self.emit_handbook_change(command, &character);
        self.handbook_snapshot(command)
    }

    fn start_handbook_drawing(&self, command: &AppCommand, character: &str) -> Result<Value> {
        let request_id = super::super::helpers::payload_str(command, "request_id")?;
        let entry_id = super::super::helpers::payload_str(command, "entry_id")?;
        let prompt = super::super::helpers::payload_str(command, "prompt")?.trim();
        if request_id.is_empty()
            || request_id.len() > 128
            || prompt.is_empty()
            || prompt.chars().count() > 12000
        {
            return Err(AppError::Parse(
                "绘图描述需要 1–12000 字，且必须带有效请求标识。".into(),
            ));
        }
        let existing_or_title = self.handbook.with(character, |doc| {
            if let Some(job) = doc.drawings.iter().find(|j| j.request_id == request_id) {
                if job.entry_id != entry_id || job.prompt != prompt {
                    return Err(AppError::Parse("请求标识已用于另一幅画。".into()));
                }
                return Ok(Err(json!(job)));
            }
            Ok(Ok(doc.entry(entry_id)?.data.title.clone()))
        })?;
        let title = match existing_or_title {
            Ok(title) => title,
            Err(existing_job) => return Ok(existing_job),
        };
        let route = self.current_runtime_config().image_primary;
        if !route.is_enabled() {
            return Err(AppError::Config(
                "请先在魔力回路中选择图片生成模型。".into(),
            ));
        }
        let capability = self
            .registry
            .get_capability("capability.generate_image")?
            .ok_or_else(|| AppError::NotFound("图片生成能力尚未就绪。".into()))?;
        let nested = AppCommand::new(
            new_protocol_id("cmd_handbook_image"),
            &command.source,
            "capability.generate_image",
            CommandKind::Custom("generate_image".into()),
        )
        .with_payload(json!({"prompt":prompt,"title":title}))
        .with_correlation(request_id);
        let decision = self.authorize_command_with_audit(&nested);
        decision.into_result()?;
        let now = chrono::Utc::now().to_rfc3339();
        let job = DrawingJob {
            request_id: request_id.into(),
            entry_id: entry_id.into(),
            prompt: prompt.into(),
            model: format!("{} / {}", route.provider, route.model),
            status: DrawingStatus::Running,
            created_at: now.clone(),
            updated_at: now,
            drawing: None,
            error: None,
        };
        // The transaction decides which caller owns execution, including concurrent retries.
        let created = self.handbook.update(character, |doc| {
            if let Some(existing) = doc.drawings.iter().find(|j| j.request_id == request_id) {
                if existing.entry_id != entry_id || existing.prompt != prompt {
                    return Err(AppError::Parse("请求标识已用于另一幅画。".into()));
                }
                return Ok(false);
            }
            if doc.entry(entry_id)?.archived {
                return Err(AppError::Parse("请先恢复条目。".into()));
            }
            if doc
                .drawings
                .iter()
                .any(|j| j.status == DrawingStatus::Running)
            {
                return Err(AppError::Other("已有一幅插图在生成，请稍候。".into()));
            }
            if doc.drawings.len() >= 500 {
                return Err(AppError::Other("插图记录已达到容量。".into()));
            }
            doc.drawings.push(job.clone());
            Ok(true)
        })?;
        if !created {
            return Ok(json!(self
                .handbook
                .read(character)?
                .drawings
                .into_iter()
                .find(|j| j.request_id == request_id)));
        }
        let input = CapabilityInput {
            payload: nested.payload.clone(),
            context: json!({
            "command_id":nested.id,"source":nested.source,"target":nested.target,"kind":nested.kind,
            "correlation_id":request_id,"causation_id":command.id,"security":decision.to_context_value()}),
        };
        let store = self.handbook.clone();
        let bus = self.event_bus.clone();
        let character = character.to_string();
        let correlation = request_id.to_string();
        let causation = command.id.clone();
        // Capture only owned data. Closing the panel cannot cancel this request.
        tokio::spawn(async move {
            let event = |status, error: Option<String>| {
                ObjectEvent::new(new_protocol_id("evt_handbook"),
                "runtime.elaina", EventKind::OutputDelta).with_status(status)
                .with_correlation(&correlation).with_causation(&causation)
                .with_payload(json!({"event":"handbook_drawing","character_id":character,"request_id":correlation,"error":error}))
            };
            bus.emit_object(event(OperationStatus::Started, None));
            let outcome = capability.execute(input).await;
            let failed = outcome.as_ref().err().map(ToString::to_string);
            let committed = store.update(&character, |doc| {
                let saved = doc
                    .drawings
                    .iter_mut()
                    .find(|j| j.request_id == correlation)
                    .ok_or_else(|| AppError::NotFound("Drawing job missing".into()))?;
                saved.updated_at = chrono::Utc::now().to_rfc3339();
                match outcome {
                    Ok(output) => {
                        saved.status = DrawingStatus::Finished;
                        if let Some(model) = output.payload["model"].as_str() {
                            saved.model = model.into();
                        }
                        saved.drawing = Some(output.payload);
                    }
                    Err(error) => {
                        saved.status = DrawingStatus::Failed;
                        saved.error = Some(error.to_string());
                    }
                }
                Ok(())
            });
            let error = committed
                .err()
                .map(|e| format!("图片结果未能写入手记：{e}；请检查画作记录，不会自动重试。"))
                .or(failed);
            if let Some(error) = &error {
                tracing::warn!("Handbook drawing: {error}");
            }
            bus.emit_object(event(
                if error.is_some() {
                    OperationStatus::Failed
                } else {
                    OperationStatus::Finished
                },
                error,
            ));
        });
        Ok(json!(job))
    }

    fn emit_handbook_change(&self, command: &AppCommand, character: &str) {
        self.event_bus.emit_object(
            ObjectEvent::new(
                new_protocol_id("evt_handbook"),
                "runtime.elaina",
                EventKind::OutputDelta,
            )
            .with_status(OperationStatus::Finished)
            .with_causation(&command.id)
            .with_correlation(command.correlation_id.clone().unwrap_or_default())
            .with_payload(json!({"event":"handbook_changed","character_id":character})),
        );
    }
}

fn milestone_title(event_type: &str) -> &'static str {
    match event_type {
        "relationship" | "relationship_milestone" => "关系的里程碑",
        _ => "共同经历",
    }
}

fn desktop(command: &AppCommand) -> Result<()> {
    if command.source != "ui.frontend" {
        return Err(AppError::PermissionDenied(
            "Lumos 手记仅接受桌面用户操作。".into(),
        ));
    }
    Ok(())
}
