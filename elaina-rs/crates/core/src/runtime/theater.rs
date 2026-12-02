//! Surface B — Multimodal Visual Novel RP Theater runtime manager.
//!
//! Owns local card library (`Data/Theater/cards.json`), branchable RP sessions
//! (`Data/Theater/sessions.json`), SillyTavern Chara Card v2 PNG/JSON import,
//! Memory Firewall enforcement, hybrid Lorebook retrieval, unified `StageBeat`
//! turn execution, and cached scene background / Event CG generation.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use base64::Engine;
use chrono::Utc;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::domain::stage::{
    can_read_companion_memory, resolve_memory_write_target, CharacterCard, CharacterVisualKind,
    LorebookBudget, MemoryScope, MemoryWriteTarget, PresenceLevel, SceneCacheKey, SceneVisualKind,
    StageBeat, StageSurface, STAGE_BEAT_SCHEMA_ID,
};
use crate::infra::database::MemoryRepo;
use crate::infra::embedding::local_e5::LocalE5Embedder;
use crate::infra::loader::config::RuntimeConfig;
use crate::infra::providers::client_factory::build_clients;
use crate::infra::providers::image_generation::DrawingOptions;
use crate::interface::command::AppCommand;
use crate::interface::new_protocol_id;
use crate::service::performance::{
    parse_chara_card_bytes, AudioSurfaceLease, HybridLorebookRetriever, SceneVisualService,
    SceneVisualStatus, StageBeatStreamParser,
};
use crate::{AppError, Result};

const BUILTIN_ELAINA_CARD_ID: &str = "companion.elaina";
const PNG_MAGIC: &[u8; 8] = b"\x89PNG\r\n\x1a\n";

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TheaterTurn {
    pub id: String,
    pub role: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub user_input: Option<String>,
    #[serde(default)]
    pub beats: Vec<StageBeat>,
    #[serde(default)]
    pub suggested_actions: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub background_path: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cg_path: Option<String>,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TheaterSession {
    pub id: String,
    pub title: String,
    pub card_id: String,
    pub memory_scope: MemoryScope,
    #[serde(default)]
    pub flowback_opt_in: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub current_scene_tag: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub current_lighting: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub current_bgm_mood: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub current_background_path: Option<String>,
    #[serde(default)]
    pub turns: Vec<TheaterTurn>,
    pub updated_at: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct TheaterCatalog {
    pub version: u32,
    #[serde(default)]
    pub cards: Vec<CharacterCard>,
    #[serde(default)]
    pub sessions: Vec<TheaterSession>,
}

pub struct TheaterManager {
    theater_dir: PathBuf,
    catalog: Mutex<TheaterCatalog>,
    pub scene_visuals: Arc<SceneVisualService>,
    pub audio_lease: AudioSurfaceLease,
}

impl TheaterManager {
    pub fn new(project_root: &Path) -> Self {
        let theater_dir = project_root.join("Data").join("Theater");
        let mut catalog = Self::load_catalog(&theater_dir);
        Self::ensure_builtin_companion_card(&mut catalog);
        Self {
            theater_dir,
            catalog: Mutex::new(catalog),
            scene_visuals: Arc::new(SceneVisualService::new(project_root)),
            audio_lease: AudioSurfaceLease::new(),
        }
    }

    fn load_catalog(theater_dir: &Path) -> TheaterCatalog {
        let path = theater_dir.join("catalog.json");
        std::fs::read_to_string(&path)
            .ok()
            .and_then(|raw| serde_json::from_str::<TheaterCatalog>(&raw).ok())
            .unwrap_or(TheaterCatalog {
                version: 1,
                cards: Vec::new(),
                sessions: Vec::new(),
            })
    }

    fn save_catalog(&self, catalog: &TheaterCatalog) -> Result<()> {
        std::fs::create_dir_all(&self.theater_dir)?;
        let path = self.theater_dir.join("catalog.json");
        let tmp = self.theater_dir.join("catalog.json.tmp");
        std::fs::write(&tmp, serde_json::to_vec_pretty(catalog)?)?;
        std::fs::rename(&tmp, &path)?;
        Ok(())
    }

    fn ensure_builtin_companion_card(catalog: &mut TheaterCatalog) {
        if catalog.cards.iter().any(|c| c.id == BUILTIN_ELAINA_CARD_ID) {
            return;
        }
        catalog.cards.insert(
            0,
            CharacterCard {
                id: BUILTIN_ELAINA_CARD_ID.into(),
                name: "伊蕾娜 (灰之魔女)".into(),
                description: "旅途中的灰之魔女伊蕾娜。银灰长发与琉璃色眼眸，机敏优雅、偶尔有点小得意，喜欢面包与异国奇谭。".into(),
                personality: "从容、聪慧、略带调皮与自恋，内心温柔而重情义。".into(),
                scenario: "黄昏细雨落在异国港口小镇的旅店窗棂上，炉火微暖，两杯红茶刚端上木桌，一段新的故事正要展开。".into(),
                first_mes: "外面的雨一时半会儿看来是停不了了呢。正好，旅店的红茶还热着——今晚你想听哪一段旅途故事，还是说……我们现在就去写一段新的？".into(),
                mes_example: String::new(),
                system_prompt: String::new(),
                creator_notes: "《妮可冒险谭》内置伴侣篇章。可按需开启与主伴侣共享记忆。".into(),
                tags: vec!["伴侣预设".into(), "魔女之旅".into(), "妮可冒险谭".into()],
                visual_kind: CharacterVisualKind::LayeredRig,
                avatar_path: None,
                expression_sprites: Default::default(),
                voice_binding: None,
                memory_scope: MemoryScope::CompanionShared,
                lorebook: Vec::new(),
            },
        );
    }

    pub fn snapshot(&self) -> Result<Value> {
        let catalog = self
            .catalog
            .lock()
            .map_err(|_| AppError::Other("Theater catalog lock poisoned".into()))?;
        let sessions: Vec<Value> = catalog
            .sessions
            .iter()
            .map(|s| {
                json!({
                    "id": s.id,
                    "title": s.title,
                    "cardId": s.card_id,
                    "memoryScope": s.memory_scope,
                    "flowbackOptIn": s.flowback_opt_in,
                    "turnCount": s.turns.len(),
                    "currentSceneTag": s.current_scene_tag,
                    "currentBackgroundPath": s.current_background_path,
                    "updatedAt": s.updated_at,
                })
            })
            .collect();
        Ok(json!({
            "cards": catalog.cards,
            "sessions": sessions,
            "activeAudioSurface": self.audio_lease.active_surface(),
        }))
    }

    pub fn get_session(&self, session_id: &str) -> Result<TheaterSession> {
        let catalog = self
            .catalog
            .lock()
            .map_err(|_| AppError::Other("Theater catalog lock poisoned".into()))?;
        catalog
            .sessions
            .iter()
            .find(|s| s.id == session_id)
            .cloned()
            .ok_or_else(|| AppError::NotFound(format!("Theater session '{session_id}' not found")))
    }

    pub fn import_card_bytes(&self, bytes: &[u8]) -> Result<CharacterCard> {
        let mut card = parse_chara_card_bytes(bytes, None)?;
        if bytes.starts_with(PNG_MAGIC) {
            let avatars_dir = self.theater_dir.join("Avatars");
            std::fs::create_dir_all(&avatars_dir)?;
            let avatar_file = avatars_dir.join(format!("{}.png", card.id));
            std::fs::write(&avatar_file, bytes)?;
            card.avatar_path = Some(avatar_file.to_string_lossy().to_string());
        }
        let mut catalog = self
            .catalog
            .lock()
            .map_err(|_| AppError::Other("Theater catalog lock poisoned".into()))?;
        if let Some(existing) = catalog.cards.iter_mut().find(|c| c.id == card.id) {
            *existing = card.clone();
        } else {
            catalog.cards.push(card.clone());
        }
        self.save_catalog(&catalog)?;
        Ok(card)
    }

    pub fn delete_card(&self, card_id: &str) -> Result<bool> {
        if card_id == BUILTIN_ELAINA_CARD_ID {
            return Err(AppError::Unsupported(
                "内置主伴侣角色预设不可删除".into(),
            ));
        }
        let mut catalog = self
            .catalog
            .lock()
            .map_err(|_| AppError::Other("Theater catalog lock poisoned".into()))?;
        let before = catalog.cards.len();
        catalog.cards.retain(|c| c.id != card_id);
        let removed = catalog.cards.len() < before;
        if removed {
            self.save_catalog(&catalog)?;
        }
        Ok(removed)
    }

    pub fn create_session(&self, card_id: &str, custom_title: Option<&str>) -> Result<TheaterSession> {
        let mut catalog = self
            .catalog
            .lock()
            .map_err(|_| AppError::Other("Theater catalog lock poisoned".into()))?;
        let card = catalog
            .cards
            .iter()
            .find(|c| c.id == card_id)
            .cloned()
            .ok_or_else(|| AppError::NotFound(format!("Theater card '{card_id}' not found")))?;

        let now = Utc::now().to_rfc3339();
        let title = custom_title
            .map(str::trim)
            .filter(|t| !t.is_empty())
            .map(ToOwned::to_owned)
            .unwrap_or_else(|| format!("{} · 冒险谭新篇", card.name));

        let mut turns = Vec::new();
        if !card.first_mes.trim().is_empty() {
            turns.push(TheaterTurn {
                id: new_protocol_id("turn"),
                role: "stage".into(),
                user_input: None,
                beats: vec![StageBeat {
                    schema_id: STAGE_BEAT_SCHEMA_ID.into(),
                    sequence: 1,
                    surface: StageSurface::Theater,
                    speaker_id: card.name.clone(),
                    display_text: card.first_mes.clone(),
                    speech_text: String::new(),
                    speech_language: "ja".into(),
                    emotion: "gentle".into(),
                    motion: "none".into(),
                    posture: None,
                    pause_after_ms: 300,
                    presence_level: PresenceLevel::L3Dialogue,
                    camera: Some(crate::domain::stage::CameraCue::FocusSpeaker),
                    scene_directive: None,
                    final_beat: true,
                }],
                suggested_actions: vec![
                    "顺着她的话聊下去".into(),
                    "环顾四周观察眼前的场景".into(),
                    "提出一个意想不到的提议".into(),
                ],
                background_path: None,
                cg_path: None,
                created_at: now.clone(),
            });
        }

        let session = TheaterSession {
            id: new_protocol_id("theater"),
            title,
            card_id: card.id.clone(),
            memory_scope: card.memory_scope,
            flowback_opt_in: false,
            current_scene_tag: Some("opening_scene".into()),
            current_lighting: Some("warm_dusk".into()),
            current_bgm_mood: Some("gentle_ambient".into()),
            current_background_path: None,
            turns,
            updated_at: now,
        };
        catalog.sessions.insert(0, session.clone());
        self.save_catalog(&catalog)?;
        Ok(session)
    }

    pub fn delete_session(&self, session_id: &str) -> Result<bool> {
        let mut catalog = self
            .catalog
            .lock()
            .map_err(|_| AppError::Other("Theater catalog lock poisoned".into()))?;
        let before = catalog.sessions.len();
        catalog.sessions.retain(|s| s.id != session_id);
        let removed = catalog.sessions.len() < before;
        if removed {
            self.save_catalog(&catalog)?;
        }
        Ok(removed)
    }

    pub fn update_session_settings(
        &self,
        session_id: &str,
        memory_scope: Option<MemoryScope>,
        flowback_opt_in: Option<bool>,
    ) -> Result<TheaterSession> {
        let mut catalog = self
            .catalog
            .lock()
            .map_err(|_| AppError::Other("Theater catalog lock poisoned".into()))?;
        let session = catalog
            .sessions
            .iter_mut()
            .find(|s| s.id == session_id)
            .ok_or_else(|| AppError::NotFound(format!("Theater session '{session_id}' not found")))?;

        if let Some(scope) = memory_scope {
            // Imported non-companion cards can only stay isolated unless explicitly shared on built-in companion.
            if scope == MemoryScope::CompanionShared && session.card_id != BUILTIN_ELAINA_CARD_ID {
                return Err(AppError::PermissionDenied(
                    "外部导入角色卡受记忆防火墙保护，仅主伴侣角色支持共享记忆。".into(),
                ));
            }
            session.memory_scope = scope;
            if scope == MemoryScope::Isolated {
                session.flowback_opt_in = false;
            }
        }
        if let Some(opt_in) = flowback_opt_in {
            if opt_in && session.memory_scope != MemoryScope::CompanionShared {
                return Err(AppError::PermissionDenied(
                    "请先开启与主伴侣共享记忆，才能允许剧情回流到主记忆。".into(),
                ));
            }
            session.flowback_opt_in = opt_in;
        }
        session.updated_at = Utc::now().to_rfc3339();
        let updated = session.clone();
        self.save_catalog(&catalog)?;
        Ok(updated)
    }

    pub fn rewind_to_turn(&self, session_id: &str, keep_turns: usize) -> Result<TheaterSession> {
        let mut catalog = self
            .catalog
            .lock()
            .map_err(|_| AppError::Other("Theater catalog lock poisoned".into()))?;
        let session = catalog
            .sessions
            .iter_mut()
            .find(|s| s.id == session_id)
            .ok_or_else(|| AppError::NotFound(format!("Theater session '{session_id}' not found")))?;
        if keep_turns > session.turns.len() {
            return Err(AppError::Parse("Rewind index exceeds turn count".into()));
        }
        session.turns.truncate(keep_turns);
        session.current_background_path = session
            .turns
            .iter()
            .rev()
            .find_map(|t| t.background_path.clone());
        session.updated_at = Utc::now().to_rfc3339();
        let updated = session.clone();
        self.save_catalog(&catalog)?;
        Ok(updated)
    }

    pub async fn send_turn(
        &self,
        session_id: &str,
        user_text: &str,
        config: &RuntimeConfig,
        local_e5: LocalE5Embedder,
        repo: &Arc<dyn MemoryRepo>,
    ) -> Result<Value> {
        let user_text = user_text.trim();
        if user_text.is_empty() {
            return Err(AppError::Parse("Theater input cannot be empty".into()));
        }

        let (session, card) = {
            let catalog = self
                .catalog
                .lock()
                .map_err(|_| AppError::Other("Theater catalog lock poisoned".into()))?;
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
            (session, card)
        };

        // 1. Memory Firewall read check.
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

        // 2. Hybrid Lorebook retrieval (keyword + local E5 when ready).
        let recent_history_text = build_recent_transcript(&session.turns, 10);
        let lore_query = format!("{recent_history_text}\n{user_text}");
        let retriever = HybridLorebookRetriever::with_local_e5(local_e5);
        let lore_hits = retriever
            .retrieve(&card.lorebook, &lore_query, LorebookBudget::default())
            .await;

        // 3. Build VN Director prompt for unified StageBeat NDJSON output.
        let voice_lang = config.companion.tts_speech_language.as_str();
        let system_prompt = build_theater_director_prompt(
            &card,
            &session,
            &companion_facts,
            &lore_hits
                .iter()
                .map(|m| m.content.as_str())
                .collect::<Vec<_>>(),
            voice_lang,
        );
        let user_payload = if recent_history_text.is_empty() {
            format!("【玩家行动/对话】\n{user_text}")
        } else {
            format!("【近期剧情回顾】\n{recent_history_text}\n\n【玩家行动/对话】\n{user_text}")
        };

        let clients = build_clients(config);
        let client = clients
            .get(&config.reason_primary.provider)
            .ok_or_else(|| AppError::Config("请先在设置中配置主推理模型后再启动剧场对话。".into()))?;

        let raw = client
            .chat_with_thinking(
                &config.reason_primary.model,
                &system_prompt,
                &user_payload,
                config.reason_primary.effective_thinking_mode(),
            )
            .await?;

        let (beats, suggested_actions) = parse_theater_output(&raw, &card.name, voice_lang);

        // 4. Non-blocking scene background resolution on scene transitions.
        let mut next_scene_tag = session.current_scene_tag.clone();
        let mut next_lighting = session.current_lighting.clone();
        let mut next_bgm_mood = session.current_bgm_mood.clone();
        let mut next_bg_path = session.current_background_path.clone();
        let mut scene_status = None;

        if let Some(directive) = beats.iter().rev().find_map(|b| b.scene_directive.as_ref()) {
            let tag_changed = next_scene_tag.as_deref() != Some(directive.scene_tag.as_str());
            next_scene_tag = Some(directive.scene_tag.clone());
            if directive.lighting.is_some() {
                next_lighting = directive.lighting.clone();
            }
            if directive.bgm_mood.is_some() {
                next_bgm_mood = directive.bgm_mood.clone();
            }
            if tag_changed || next_bg_path.is_none() {
                let key = SceneCacheKey::new(
                    SceneVisualKind::Background,
                    &directive.scene_tag,
                    next_lighting.as_deref(),
                    Some("anime_vn"),
                );
                let bg_prompt = directive
                    .prompt_hint
                    .clone()
                    .filter(|p| !p.trim().is_empty())
                    .unwrap_or_else(|| {
                        format!(
                            "Anime visual novel background art, no characters, {}, lighting: {}, atmospheric, detailed",
                            directive.scene_tag,
                            next_lighting.as_deref().unwrap_or("cinematic")
                        )
                    });
                match self
                    .scene_visuals
                    .resolve_or_generate(config, &key, &bg_prompt, &DrawingOptions::default())
                    .await
                {
                    Ok(res) => {
                        scene_status = Some(format!("{:?}", res.status));
                        if let Some(path) = res.image_path {
                            next_bg_path = Some(path.to_string_lossy().to_string());
                        }
                    }
                    Err(err) => {
                        tracing::warn!("Theater scene background generation skipped: {err}");
                        scene_status = Some("DegradedError".into());
                    }
                }
            }
        }

        // 5. Memory Firewall write target check.
        let write_target = resolve_memory_write_target(
            StageSurface::Theater,
            session.memory_scope,
            &session.id,
            session.flowback_opt_in,
        );
        if write_target == MemoryWriteTarget::CompanionMainMemory {
            let stage_summary = beats
                .iter()
                .map(|b| format!("{}: {}", b.speaker_id, b.display_text))
                .collect::<Vec<_>>()
                .join("\n");
            let _ = repo.record_memory_exchange(
                user_text,
                "",
                &stage_summary,
                &format!("theater:{}", session.id),
                true,
            );
        }

        // 6. Append turns and persist session.
        let now = Utc::now().to_rfc3339();
        let user_turn = TheaterTurn {
            id: new_protocol_id("turn"),
            role: "user".into(),
            user_input: Some(user_text.to_string()),
            beats: Vec::new(),
            suggested_actions: Vec::new(),
            background_path: next_bg_path.clone(),
            cg_path: None,
            created_at: now.clone(),
        };
        let stage_turn = TheaterTurn {
            id: new_protocol_id("turn"),
            role: "stage".into(),
            user_input: None,
            beats,
            suggested_actions,
            background_path: next_bg_path.clone(),
            cg_path: None,
            created_at: now.clone(),
        };

        let updated_session = {
            let mut catalog = self
                .catalog
                .lock()
                .map_err(|_| AppError::Other("Theater catalog lock poisoned".into()))?;
            let target = catalog
                .sessions
                .iter_mut()
                .find(|s| s.id == session_id)
                .ok_or_else(|| {
                    AppError::NotFound(format!("Theater session '{session_id}' not found"))
                })?;
            target.current_scene_tag = next_scene_tag;
            target.current_lighting = next_lighting;
            target.current_bgm_mood = next_bgm_mood;
            target.current_background_path = next_bg_path;
            target.turns.push(user_turn);
            target.turns.push(stage_turn.clone());
            target.updated_at = now;
            let cloned = target.clone();
            self.save_catalog(&catalog)?;
            cloned
        };

        Ok(json!({
            "session": updated_session,
            "latestTurn": stage_turn,
            "sceneStatus": scene_status,
            "loreMatched": lore_hits.len(),
            "memoryWriteTarget": match write_target {
                MemoryWriteTarget::CompanionMainMemory => "companion_shared",
                MemoryWriteTarget::TheaterSessionOnly { .. } => "theater_isolated",
            },
        }))
    }

    pub async fn generate_cg_for_turn(
        &self,
        session_id: &str,
        turn_id: &str,
        config: &RuntimeConfig,
    ) -> Result<Value> {
        let (card, turn, scene_tag, lighting) = {
            let catalog = self
                .catalog
                .lock()
                .map_err(|_| AppError::Other("Theater catalog lock poisoned".into()))?;
            let session = catalog
                .sessions
                .iter()
                .find(|s| s.id == session_id)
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
                .cloned()
                .ok_or_else(|| AppError::NotFound("Theater turn not found".into()))?;
            (
                card,
                turn,
                session.current_scene_tag.clone(),
                session.current_lighting.clone(),
            )
        };

        let moment_text = turn
            .beats
            .iter()
            .map(|b| format!("{}: {}", b.speaker_id, b.display_text))
            .collect::<Vec<_>>()
            .join(" ");
        let cg_tag = format!("cg_{}_{}", turn.id, scene_tag.as_deref().unwrap_or("moment"));
        let key = SceneCacheKey::new(
            SceneVisualKind::EventCg,
            &cg_tag,
            lighting.as_deref(),
            Some("anime_cg"),
        );
        let prompt = format!(
            "High-quality anime visual novel event CG illustration. Character: {} ({}). Scene: {}. Lighting: {}. Moment: {}",
            card.name,
            card.description.chars().take(160).collect::<String>(),
            scene_tag.as_deref().unwrap_or("story scene"),
            lighting.as_deref().unwrap_or("cinematic"),
            moment_text.chars().take(240).collect::<String>(),
        );

        let resolution = self
            .scene_visuals
            .resolve_or_generate(config, &key, &prompt, &DrawingOptions::default())
            .await?;

        if let Some(path) = &resolution.image_path {
            let path_str = path.to_string_lossy().to_string();
            let mut catalog = self
                .catalog
                .lock()
                .map_err(|_| AppError::Other("Theater catalog lock poisoned".into()))?;
            if let Some(session) = catalog.sessions.iter_mut().find(|s| s.id == session_id) {
                if let Some(t) = session.turns.iter_mut().find(|t| t.id == turn_id) {
                    t.cg_path = Some(path_str);
                }
                session.updated_at = Utc::now().to_rfc3339();
            }
            self.save_catalog(&catalog)?;
        }

        Ok(json!({
            "status": match resolution.status {
                SceneVisualStatus::CacheHit => "cache_hit",
                SceneVisualStatus::Generated => "generated",
                SceneVisualStatus::DegradedUnconfigured => "unconfigured",
            },
            "imagePath": resolution.image_path.map(|p| p.to_string_lossy().to_string()),
            "detail": resolution.detail,
        }))
    }
}

fn build_recent_transcript(turns: &[TheaterTurn], limit: usize) -> String {
    turns
        .iter()
        .rev()
        .take(limit)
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
        .collect::<Vec<_>>()
        .join("\n")
}

fn build_theater_director_prompt(
    card: &CharacterCard,
    session: &TheaterSession,
    companion_facts: &[String],
    lore_entries: &[&str],
    voice_lang: &str,
) -> String {
    let mut prompt = format!(
        "你是多模态视觉小说剧场的演出导演与角色扮演引擎。\n\
         # 当前主角设定\n\
         - 名称: {}\n\
         - 外观与背景: {}\n\
         - 性格: {}\n\
         - 初始场景: {}\n",
        card.name, card.description, card.personality, card.scenario
    );
    if !card.system_prompt.is_empty() {
        prompt.push_str(&format!("- 卡片补充设定: {}\n", card.system_prompt));
    }
    if !companion_facts.is_empty() {
        prompt.push_str("\n# 与主伴侣共享的长期记忆参考\n");
        for fact in companion_facts {
            prompt.push_str(&format!("- {fact}\n"));
        }
    }
    if !lore_entries.is_empty() {
        prompt.push_str("\n# 本轮命中的世界书设定 (Lorebook)\n");
        for entry in lore_entries {
            prompt.push_str(&format!("- {entry}\n"));
        }
    }
    prompt.push_str(&format!(
        "\n# 当前舞台状态\n- sceneTag: {}\n- lighting: {}\n- bgmMood: {}\n\n\
         # 输出协议 (NDJSON)\n\
         请输出 1 到 4 行纯 JSON 对象（每行一个对象，不要 Markdown 代码块）：\n\
         1. 演出节拍对象（按顺序 sequence=1..N，最后一个 finalBeat=true）：\n\
         {{\"type\":\"stage_beat\",\"schemaId\":\"{STAGE_BEAT_SCHEMA_ID}\",\"sequence\":1,\"surface\":\"theater\",\"speakerId\":\"{}\",\"displayText\":\"中文对白或精炼描写\",\"speechText\":\"适合{voice_lang}语音朗读的纯台词（旁白可留空）\",\"speechLanguage\":\"{voice_lang}\",\"emotion\":\"gentle|happy|surprised|shy|sad|angry|calm|teasing\",\"motion\":\"none\",\"pauseAfterMs\":280,\"camera\":\"focus_speaker|wide|close_up|center\",\"finalBeat\":true}}\n\
         - 仅当场景真正发生切换时，在第一个节拍加入 \"sceneDirective\":{{\"sceneTag\":\"english_snake_tag\",\"lighting\":\"warm_lamp\",\"bgmMood\":\"soft_rain\",\"promptHint\":\"anime visual novel background, no characters, ...\",\"generateCg\":false}}。\n\
         2. 可选最后附带一行行动灵感：\n\
         {{\"type\":\"sparks\",\"actions\":[\"选项一\",\"选项二\",\"选项三\"]}}\n",
        session.current_scene_tag.as_deref().unwrap_or("opening_scene"),
        session.current_lighting.as_deref().unwrap_or("warm_dusk"),
        session.current_bgm_mood.as_deref().unwrap_or("gentle_ambient"),
        card.name,
    ));
    prompt
}

fn parse_theater_output(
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

fn default_sparks(sparks: Vec<String>) -> Vec<String> {
    if !sparks.is_empty() {
        return sparks;
    }
    vec![
        "继续追问细节".into(),
        "轻轻回应她的情绪".into(),
        "推进到下一个场景".into(),
    ]
}

impl super::AppRuntime {
    pub(in crate::runtime) fn dispatch_theater_read(
        &self,
        scope: &str,
        command: &AppCommand,
    ) -> Option<Result<Value>> {
        match scope {
            "theater_state" => Some(self.theater.snapshot()),
            "theater_session" => {
                let session_id = command
                    .payload
                    .get("session_id")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .trim();
                if session_id.is_empty() {
                    return Some(Err(AppError::Parse(
                        "theater_session requires non-empty 'session_id'".into(),
                    )));
                }
                Some(
                    self.theater
                        .get_session(session_id)
                        .and_then(|s| serde_json::to_value(s).map_err(AppError::from)),
                )
            }
            _ => None,
        }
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
                Some(
                    self.theater
                        .create_session(card_id, title)
                        .and_then(|session| serde_json::to_value(session).map_err(AppError::from)),
                )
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
                Some(
                    self.theater
                        .update_session_settings(session_id, memory_scope, flowback_opt_in)
                        .and_then(|session| serde_json::to_value(session).map_err(AppError::from)),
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
                let config = self.current_runtime_config();
                Some(
                    self.theater
                        .send_turn(
                            session_id,
                            text,
                            &config,
                            self.local_embedder.clone(),
                            &self.repo,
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
                let config = self.current_runtime_config();
                Some(
                    self.theater
                        .generate_cg_for_turn(session_id, turn_id, &config)
                        .await,
                )
            }
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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

        // Import an external JSON Chara Card v2 -> strictly Isolated by default.
        let card_json = serde_json::json!({
            "spec": "chara_card_v2",
            "data": {
                "name": "Fran",
                "description": "Stardust Witch",
                "first_mes": "好久不见，伊蕾娜。"
            }
        })
        .to_string();
        let card = mgr.import_card_bytes(card_json.as_bytes()).unwrap();
        assert_eq!(card.memory_scope, MemoryScope::Isolated);

        let session = mgr.create_session(&card.id, None).unwrap();
        assert_eq!(session.turns.len(), 1);
        assert_eq!(session.memory_scope, MemoryScope::Isolated);

        // Memory Firewall blocks sharing companion memory for external imported cards.
        let err = mgr
            .update_session_settings(&session.id, Some(MemoryScope::CompanionShared), None)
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
}
