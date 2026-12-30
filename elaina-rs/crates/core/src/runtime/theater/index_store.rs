//! Persistent SQLite metadata index (`Data/Theater/theater_index.db`) and bounded LRU
//! on-demand disk stores for Theater character cards and RP sessions.
//!
//! Portable JSON files (`cards/*.json`, `sessions/*.json`, `catalog_meta.json`) remain the
//! durable source of truth. `theater_index.db` caches lightweight summaries validated by
//! `(file_size, mtime_secs, mtime_nanos)` so warm cold starts perform zero JSON parsing for
//! unchanged cards and sessions, while active cards/sessions load on demand into bounded
//! LRU hot caches (`MAX_HOT_CARDS = 12`, `MAX_HOT_SESSIONS = 8`).
//!
//! Safety invariant: dirty entries (`dirty_gen > 0`) and entries not yet backed by a file on
//! disk are pinned and NEVER evicted until persisted.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::RwLock;
use std::time::UNIX_EPOCH;

use rusqlite::{params, Connection};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::domain::stage::{
    CharacterCard, CharacterVisualKind, MemoryScope, VoiceBinding,
};
use crate::service::performance::{extract_thinking_blocks, strip_status_blocks_for_prompt};

use super::helpers::{
    build_card_summary_preview, card_has_tavern_frontend, extract_session_opening_preview,
    infer_session_greeting_index, invalidate_session_catgod_oracle_ledger,
    normalize_greeting_fingerprint,
};
use super::models::{
    heal_lorebook_entries_at_depth, write_atomic_compact_json, TheaterSession,
    TheaterSessionDiskRef, TheaterTurn, CATALOG_CARDS_DIR, CATALOG_SESSIONS_DIR,
};
use super::sync::{canonical_card_sha256, sha256_json};

pub(super) const MAX_HOT_CARDS: usize = 12;
pub(super) const MAX_HOT_SESSIONS: usize = 8;
pub(super) const THEATER_INDEX_DB_FILE: &str = "theater_index.db";
const INDEX_SCHEMA_VERSION: i32 = 1;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TheaterCacheStats {
    pub indexed_cards: usize,
    pub hot_cards: usize,
    pub max_hot_cards: usize,
    pub indexed_sessions: usize,
    pub hot_sessions: usize,
    pub max_hot_sessions: usize,
    pub index_db_exists: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct CardSummary {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub character_version: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_update_url: Option<String>,
    #[serde(default)]
    pub tags: Vec<String>,
    pub visual_kind: CharacterVisualKind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub avatar_path: Option<String>,
    #[serde(default)]
    pub expression_sprites: BTreeMap<String, String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub voice_binding: Option<VoiceBinding>,
    pub memory_scope: MemoryScope,
    #[serde(default)]
    pub linked_worldbooks: Vec<String>,
    pub lorebook_count: usize,
    pub regex_count: usize,
    pub tavern_helper_script_count: usize,
    pub alternate_greeting_count: usize,
    pub has_tavern_frontend: bool,
    pub has_ruby_analyzer: bool,
    #[serde(default)]
    pub summary_preview: String,
    #[serde(default)]
    pub canonical_sha256: String,
}

impl CardSummary {
    pub(super) fn from_card(card: &CharacterCard) -> Self {
        let alt_greeting_count = card
            .alternate_greetings
            .iter()
            .filter(|g| !g.trim().is_empty())
            .count();
        Self {
            id: card.id.clone(),
            name: card.name.clone(),
            character_version: card.character_version.clone(),
            source_update_url: card.source_update_url.clone(),
            tags: card.tags.clone(),
            visual_kind: card.visual_kind,
            avatar_path: card.avatar_path.clone(),
            expression_sprites: card.expression_sprites.clone(),
            voice_binding: card.voice_binding.clone(),
            memory_scope: card.memory_scope,
            linked_worldbooks: card.linked_worldbooks.clone(),
            lorebook_count: card.lorebook.len(),
            regex_count: card.regex_scripts.len(),
            tavern_helper_script_count: card.tavern_helper_scripts.len(),
            alternate_greeting_count: alt_greeting_count,
            has_tavern_frontend: card_has_tavern_frontend(card),
            has_ruby_analyzer: card.ruby_analyzer_config.is_some(),
            summary_preview: build_card_summary_preview(card),
            canonical_sha256: canonical_card_sha256(card),
        }
    }

    pub(super) fn to_slim_ipc_value(&self, gallery_dir: Option<&str>) -> Value {
        let mut obj = serde_json::Map::new();
        obj.insert("id".into(), json!(self.id));
        obj.insert("name".into(), json!(self.name));
        if !self.character_version.is_empty() {
            obj.insert("characterVersion".into(), json!(self.character_version));
        }
        if let Some(ref url) = self.source_update_url {
            obj.insert("sourceUpdateUrl".into(), json!(url));
        }
        obj.insert("description".into(), json!(""));
        obj.insert("alternateGreetings".into(), json!([]));
        obj.insert("tags".into(), json!(self.tags));
        obj.insert("visualKind".into(), json!(self.visual_kind));
        if let Some(ref av) = self.avatar_path {
            obj.insert("avatarPath".into(), json!(av));
        }
        obj.insert("expressionSprites".into(), json!(self.expression_sprites));
        if let Some(ref vb) = self.voice_binding {
            obj.insert("voiceBinding".into(), json!(vb));
        }
        obj.insert("memoryScope".into(), json!(self.memory_scope));
        obj.insert("lorebook".into(), json!([]));
        obj.insert("linkedWorldbooks".into(), json!(self.linked_worldbooks));
        obj.insert("regexScripts".into(), json!([]));
        obj.insert("tavernHelperScripts".into(), json!([]));
        if let Some(gd) = gallery_dir.filter(|s| !s.trim().is_empty()) {
            obj.insert("galleryDir".into(), json!(gd));
        }
        obj.insert("isSummary".into(), json!(true));
        obj.insert("lorebookCount".into(), json!(self.lorebook_count));
        obj.insert("regexCount".into(), json!(self.regex_count));
        obj.insert(
            "tavernHelperScriptCount".into(),
            json!(self.tavern_helper_script_count),
        );
        obj.insert(
            "alternateGreetingCount".into(),
            json!(self.alternate_greeting_count),
        );
        obj.insert("hasTavernFrontend".into(), json!(self.has_tavern_frontend));
        obj.insert("hasRubyAnalyzer".into(), json!(self.has_ruby_analyzer));
        obj.insert("summaryPreview".into(), json!(self.summary_preview));
        Value::Object(obj)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct SessionSummary {
    pub id: String,
    pub title: String,
    pub card_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub greeting_index: Option<usize>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub opening_preview: Option<String>,
    pub memory_scope: MemoryScope,
    #[serde(default)]
    pub flowback_opt_in: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub preset_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub persona_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub user_name_override: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub provider_override: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model_override: Option<String>,
    #[serde(default)]
    pub worldbook_ids: Vec<String>,
    pub turn_count: usize,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub current_scene_tag: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub current_background_path: Option<String>,
    #[serde(default)]
    pub guest_card_ids: Vec<String>,
    #[serde(default)]
    pub speaker_voice_map: BTreeMap<String, String>,
    #[serde(default)]
    pub updated_at: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub active_leaf_id: Option<String>,
    #[serde(default)]
    pub node_count: usize,
    #[serde(default)]
    pub disk_sha256: String,
    #[serde(default)]
    pub has_drawing_provider: bool,
}

impl SessionSummary {
    pub(super) fn from_session(
        session: &TheaterSession,
        resolved_greeting_index: Option<usize>,
        opening_preview: Option<String>,
    ) -> Self {
        Self::from_session_with_turn_count(
            session,
            resolved_greeting_index,
            opening_preview,
            session.turns.len(),
        )
    }

    pub(super) fn from_session_with_turn_count(
        session: &TheaterSession,
        resolved_greeting_index: Option<usize>,
        opening_preview: Option<String>,
        turn_count: usize,
    ) -> Self {
        Self::from_session_with_sha256(
            session,
            resolved_greeting_index,
            opening_preview,
            turn_count,
            None,
        )
    }

    pub(super) fn from_session_with_sha256(
        session: &TheaterSession,
        resolved_greeting_index: Option<usize>,
        opening_preview: Option<String>,
        turn_count: usize,
        precomputed_disk_sha256: Option<String>,
    ) -> Self {
        let disk_sha256 = precomputed_disk_sha256.unwrap_or_else(|| {
            let disk_view = TheaterSessionDiskRef::from_session(session);
            sha256_json(&disk_view)
        });
        Self {
            id: session.id.clone(),
            title: session.title.clone(),
            card_id: session.card_id.clone(),
            greeting_index: resolved_greeting_index,
            opening_preview,
            memory_scope: session.memory_scope,
            flowback_opt_in: session.flowback_opt_in,
            preset_id: session.preset_id.clone(),
            persona_id: session.persona_id.clone(),
            user_name_override: session.user_name_override.clone(),
            provider_override: session.provider_override.clone(),
            model_override: session.model_override.clone(),
            worldbook_ids: session.worldbook_ids.clone(),
            turn_count,
            current_scene_tag: session.current_scene_tag.clone(),
            current_background_path: session.current_background_path.clone(),
            guest_card_ids: session.guest_card_ids.clone(),
            speaker_voice_map: session.speaker_voice_map.clone(),
            updated_at: session.updated_at.clone(),
            active_leaf_id: session.active_leaf_id.clone(),
            node_count: session.story_nodes.len(),
            disk_sha256,
            has_drawing_provider: session
                .drawing
                .provider
                .as_deref()
                .is_some_and(|p| !p.trim().is_empty()),
        }
    }

    pub(super) fn to_snapshot_ipc_value(&self) -> Value {
        json!({
            "id": self.id,
            "title": self.title,
            "cardId": self.card_id,
            "greetingIndex": self.greeting_index,
            "openingPreview": self.opening_preview,
            "memoryScope": self.memory_scope,
            "flowbackOptIn": self.flowback_opt_in,
            "presetId": self.preset_id,
            "personaId": self.persona_id,
            "userNameOverride": self.user_name_override,
            "providerOverride": self.provider_override,
            "modelOverride": self.model_override,
            "worldbookIds": self.worldbook_ids,
            "turnCount": self.turn_count,
            "currentSceneTag": self.current_scene_tag,
            "currentBackgroundPath": self.current_background_path,
            "guestCardIds": self.guest_card_ids,
            "speakerVoiceMap": self.speaker_voice_map,
            "updatedAt": self.updated_at,
        })
    }
}

#[derive(Debug, Clone)]
pub(super) struct HotEntry<T> {
    pub value: T,
    pub last_access: u64,
    /// `0` means clean (matches disk); `> 0` means modified in RAM and pinned against eviction.
    pub dirty_gen: u64,
}

#[derive(Debug, Clone)]
pub(crate) struct CardStore {
    cards_dir: PathBuf,
    max_hot: usize,
    order: Vec<String>,
    summaries: HashMap<String, CardSummary>,
    file_names: HashMap<String, String>,
    hot: HashMap<String, HotEntry<CharacterCard>>,
    access_clock: u64,
    dirty_clock: u64,
}

impl Default for CardStore {
    fn default() -> Self {
        Self::new(PathBuf::new(), MAX_HOT_CARDS)
    }
}

impl CardStore {
    pub(super) fn new(cards_dir: PathBuf, max_hot: usize) -> Self {
        Self {
            cards_dir,
            max_hot: max_hot.max(1),
            order: Vec::new(),
            summaries: HashMap::new(),
            file_names: HashMap::new(),
            hot: HashMap::new(),
            access_clock: 0,
            dirty_clock: 0,
        }
    }

    fn next_access(&mut self) -> u64 {
        self.access_clock = self.access_clock.wrapping_add(1).max(1);
        self.access_clock
    }

    fn next_dirty(&mut self) -> u64 {
        self.dirty_clock = self.dirty_clock.wrapping_add(1).max(1);
        self.dirty_clock
    }

    pub(crate) fn len(&self) -> usize {
        self.order.len()
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.order.is_empty()
    }

    pub(crate) fn hot_len(&self) -> usize {
        self.hot.len()
    }

    pub(crate) fn max_hot(&self) -> usize {
        self.max_hot
    }

    pub(crate) fn contains_id(&self, id: &str) -> bool {
        self.summaries.contains_key(id)
    }

    #[cfg(test)]
    pub(crate) fn is_hot(&self, id: &str) -> bool {
        self.hot.contains_key(id)
    }

    pub(crate) fn order(&self) -> &[String] {
        &self.order
    }

    #[cfg(test)]
    pub(crate) fn first_id(&self) -> Option<&str> {
        self.order.first().map(String::as_str)
    }

    pub(crate) fn summary(&self, id: &str) -> Option<&CardSummary> {
        self.summaries.get(id)
    }

    pub(crate) fn summaries_in_order(&self) -> impl Iterator<Item = &CardSummary> {
        self.order
            .iter()
            .filter_map(|id| self.summaries.get(id))
    }

    pub(crate) fn get_hot(&self, id: &str) -> Option<&CharacterCard> {
        self.hot.get(id).map(|e| &e.value)
    }

    pub(super) fn get_hot_entry(&self, id: &str) -> Option<&HotEntry<CharacterCard>> {
        self.hot.get(id)
    }

    pub(super) fn file_name(&self, id: &str) -> Option<&str> {
        self.file_names.get(id).map(String::as_str)
    }

    pub(super) fn insert_cold_indexed(
        &mut self,
        id: String,
        file_name: String,
        summary: CardSummary,
    ) {
        if !self.summaries.contains_key(&id) {
            self.order.push(id.clone());
        }
        self.file_names.insert(id.clone(), file_name);
        self.summaries.insert(id, summary);
    }

    pub(super) fn set_order(&mut self, order: Vec<String>) {
        self.order = order;
    }

    fn read_disk_card(&self, id: &str) -> Option<CharacterCard> {
        let file_name = self.file_names.get(id)?;
        let path = self.cards_dir.join(file_name);
        let bytes = std::fs::read(&path).ok()?;
        let mut card = serde_json::from_slice::<CharacterCard>(&bytes).ok()?;
        if heal_lorebook_entries_at_depth(&mut card.lorebook) > 0 {
            let _ = write_atomic_compact_json(&path, &card);
        }
        Some(card)
    }

    /// Reads a card without modifying LRU residency (clones from hot cache if already loaded,
    /// otherwise transiently parses from disk and drops after return).
    pub(crate) fn read_transient(&self, id: &str) -> Option<CharacterCard> {
        if let Some(entry) = self.hot.get(id) {
            return Some(entry.value.clone());
        }
        self.read_disk_card(id)
    }

    fn ensure_loaded(&mut self, id: &str) -> bool {
        if self.hot.contains_key(id) {
            let tick = self.next_access();
            if let Some(entry) = self.hot.get_mut(id) {
                entry.last_access = tick;
            }
            return true;
        }
        if !self.summaries.contains_key(id) {
            return false;
        }
        let Some(card) = self.read_disk_card(id) else {
            return false;
        };
        let tick = self.next_access();
        self.hot.insert(
            id.to_string(),
            HotEntry {
                value: card,
                last_access: tick,
                dirty_gen: 0,
            },
        );
        self.evict_if_needed(Some(id));
        true
    }

    pub(crate) fn get(&mut self, id: &str) -> Option<&CharacterCard> {
        if !self.ensure_loaded(id) {
            return None;
        }
        self.hot.get(id).map(|e| &e.value)
    }

    pub(crate) fn get_cloned(&mut self, id: &str) -> Option<CharacterCard> {
        self.get(id).cloned()
    }

    pub(crate) fn get_mut(&mut self, id: &str) -> Option<&mut CharacterCard> {
        if !self.ensure_loaded(id) {
            return None;
        }
        let dirty_gen = self.next_dirty();
        let entry = self.hot.get_mut(id)?;
        entry.dirty_gen = dirty_gen;
        Some(&mut entry.value)
    }

    /// Loads a card cleanly and marks it dirty ONLY if `f` reports a state mutation (`changed == true`).
    pub(crate) fn mutate_if_changed<R, F>(&mut self, id: &str, f: F) -> Option<(bool, R)>
    where
        F: FnOnce(&mut CharacterCard) -> (bool, R),
    {
        if !self.ensure_loaded(id) {
            return None;
        }
        let (changed, res) = {
            let entry = self.hot.get_mut(id)?;
            f(&mut entry.value)
        };
        if changed {
            let dirty_gen = self.next_dirty();
            if let Some(entry) = self.hot.get_mut(id) {
                entry.dirty_gen = dirty_gen;
            }
        }
        Some((changed, res))
    }

    pub(super) fn upsert(&mut self, card: CharacterCard) {
        let id = card.id.clone();
        let summary = CardSummary::from_card(&card);
        if !self.summaries.contains_key(&id) {
            self.order.push(id.clone());
        }
        self.summaries.insert(id.clone(), summary);
        let tick = self.next_access();
        let dirty_gen = self.next_dirty();
        self.hot.insert(
            id.clone(),
            HotEntry {
                value: card,
                last_access: tick,
                dirty_gen,
            },
        );
        self.evict_if_needed(Some(&id));
    }

    pub(super) fn insert_front(&mut self, card: CharacterCard) {
        let id = card.id.clone();
        let summary = CardSummary::from_card(&card);
        if self.summaries.contains_key(&id) {
            self.order.retain(|existing| existing != &id);
        }
        self.order.insert(0, id.clone());
        self.summaries.insert(id.clone(), summary);
        let tick = self.next_access();
        let dirty_gen = self.next_dirty();
        self.hot.insert(
            id.clone(),
            HotEntry {
                value: card,
                last_access: tick,
                dirty_gen,
            },
        );
        self.evict_if_needed(Some(&id));
    }

    pub(super) fn push(&mut self, card: CharacterCard) {
        self.upsert(card);
    }

    pub(super) fn remove(&mut self, id: &str) -> bool {
        let existed = self.summaries.remove(id).is_some();
        if existed {
            self.order.retain(|existing| existing != id);
            self.hot.remove(id);
            self.file_names.remove(id);
        }
        existed
    }

    pub(super) fn mark_persisted(
        &mut self,
        id: &str,
        file_name: String,
        expected_dirty_gen: Option<u64>,
    ) {
        self.file_names.insert(id.to_string(), file_name);
        if let Some(entry) = self.hot.get_mut(id) {
            let summary = CardSummary::from_card(&entry.value);
            self.summaries.insert(id.to_string(), summary);
            let should_clear = match expected_dirty_gen {
                Some(gen) => entry.dirty_gen == gen,
                None => true,
            };
            if should_clear {
                entry.dirty_gen = 0;
            }
        }
        self.evict_if_needed(None);
    }

    pub(super) fn dirty_or_unbacked_hot_ids(&self) -> Vec<String> {
        self.order
            .iter()
            .filter(|id| {
                self.hot.get(*id).is_some_and(|e| {
                    e.dirty_gen > 0 || !self.file_names.contains_key(*id)
                })
            })
            .cloned()
            .collect()
    }

    pub(super) fn hot_ids(&self) -> Vec<String> {
        self.hot.keys().cloned().collect()
    }

    pub(super) fn evict_if_needed(&mut self, keep_id: Option<&str>) {
        while self.hot.len() > self.max_hot {
            let victim = self
                .hot
                .iter()
                .filter(|(id, entry)| {
                    keep_id != Some(id.as_str())
                        && entry.dirty_gen == 0
                        && self.file_names.contains_key(id.as_str())
                })
                .min_by_key(|(_, entry)| entry.last_access)
                .map(|(id, _)| id.clone());
            match victim {
                Some(vid) => {
                    self.hot.remove(&vid);
                }
                None => break,
            }
        }
    }
}

#[derive(Debug, Clone)]
pub(crate) struct SessionStore {
    sessions_dir: PathBuf,
    max_hot: usize,
    order: Vec<String>,
    summaries: HashMap<String, SessionSummary>,
    file_names: HashMap<String, String>,
    hot: HashMap<String, HotEntry<TheaterSession>>,
    pub(super) pending_catgod_invalidations: HashSet<String>,
    access_clock: u64,
    dirty_clock: u64,
}

impl Default for SessionStore {
    fn default() -> Self {
        Self::new(PathBuf::new(), MAX_HOT_SESSIONS)
    }
}

impl SessionStore {
    pub(super) fn new(sessions_dir: PathBuf, max_hot: usize) -> Self {
        Self {
            sessions_dir,
            max_hot: max_hot.max(1),
            order: Vec::new(),
            summaries: HashMap::new(),
            file_names: HashMap::new(),
            hot: HashMap::new(),
            pending_catgod_invalidations: HashSet::new(),
            access_clock: 0,
            dirty_clock: 0,
        }
    }

    fn next_access(&mut self) -> u64 {
        self.access_clock = self.access_clock.wrapping_add(1).max(1);
        self.access_clock
    }

    fn next_dirty(&mut self) -> u64 {
        self.dirty_clock = self.dirty_clock.wrapping_add(1).max(1);
        self.dirty_clock
    }

    pub(crate) fn len(&self) -> usize {
        self.order.len()
    }

    pub(crate) fn hot_len(&self) -> usize {
        self.hot.len()
    }

    pub(crate) fn max_hot(&self) -> usize {
        self.max_hot
    }

    pub(crate) fn contains_id(&self, id: &str) -> bool {
        self.summaries.contains_key(id)
    }

    pub(crate) fn order(&self) -> &[String] {
        &self.order
    }

    pub(crate) fn summary(&self, id: &str) -> Option<&SessionSummary> {
        self.summaries.get(id)
    }

    pub(crate) fn summaries_in_order(&self) -> impl Iterator<Item = &SessionSummary> {
        self.order
            .iter()
            .filter_map(|id| self.summaries.get(id))
    }

    fn theater_dir(&self) -> Option<&Path> {
        self.sessions_dir
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
    }

    pub(crate) fn get_hot(&self, id: &str) -> Option<&TheaterSession> {
        self.hot.get(id).map(|e| &e.value)
    }

    /// Mutates an already-hot session without loading cold sessions from disk, and bumps
    /// `dirty_gen` ONLY when `f` reports `changed == true`.
    pub(crate) fn mutate_hot_if_changed<R, F>(&mut self, id: &str, f: F) -> Option<(bool, R)>
    where
        F: FnOnce(&mut TheaterSession) -> (bool, R),
    {
        if !self.hot.contains_key(id) {
            return None;
        }
        let (changed, res) = {
            let entry = self.hot.get_mut(id)?;
            f(&mut entry.value)
        };
        if changed {
            let dirty_gen = self.next_dirty();
            if let Some(entry) = self.hot.get_mut(id) {
                entry.dirty_gen = dirty_gen;
            }
        }
        Some((changed, res))
    }

    /// Loads a session cleanly and bumps `dirty_gen` ONLY if `f` returns `Ok`.
    /// Failed validation or cancelled paths never leak a dirty LRU pin.
    pub(crate) fn try_mutate<R, E, F>(&mut self, id: &str, f: F) -> std::result::Result<Option<R>, E>
    where
        F: FnOnce(&mut TheaterSession) -> std::result::Result<R, E>,
    {
        if !self.ensure_loaded(id) {
            return Ok(None);
        }
        let res = {
            let Some(entry) = self.hot.get_mut(id) else {
                return Ok(None);
            };
            f(&mut entry.value)
        };
        match res {
            Ok(val) => {
                let dirty_gen = self.next_dirty();
                if let Some(entry) = self.hot.get_mut(id) {
                    entry.dirty_gen = dirty_gen;
                }
                Ok(Some(val))
            }
            Err(err) => Err(err),
        }
    }

    /// Loads a session cleanly and bumps `dirty_gen` ONLY when `f` reports `changed == true`.
    pub(crate) fn mutate_if_changed<R, F>(&mut self, id: &str, f: F) -> Option<(bool, R)>
    where
        F: FnOnce(&mut TheaterSession) -> (bool, R),
    {
        if !self.ensure_loaded(id) {
            return None;
        }
        let (changed, res) = {
            let entry = self.hot.get_mut(id)?;
            f(&mut entry.value)
        };
        if changed {
            let dirty_gen = self.next_dirty();
            if let Some(entry) = self.hot.get_mut(id) {
                entry.dirty_gen = dirty_gen;
            }
        }
        Some((changed, res))
    }

    pub(super) fn record_pending_catgod_invalidations(&mut self, session_ids: &[String]) {
        if session_ids.is_empty() {
            return;
        }
        for sid in session_ids {
            self.pending_catgod_invalidations.insert(sid.clone());
        }
        if let Some(tdir) = self.theater_dir() {
            persist_pending_catgod_invalidations(tdir, session_ids);
        }
    }

    pub(super) fn clear_pending_catgod_invalidation(&mut self, session_id: &str) {
        self.pending_catgod_invalidations.remove(session_id);
        if let Some(tdir) = self.theater_dir() {
            remove_pending_catgod_invalidation(tdir, session_id);
        }
    }

    pub(super) fn get_hot_entry(&self, id: &str) -> Option<&HotEntry<TheaterSession>> {
        self.hot.get(id)
    }

    pub(super) fn insert_cold_indexed(
        &mut self,
        id: String,
        file_name: String,
        summary: SessionSummary,
    ) {
        if !self.summaries.contains_key(&id) {
            self.order.push(id.clone());
        }
        self.file_names.insert(id.clone(), file_name);
        self.summaries.insert(id, summary);
    }

    pub(super) fn set_order(&mut self, order: Vec<String>) {
        self.order = order;
    }

    fn read_disk_session(&self, id: &str) -> Option<TheaterSession> {
        let file_name = self.file_names.get(id)?;
        let path = self.sessions_dir.join(file_name);
        let bytes = std::fs::read(&path).ok()?;
        let mut session = serde_json::from_slice::<TheaterSession>(&bytes).ok()?;
        session.ensure_story_tree();
        Some(session)
    }

    fn ensure_loaded(&mut self, id: &str) -> bool {
        if self.hot.contains_key(id) {
            let tick = self.next_access();
            if let Some(entry) = self.hot.get_mut(id) {
                entry.last_access = tick;
            }
            return true;
        }
        if !self.summaries.contains_key(id) {
            return false;
        }
        let Some(mut session) = self.read_disk_session(id) else {
            return false;
        };
        let was_invalidated = self.pending_catgod_invalidations.remove(id);
        let mut initial_dirty_gen = 0u64;
        if was_invalidated {
            let stripped = invalidate_session_catgod_oracle_ledger(&mut session);
            if stripped {
                let prev_greeting = self.summaries.get(id).and_then(|s| s.greeting_index);
                let resolved_g = session.greeting_index.or(prev_greeting);
                let preview = extract_session_opening_preview(&session);
                let summary = SessionSummary::from_session(&session, resolved_g, preview);
                let persisted = if let (Some(tdir), Some(fname)) =
                    (self.theater_dir(), self.file_names.get(id))
                {
                    persist_cleaned_session_and_clear_pending(
                        tdir,
                        &self.sessions_dir,
                        id,
                        fname,
                        &session,
                        &summary,
                    )
                } else {
                    false
                };
                if persisted {
                    self.summaries.insert(id.to_string(), summary);
                } else {
                    self.pending_catgod_invalidations.insert(id.to_string());
                    initial_dirty_gen = self.next_dirty();
                }
            } else if let Some(tdir) = self.theater_dir() {
                remove_pending_catgod_invalidation(tdir, id);
            }
        }
        let tick = self.next_access();
        self.hot.insert(
            id.to_string(),
            HotEntry {
                value: session,
                last_access: tick,
                dirty_gen: initial_dirty_gen,
            },
        );
        self.evict_if_needed(Some(id));
        true
    }

    pub(crate) fn get(&mut self, id: &str) -> Option<&TheaterSession> {
        if !self.ensure_loaded(id) {
            return None;
        }
        self.hot.get(id).map(|e| &e.value)
    }

    pub(crate) fn get_cloned(&mut self, id: &str) -> Option<TheaterSession> {
        self.get(id).cloned()
    }

    pub(crate) fn get_mut(&mut self, id: &str) -> Option<&mut TheaterSession> {
        if !self.ensure_loaded(id) {
            return None;
        }
        let dirty_gen = self.next_dirty();
        let entry = self.hot.get_mut(id)?;
        entry.dirty_gen = dirty_gen;
        Some(&mut entry.value)
    }

    pub(super) fn insert_front(&mut self, session: TheaterSession, card_hint: Option<&CharacterCard>) {
        let id = session.id.clone();
        let resolved_g = infer_session_greeting_index(&session, card_hint)
            .or_else(|| self.summaries.get(&id).and_then(|s| s.greeting_index));
        let preview = extract_session_opening_preview(&session);
        let summary = SessionSummary::from_session(&session, resolved_g, preview);
        if self.summaries.contains_key(&id) {
            self.order.retain(|existing| existing != &id);
        }
        self.order.insert(0, id.clone());
        self.summaries.insert(id.clone(), summary);
        let tick = self.next_access();
        let dirty_gen = self.next_dirty();
        self.hot.insert(
            id.clone(),
            HotEntry {
                value: session,
                last_access: tick,
                dirty_gen,
            },
        );
        self.evict_if_needed(Some(&id));
    }

    pub(super) fn push(&mut self, session: TheaterSession, card_hint: Option<&CharacterCard>) {
        let id = session.id.clone();
        let resolved_g = infer_session_greeting_index(&session, card_hint)
            .or_else(|| self.summaries.get(&id).and_then(|s| s.greeting_index));
        let preview = extract_session_opening_preview(&session);
        let summary = SessionSummary::from_session(&session, resolved_g, preview);
        if !self.summaries.contains_key(&id) {
            self.order.push(id.clone());
        }
        self.summaries.insert(id.clone(), summary);
        let tick = self.next_access();
        let dirty_gen = self.next_dirty();
        self.hot.insert(
            id.clone(),
            HotEntry {
                value: session,
                last_access: tick,
                dirty_gen,
            },
        );
        self.evict_if_needed(Some(&id));
    }

    pub(super) fn remove(&mut self, id: &str) -> bool {
        let existed = self.summaries.remove(id).is_some();
        if existed {
            self.order.retain(|existing| existing != id);
            self.hot.remove(id);
            self.file_names.remove(id);
            self.pending_catgod_invalidations.remove(id);
            if let Some(tdir) = self.theater_dir() {
                remove_pending_catgod_invalidation(tdir, id);
            }
        }
        existed
    }

    pub(super) fn mark_persisted(
        &mut self,
        id: &str,
        file_name: String,
        card_hint: Option<&CharacterCard>,
        expected_dirty_gen: Option<u64>,
        precomputed_disk_sha256: Option<String>,
    ) {
        self.file_names.insert(id.to_string(), file_name);
        self.pending_catgod_invalidations.remove(id);
        let prev_greeting = self.summaries.get(id).and_then(|s| s.greeting_index);
        if let Some(entry) = self.hot.get_mut(id) {
            let should_clear = match expected_dirty_gen {
                Some(gen) => entry.dirty_gen == gen,
                None => true,
            };
            let resolved_g =
                infer_session_greeting_index(&entry.value, card_hint).or(prev_greeting);
            let preview = extract_session_opening_preview(&entry.value);
            // Reuse precomputed SHA-256 only when the hot session still matches the flushed generation.
            let sha_opt = if should_clear {
                precomputed_disk_sha256.filter(|s| !s.is_empty())
            } else {
                None
            };
            let summary = SessionSummary::from_session_with_sha256(
                &entry.value,
                resolved_g,
                preview,
                entry.value.turns.len(),
                sha_opt,
            );
            self.summaries.insert(id.to_string(), summary);
            if should_clear {
                entry.dirty_gen = 0;
            }
        }
        self.evict_if_needed(None);
    }

    pub(super) fn dirty_or_unbacked_hot_ids(&self) -> Vec<String> {
        self.order
            .iter()
            .filter(|id| {
                self.hot.get(*id).is_some_and(|e| {
                    e.dirty_gen > 0 || !self.file_names.contains_key(*id)
                })
            })
            .cloned()
            .collect()
    }

    pub(super) fn evict_if_needed(&mut self, keep_id: Option<&str>) {
        while self.hot.len() > self.max_hot {
            let victim = self
                .hot
                .iter()
                .filter(|(id, entry)| {
                    keep_id != Some(id.as_str())
                        && entry.dirty_gen == 0
                        && self.file_names.contains_key(id.as_str())
                })
                .min_by_key(|(_, entry)| entry.last_access)
                .map(|(id, _)| id.clone());
            match victim {
                Some(vid) => {
                    self.hot.remove(&vid);
                }
                None => break,
            }
        }
    }
}

// ── SQLite Metadata Index Helpers ────────────────────────────────────────────

pub(super) fn file_stat_signature(path: &Path) -> Option<(u64, i64, u32)> {
    let meta = std::fs::metadata(path).ok()?;
    let size = meta.len();
    let mtime = meta.modified().ok()?;
    let (secs, nanos) = match mtime.duration_since(UNIX_EPOCH) {
        Ok(d) => (d.as_secs() as i64, d.subsec_nanos()),
        Err(e) => {
            let d = e.duration();
            (-(d.as_secs() as i64), d.subsec_nanos())
        }
    };
    Some((size, secs, nanos))
}

fn init_index_schema(conn: &Connection) -> rusqlite::Result<bool> {
    conn.execute_batch(
        "PRAGMA synchronous = NORMAL;
         PRAGMA temp_store = MEMORY;",
    )?;
    let version: i32 = conn.query_row("PRAGMA user_version", [], |row| row.get(0))?;
    if version != INDEX_SCHEMA_VERSION {
        conn.execute_batch(
            "DROP TABLE IF EXISTS card_index;
             DROP TABLE IF EXISTS session_index;",
        )?;
    }
    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS card_index (
             id TEXT PRIMARY KEY,
             file_name TEXT NOT NULL,
             file_size INTEGER NOT NULL,
             mtime_secs INTEGER NOT NULL,
             mtime_nanos INTEGER NOT NULL,
             summary_json TEXT NOT NULL
         );
         CREATE TABLE IF NOT EXISTS session_index (
             id TEXT PRIMARY KEY,
             file_name TEXT NOT NULL,
             file_size INTEGER NOT NULL,
             mtime_secs INTEGER NOT NULL,
             mtime_nanos INTEGER NOT NULL,
             summary_json TEXT NOT NULL
         );
         CREATE TABLE IF NOT EXISTS pending_catgod_invalidations (
             session_id TEXT PRIMARY KEY
         );",
    )?;
    if version != INDEX_SCHEMA_VERSION {
        conn.execute_batch(&format!("PRAGMA user_version = {INDEX_SCHEMA_VERSION};"))?;
        Ok(true)
    } else {
        Ok(false)
    }
}

fn remove_index_db_files(db_path: &Path) {
    let _ = std::fs::remove_file(db_path);
    if let Some(name) = db_path.file_name().and_then(|n| n.to_str()) {
        let _ = std::fs::remove_file(db_path.with_file_name(format!("{name}-wal")));
        let _ = std::fs::remove_file(db_path.with_file_name(format!("{name}-shm")));
        let _ = std::fs::remove_file(db_path.with_file_name(format!("{name}-journal")));
    }
}

fn is_sqlite_corruption_error(err: &rusqlite::Error) -> bool {
    matches!(
        err.sqlite_error_code(),
        Some(rusqlite::ErrorCode::DatabaseCorrupt | rusqlite::ErrorCode::NotADatabase)
    )
}

fn open_index_db_with_busy_timeout(
    theater_dir: &Path,
    busy_timeout_ms: u64,
) -> Option<(Connection, bool)> {
    if !theater_dir.is_dir() && std::fs::create_dir_all(theater_dir).is_err() {
        return None;
    }
    let db_path = theater_dir.join(THEATER_INDEX_DB_FILE);
    let existed = db_path.is_file();
    let try_open = |p: &Path| -> rusqlite::Result<(Connection, bool)> {
        let conn = Connection::open(p)?;
        conn.execute_batch(&format!(
            "PRAGMA busy_timeout = {busy_timeout_ms};
             PRAGMA journal_mode = WAL;
             PRAGMA synchronous = NORMAL;"
        ))?;
        let schema_reset = init_index_schema(&conn)?;
        Ok((conn, !existed || schema_reset))
    };
    match try_open(&db_path) {
        Ok(res) => Some(res),
        Err(err) if is_sqlite_corruption_error(&err) => {
            tracing::warn!(
                "Theater SQLite metadata index is corrupt ({err}); rebuilding cleanly"
            );
            remove_index_db_files(&db_path);
            match try_open(&db_path) {
                Ok((conn, _)) => Some((conn, true)),
                Err(err2) => {
                    tracing::warn!(
                        "Theater SQLite metadata index rebuild failed ({err2}); falling back to in-memory summaries"
                    );
                    None
                }
            }
        }
        Err(err) => {
            tracing::warn!(
                "Theater SQLite metadata index open/init failed without corruption ({err}); preserving DB file"
            );
            None
        }
    }
}

fn open_index_db(theater_dir: &Path) -> Option<(Connection, bool)> {
    open_index_db_with_busy_timeout(theater_dir, 5000)
}

struct CachedIndexRow {
    id: String,
    file_size: u64,
    mtime_secs: i64,
    mtime_nanos: u32,
    summary_json: String,
}

fn load_index_rows(conn: &Connection, table: &str) -> rusqlite::Result<HashMap<String, CachedIndexRow>> {
    let sql = format!(
        "SELECT id, file_name, file_size, mtime_secs, mtime_nanos, summary_json FROM {table}"
    );
    let mut stmt = conn.prepare(&sql)?;
    let rows = stmt.query_map([], |row| {
        let id: String = row.get(0)?;
        let file_name: String = row.get(1)?;
        let file_size: i64 = row.get(2)?;
        let mtime_secs: i64 = row.get(3)?;
        let mtime_nanos: i64 = row.get(4)?;
        let summary_json: String = row.get(5)?;
        Ok((
            file_name,
            CachedIndexRow {
                id,
                file_size: file_size.max(0) as u64,
                mtime_secs,
                mtime_nanos: mtime_nanos.clamp(0, u32::MAX as i64) as u32,
                summary_json,
            },
        ))
    })?;
    let mut map = HashMap::new();
    for item in rows {
        let (file_name, row) = item?;
        map.insert(file_name, row);
    }
    Ok(map)
}

fn load_pending_catgod_invalidations(conn: &Connection) -> rusqlite::Result<HashSet<String>> {
    let mut stmt = conn.prepare("SELECT session_id FROM pending_catgod_invalidations")?;
    let rows = stmt.query_map([], |row| row.get::<_, String>(0))?;
    let mut set = HashSet::new();
    for item in rows {
        set.insert(item?);
    }
    Ok(set)
}

pub(super) fn persist_pending_catgod_invalidations(theater_dir: &Path, session_ids: &[String]) {
    if session_ids.is_empty() {
        return;
    }
    let Some((mut conn, _)) = open_index_db(theater_dir) else {
        return;
    };
    let Ok(tx) = conn.transaction() else {
        return;
    };
    if let Ok(mut stmt) = tx.prepare_cached(
        "INSERT OR IGNORE INTO pending_catgod_invalidations (session_id) VALUES (?1)",
    ) {
        for sid in session_ids {
            let _ = stmt.execute(params![sid]);
        }
    }
    let _ = tx.commit();
}

pub(super) fn remove_pending_catgod_invalidation(theater_dir: &Path, session_id: &str) {
    let db_path = theater_dir.join(THEATER_INDEX_DB_FILE);
    if !db_path.is_file() {
        return;
    }
    let Some((conn, _)) = open_index_db(theater_dir) else {
        return;
    };
    let _ = conn.execute(
        "DELETE FROM pending_catgod_invalidations WHERE session_id = ?1",
        params![session_id],
    );
}

fn persist_cleaned_session_and_clear_pending(
    theater_dir: &Path,
    sessions_dir: &Path,
    session_id: &str,
    file_name: &str,
    session: &TheaterSession,
    summary: &SessionSummary,
) -> bool {
    let session_path = sessions_dir.join(file_name);
    let disk_view = TheaterSessionDiskRef::from_session(session);
    if let Err(err) = write_atomic_compact_json(&session_path, &disk_view) {
        tracing::warn!(
            session_id,
            "Failed to persist cleaned CatGod-invalidated cold session to disk: {err}"
        );
        return false;
    }
    if let Some((mut conn, _)) = open_index_db(theater_dir) {
        if let Ok(tx) = conn.transaction() {
            if let (Some((size, secs, nanos)), Ok(summary_json)) = (
                file_stat_signature(&session_path),
                serde_json::to_string(summary),
            ) {
                let _ = tx.execute(
                    "INSERT OR REPLACE INTO session_index (id, file_name, file_size, mtime_secs, mtime_nanos, summary_json)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                    params![
                        session_id,
                        file_name,
                        size as i64,
                        secs,
                        nanos as i64,
                        summary_json
                    ],
                );
            }
            let _ = tx.execute(
                "DELETE FROM pending_catgod_invalidations WHERE session_id = ?1",
                params![session_id],
            );
            let _ = tx.commit();
        }
    }
    true
}

pub(super) struct ReconciledCatalogStores {
    pub cards: CardStore,
    pub sessions: SessionStore,
    pub card_files: HashMap<String, (String, u64)>,
    pub session_files: HashMap<String, (String, u64)>,
    pub healed_card_ids: Vec<String>,
    pub healed_lore_entries: usize,
}

fn cold_index_worker_count(task_count: usize) -> usize {
    if task_count <= 1 {
        return task_count;
    }
    std::thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(4)
        .clamp(2, 8)
        .min(task_count)
}

/// Computes `turn_count` and borrows the opening stage turn directly from `story_nodes`
/// (`path_node_refs`) when `session.turns` is omitted on disk, avoiding the full active-branch
/// `TheaterTurn` / `stat_data` cloning of `session.ensure_story_tree()`.
fn cold_session_turn_count_and_opening<'a>(
    session: &'a TheaterSession,
) -> (usize, Option<&'a TheaterTurn>) {
    if !session.turns.is_empty() {
        return (
            session.turns.len(),
            session.turns.iter().find(|t| t.role == "stage"),
        );
    }
    if session.story_nodes.is_empty() {
        return (0, None);
    }
    let path_refs = session.path_node_refs(session.active_leaf_id.as_deref());
    let turn_count: usize = path_refs
        .iter()
        .map(|node| {
            if node.user_input.is_some() || !node.user_attachments.is_empty() {
                2
            } else {
                1
            }
        })
        .sum();
    let opening_turn = path_refs
        .iter()
        .map(|node| &node.stage_turn)
        .find(|t| t.role == "stage");
    (turn_count, opening_turn)
}

fn extract_opening_preview_from_turn(opening_turn: &TheaterTurn) -> Option<String> {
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

fn infer_greeting_index_from_turn(
    opening_turn: Option<&TheaterTurn>,
    first_mes: &str,
    alternate_greetings: &[String],
) -> Option<usize> {
    if !alternate_greetings.iter().any(|g| !g.trim().is_empty()) {
        return None;
    }
    let opening_turn = opening_turn?;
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
    candidates.push((0, first_mes));
    for (idx, alt) in alternate_greetings.iter().enumerate() {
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

type CardGreetingPair = (String, Vec<String>);

struct ParsedCardMiss {
    file_name: String,
    final_size: u64,
    final_secs: i64,
    final_nanos: u32,
    summary: CardSummary,
    summary_json: Option<String>,
    healed_lore_entries: usize,
    greeting_pair: Option<CardGreetingPair>,
}

fn process_card_miss(
    path: &Path,
    file_name: String,
    size: u64,
    mtime_secs: i64,
    mtime_nanos: u32,
) -> Option<ParsedCardMiss> {
    let bytes = std::fs::read(path).ok()?;
    let mut card = serde_json::from_slice::<CharacterCard>(&bytes).ok()?;
    let healed = heal_lorebook_entries_at_depth(&mut card.lorebook);
    let (final_size, final_secs, final_nanos) = if healed > 0 {
        if write_atomic_compact_json(path, &card).is_ok() {
            file_stat_signature(path).unwrap_or((size, mtime_secs, mtime_nanos))
        } else {
            (size, mtime_secs, mtime_nanos)
        }
    } else {
        (size, mtime_secs, mtime_nanos)
    };

    let summary = CardSummary::from_card(&card);
    let summary_json = serde_json::to_string(&summary).ok();
    let greeting_pair = if summary.alternate_greeting_count > 0 {
        Some((
            std::mem::take(&mut card.first_mes),
            std::mem::take(&mut card.alternate_greetings),
        ))
    } else {
        None
    };
    // `card` dropped immediately here so resident RAM stays minimal even on cold build!
    Some(ParsedCardMiss {
        file_name,
        final_size,
        final_secs,
        final_nanos,
        summary,
        summary_json,
        healed_lore_entries: healed,
        greeting_pair,
    })
}

struct ParsedSessionMiss {
    file_name: String,
    final_size: u64,
    final_secs: i64,
    final_nanos: u32,
    summary: SessionSummary,
    summary_json: Option<String>,
}

fn summarize_cold_session_without_hydrating_turns(
    session: &mut TheaterSession,
    card_store: &CardStore,
    greeting_cache: &RwLock<HashMap<String, Option<CardGreetingPair>>>,
) -> SessionSummary {
    if session.story_nodes.is_empty() {
        session.active_leaf_id = None;
    } else if session.active_leaf_id.is_none() {
        session.active_leaf_id = session.story_nodes.last().map(|n| n.id.clone());
    }

    let (turn_count, opening_stage_turn) = cold_session_turn_count_and_opening(session);

    let resolved_greeting = if session.greeting_index.is_some() {
        session.greeting_index
    } else if card_store
        .summary(&session.card_id)
        .is_some_and(|cs| cs.alternate_greeting_count > 0)
    {
        let cached_lookup = greeting_cache
            .read()
            .ok()
            .and_then(|map| {
                map.get(&session.card_id).map(|opt| {
                    opt.as_ref().and_then(|(fm, alts)| {
                        infer_greeting_index_from_turn(opening_stage_turn, fm, alts)
                    })
                })
            });
        match cached_lookup {
            Some(result) => result,
            None => {
                let loaded = card_store
                    .read_transient(&session.card_id)
                    .map(|c| (c.first_mes, c.alternate_greetings));
                let result = loaded.as_ref().and_then(|(fm, alts)| {
                    infer_greeting_index_from_turn(opening_stage_turn, fm, alts)
                });
                if let Ok(mut guard) = greeting_cache.write() {
                    guard.entry(session.card_id.clone()).or_insert(loaded);
                }
                result
            }
        }
    } else {
        None
    };

    let preview = opening_stage_turn.and_then(extract_opening_preview_from_turn);
    SessionSummary::from_session_with_turn_count(session, resolved_greeting, preview, turn_count)
}

fn process_session_miss(
    path: &Path,
    file_name: String,
    size: u64,
    mtime_secs: i64,
    mtime_nanos: u32,
    card_store: &CardStore,
    greeting_cache: &RwLock<HashMap<String, Option<CardGreetingPair>>>,
) -> Option<ParsedSessionMiss> {
    let bytes = std::fs::read(path).ok()?;
    let mut session = serde_json::from_slice::<TheaterSession>(&bytes).ok()?;
    let needs_tree_migration = session.story_nodes.is_empty() && !session.turns.is_empty();
    let (final_size, final_secs, final_nanos) = if needs_tree_migration {
        session.ensure_story_tree();
        let disk_view = TheaterSessionDiskRef::from_session(&session);
        if write_atomic_compact_json(path, &disk_view).is_ok() {
            file_stat_signature(path).unwrap_or((size, mtime_secs, mtime_nanos))
        } else {
            (size, mtime_secs, mtime_nanos)
        }
    } else {
        (size, mtime_secs, mtime_nanos)
    };

    let summary =
        summarize_cold_session_without_hydrating_turns(&mut session, card_store, greeting_cache);
    let summary_json = serde_json::to_string(&summary).ok();
    // `session` dropped immediately!
    Some(ParsedSessionMiss {
        file_name,
        final_size,
        final_secs,
        final_nanos,
        summary,
        summary_json,
    })
}

/// Reconciles `Data/Theater/cards/*.json` and `Data/Theater/sessions/*.json` against
/// `Data/Theater/theater_index.db`. Unchanged files matching `(file_size, mtime_secs, mtime_nanos)`
/// are loaded purely from the SQLite summary cache with zero JSON parsing of full cards/sessions.
pub(super) fn reconcile_split_stores(
    theater_dir: &Path,
    card_order_hint: &[String],
    session_order_hint: &[String],
) -> ReconciledCatalogStores {
    let cards_dir = theater_dir.join(CATALOG_CARDS_DIR);
    let sessions_dir = theater_dir.join(CATALOG_SESSIONS_DIR);

    let mut db_conn = open_index_db(theater_dir);

    // 1. Reconcile cards/*.json
    let existing_card_rows: HashMap<String, CachedIndexRow> = db_conn
        .as_ref()
        .and_then(|(conn, _)| load_index_rows(conn, "card_index").ok())
        .unwrap_or_default();

    let mut cards_by_id: HashMap<String, (String, CardSummary)> = HashMap::new();
    let mut seen_card_files: HashSet<String> = HashSet::new();
    let mut card_upserts: Vec<(String, String, u64, i64, u32, String)> = Vec::new();
    let mut healed_card_ids: Vec<String> = Vec::new();
    let mut healed_lore_entries = 0usize;
    let mut card_greetings_seed: HashMap<String, Option<CardGreetingPair>> = HashMap::new();
    let mut card_misses: Vec<(PathBuf, String, u64, i64, u32)> = Vec::new();

    if let Ok(entries) = std::fs::read_dir(&cards_dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            if path.extension().and_then(|e| e.to_str()) != Some("json") {
                continue;
            }
            let Some(file_name) = path
                .file_name()
                .and_then(|n| n.to_str())
                .map(ToOwned::to_owned)
            else {
                continue;
            };
            let Some((size, mtime_secs, mtime_nanos)) = file_stat_signature(&path) else {
                continue;
            };
            seen_card_files.insert(file_name.clone());

            if let Some(cached) = existing_card_rows.get(&file_name) {
                if cached.file_size == size
                    && cached.mtime_secs == mtime_secs
                    && cached.mtime_nanos == mtime_nanos
                {
                    if let Ok(summary) = serde_json::from_str::<CardSummary>(&cached.summary_json) {
                        cards_by_id.insert(summary.id.clone(), (file_name, summary));
                        continue;
                    }
                }
            }

            card_misses.push((path, file_name, size, mtime_secs, mtime_nanos));
        }
    }

    if !card_misses.is_empty() {
        // Largest-first LPT scheduling prevents multi-MB cards from trailing on a single worker.
        card_misses.sort_by(|a, b| b.2.cmp(&a.2));
        let workers = cold_index_worker_count(card_misses.len());
        let parsed_cards: Vec<ParsedCardMiss> = if workers <= 1 {
            card_misses
                .into_iter()
                .filter_map(|(path, fname, size, secs, nanos)| {
                    process_card_miss(&path, fname, size, secs, nanos)
                })
                .collect()
        } else {
            let next_idx = AtomicUsize::new(0);
            let misses_ref = &card_misses;
            std::thread::scope(|s| {
                let mut handles = Vec::with_capacity(workers);
                for _ in 0..workers {
                    handles.push(s.spawn(|| {
                        let mut local = Vec::new();
                        loop {
                            let idx = next_idx.fetch_add(1, Ordering::Relaxed);
                            if idx >= misses_ref.len() {
                                break;
                            }
                            let (ref path, ref fname, size, secs, nanos) = misses_ref[idx];
                            if let Some(parsed) =
                                process_card_miss(path, fname.clone(), size, secs, nanos)
                            {
                                local.push(parsed);
                            }
                        }
                        local
                    }));
                }
                let mut merged = Vec::with_capacity(misses_ref.len());
                for handle in handles {
                    if let Ok(mut batch) = handle.join() {
                        merged.append(&mut batch);
                    }
                }
                merged
            })
        };

        for parsed in parsed_cards {
            if parsed.healed_lore_entries > 0 {
                healed_lore_entries += parsed.healed_lore_entries;
                healed_card_ids.push(parsed.summary.id.clone());
            }
            if let Some(pair) = parsed.greeting_pair {
                card_greetings_seed.insert(parsed.summary.id.clone(), Some(pair));
            }
            if let Some(summary_json) = parsed.summary_json {
                card_upserts.push((
                    parsed.summary.id.clone(),
                    parsed.file_name.clone(),
                    parsed.final_size,
                    parsed.final_secs,
                    parsed.final_nanos,
                    summary_json,
                ));
            }
            cards_by_id.insert(parsed.summary.id.clone(), (parsed.file_name, parsed.summary));
        }
        healed_card_ids.sort();
    }

    let stale_card_ids: Vec<String> = existing_card_rows
        .iter()
        .filter(|(fname, row)| {
            !seen_card_files.contains(*fname) || !cards_by_id.contains_key(&row.id)
        })
        .map(|(_, row)| row.id.clone())
        .collect();

    let mut card_store = CardStore::new(cards_dir, MAX_HOT_CARDS);
    let mut card_files: HashMap<String, (String, u64)> = HashMap::with_capacity(cards_by_id.len());
    let mut ordered_card_ids = Vec::with_capacity(cards_by_id.len());

    for id in card_order_hint {
        if let Some((file_name, summary)) = cards_by_id.remove(id) {
            card_files.insert(id.clone(), (file_name.clone(), 0));
            card_store.insert_cold_indexed(id.clone(), file_name, summary);
            ordered_card_ids.push(id.clone());
        }
    }
    let mut extra_cards: Vec<(String, String, CardSummary)> = cards_by_id
        .into_iter()
        .map(|(id, (fname, sum))| (id, fname, sum))
        .collect();
    extra_cards.sort_by(|a, b| a.0.cmp(&b.0));
    for (id, file_name, summary) in extra_cards {
        card_files.insert(id.clone(), (file_name.clone(), 0));
        card_store.insert_cold_indexed(id.clone(), file_name, summary);
        ordered_card_ids.push(id);
    }
    card_store.set_order(ordered_card_ids);

    // 2. Reconcile sessions/*.json
    let existing_session_rows: HashMap<String, CachedIndexRow> = db_conn
        .as_ref()
        .and_then(|(conn, _)| load_index_rows(conn, "session_index").ok())
        .unwrap_or_default();

    let mut sessions_by_id: HashMap<String, (String, SessionSummary)> = HashMap::new();
    let mut seen_session_files: HashSet<String> = HashSet::new();
    let mut session_upserts: Vec<(String, String, u64, i64, u32, String)> = Vec::new();
    let mut session_misses: Vec<(PathBuf, String, u64, i64, u32)> = Vec::new();

    if let Ok(entries) = std::fs::read_dir(&sessions_dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            if path.extension().and_then(|e| e.to_str()) != Some("json") {
                continue;
            }
            let Some(file_name) = path
                .file_name()
                .and_then(|n| n.to_str())
                .map(ToOwned::to_owned)
            else {
                continue;
            };
            let Some((size, mtime_secs, mtime_nanos)) = file_stat_signature(&path) else {
                continue;
            };
            seen_session_files.insert(file_name.clone());

            if let Some(cached) = existing_session_rows.get(&file_name) {
                if cached.file_size == size
                    && cached.mtime_secs == mtime_secs
                    && cached.mtime_nanos == mtime_nanos
                {
                    if let Ok(summary) =
                        serde_json::from_str::<SessionSummary>(&cached.summary_json)
                    {
                        sessions_by_id.insert(summary.id.clone(), (file_name, summary));
                        continue;
                    }
                }
            }

            session_misses.push((path, file_name, size, mtime_secs, mtime_nanos));
        }
    }

    if !session_misses.is_empty() {
        session_misses.sort_by(|a, b| b.2.cmp(&a.2));
        let workers = cold_index_worker_count(session_misses.len());
        let greeting_cache = RwLock::new(card_greetings_seed);
        let parsed_sessions: Vec<ParsedSessionMiss> = if workers <= 1 {
            session_misses
                .into_iter()
                .filter_map(|(path, fname, size, secs, nanos)| {
                    process_session_miss(
                        &path,
                        fname,
                        size,
                        secs,
                        nanos,
                        &card_store,
                        &greeting_cache,
                    )
                })
                .collect()
        } else {
            let next_idx = AtomicUsize::new(0);
            let misses_ref = &session_misses;
            let card_store_ref = &card_store;
            let greeting_cache_ref = &greeting_cache;
            std::thread::scope(|s| {
                let mut handles = Vec::with_capacity(workers);
                for _ in 0..workers {
                    handles.push(s.spawn(|| {
                        let mut local = Vec::new();
                        loop {
                            let idx = next_idx.fetch_add(1, Ordering::Relaxed);
                            if idx >= misses_ref.len() {
                                break;
                            }
                            let (ref path, ref fname, size, secs, nanos) = misses_ref[idx];
                            if let Some(parsed) = process_session_miss(
                                path,
                                fname.clone(),
                                size,
                                secs,
                                nanos,
                                card_store_ref,
                                greeting_cache_ref,
                            ) {
                                local.push(parsed);
                            }
                        }
                        local
                    }));
                }
                let mut merged = Vec::with_capacity(misses_ref.len());
                for handle in handles {
                    if let Ok(mut batch) = handle.join() {
                        merged.append(&mut batch);
                    }
                }
                merged
            })
        };

        for parsed in parsed_sessions {
            if let Some(summary_json) = parsed.summary_json {
                session_upserts.push((
                    parsed.summary.id.clone(),
                    parsed.file_name.clone(),
                    parsed.final_size,
                    parsed.final_secs,
                    parsed.final_nanos,
                    summary_json,
                ));
            }
            sessions_by_id.insert(parsed.summary.id.clone(), (parsed.file_name, parsed.summary));
        }
    }

    let stale_session_ids: Vec<String> = existing_session_rows
        .iter()
        .filter(|(fname, row)| {
            !seen_session_files.contains(*fname) || !sessions_by_id.contains_key(&row.id)
        })
        .map(|(_, row)| row.id.clone())
        .collect();

    let mut session_store = SessionStore::new(sessions_dir, MAX_HOT_SESSIONS);
    let mut session_files: HashMap<String, (String, u64)> =
        HashMap::with_capacity(sessions_by_id.len());
    let mut ordered_session_ids = Vec::with_capacity(sessions_by_id.len());

    for id in session_order_hint {
        if let Some((file_name, summary)) = sessions_by_id.remove(id) {
            session_files.insert(id.clone(), (file_name.clone(), 0));
            session_store.insert_cold_indexed(id.clone(), file_name, summary);
            ordered_session_ids.push(id.clone());
        }
    }
    let mut extra_sessions: Vec<(String, String, SessionSummary)> = sessions_by_id
        .into_iter()
        .map(|(id, (fname, sum))| (id, fname, sum))
        .collect();
    extra_sessions.sort_by(|a, b| b.2.updated_at.cmp(&a.2.updated_at));
    for (id, file_name, summary) in extra_sessions {
        session_files.insert(id.clone(), (file_name.clone(), 0));
        session_store.insert_cold_indexed(id.clone(), file_name, summary);
        ordered_session_ids.push(id);
    }
    session_store.set_order(ordered_session_ids);

    // 2b. Hydrate durable pending CatGod invalidations from SQLite and prune any deleted session IDs.
    let loaded_pending_catgod: HashSet<String> = db_conn
        .as_ref()
        .and_then(|(conn, _)| load_pending_catgod_invalidations(conn).ok())
        .unwrap_or_default();
    let mut stale_pending_catgod: Vec<String> = Vec::new();
    for sid in loaded_pending_catgod {
        if session_store.contains_id(&sid) {
            session_store.pending_catgod_invalidations.insert(sid);
        } else {
            stale_pending_catgod.push(sid);
        }
    }

    // 3. Persist any index deltas in a single SQLite transaction (0 writes on warm unchanged boot).
    if let Some((ref mut conn, _)) = db_conn {
        if !card_upserts.is_empty()
            || !stale_card_ids.is_empty()
            || !session_upserts.is_empty()
            || !stale_session_ids.is_empty()
            || !stale_pending_catgod.is_empty()
        {
            if let Ok(tx) = conn.transaction() {
                if !stale_card_ids.is_empty() {
                    if let Ok(mut stmt) = tx.prepare_cached("DELETE FROM card_index WHERE id = ?1")
                    {
                        for id in &stale_card_ids {
                            let _ = stmt.execute(params![id]);
                        }
                    }
                }
                if !card_upserts.is_empty() {
                    if let Ok(mut stmt) = tx.prepare_cached(
                        "INSERT OR REPLACE INTO card_index (id, file_name, file_size, mtime_secs, mtime_nanos, summary_json)
                         VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                    ) {
                        for (id, fname, size, secs, nanos, summary_json) in &card_upserts {
                            let _ = stmt.execute(params![
                                id,
                                fname,
                                *size as i64,
                                secs,
                                *nanos as i64,
                                summary_json
                            ]);
                        }
                    }
                }
                if !stale_session_ids.is_empty() {
                    if let Ok(mut stmt) =
                        tx.prepare_cached("DELETE FROM session_index WHERE id = ?1")
                    {
                        for id in &stale_session_ids {
                            let _ = stmt.execute(params![id]);
                        }
                    }
                }
                if !session_upserts.is_empty() {
                    if let Ok(mut stmt) = tx.prepare_cached(
                        "INSERT OR REPLACE INTO session_index (id, file_name, file_size, mtime_secs, mtime_nanos, summary_json)
                         VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                    ) {
                        for (id, fname, size, secs, nanos, summary_json) in &session_upserts {
                            let _ = stmt.execute(params![
                                id,
                                fname,
                                *size as i64,
                                secs,
                                *nanos as i64,
                                summary_json
                            ]);
                        }
                    }
                }
                if !stale_pending_catgod.is_empty() {
                    if let Ok(mut stmt) = tx.prepare_cached(
                        "DELETE FROM pending_catgod_invalidations WHERE session_id = ?1",
                    ) {
                        for sid in &stale_pending_catgod {
                            let _ = stmt.execute(params![sid]);
                        }
                    }
                }
                let _ = tx.commit();
            }
        }
    }

    ReconciledCatalogStores {
        cards: card_store,
        sessions: session_store,
        card_files,
        session_files,
        healed_card_ids,
        healed_lore_entries,
    }
}

pub(super) struct IndexBatchUpdate {
    pub card_upserts: Vec<(String, String, CardSummary)>,
    pub card_deletes: Vec<String>,
    pub session_upserts: Vec<(String, String, SessionSummary)>,
    pub session_deletes: Vec<String>,
}

impl IndexBatchUpdate {
    pub(super) fn new() -> Self {
        Self {
            card_upserts: Vec::new(),
            card_deletes: Vec::new(),
            session_upserts: Vec::new(),
            session_deletes: Vec::new(),
        }
    }

    pub(super) fn is_empty(&self) -> bool {
        self.card_upserts.is_empty()
            && self.card_deletes.is_empty()
            && self.session_upserts.is_empty()
            && self.session_deletes.is_empty()
    }
}

pub(super) fn apply_index_batch(theater_dir: &Path, batch: &IndexBatchUpdate) {
    if batch.is_empty() {
        return;
    }
    let mut conn = match open_index_db(theater_dir) {
        Some((c, _)) => c,
        None => return,
    };
    let cards_dir = theater_dir.join(CATALOG_CARDS_DIR);
    let sessions_dir = theater_dir.join(CATALOG_SESSIONS_DIR);
    let Ok(tx) = conn.transaction() else {
        return;
    };
    if !batch.card_deletes.is_empty() {
        if let Ok(mut stmt) = tx.prepare_cached("DELETE FROM card_index WHERE id = ?1") {
            for id in &batch.card_deletes {
                let _ = stmt.execute(params![id]);
            }
        }
    }
    if !batch.card_upserts.is_empty() {
        if let Ok(mut stmt) = tx.prepare_cached(
            "INSERT OR REPLACE INTO card_index (id, file_name, file_size, mtime_secs, mtime_nanos, summary_json)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
        ) {
            for (id, file_name, summary) in &batch.card_upserts {
                let Some((size, secs, nanos)) = file_stat_signature(&cards_dir.join(file_name))
                else {
                    continue;
                };
                if let Ok(summary_json) = serde_json::to_string(summary) {
                    let _ = stmt.execute(params![
                        id,
                        file_name,
                        size as i64,
                        secs,
                        nanos as i64,
                        summary_json
                    ]);
                }
            }
        }
    }
    if !batch.session_deletes.is_empty() {
        if let (Ok(mut del_sess), Ok(mut del_pending)) = (
            tx.prepare_cached("DELETE FROM session_index WHERE id = ?1"),
            tx.prepare_cached("DELETE FROM pending_catgod_invalidations WHERE session_id = ?1"),
        ) {
            for id in &batch.session_deletes {
                let _ = del_sess.execute(params![id]);
                let _ = del_pending.execute(params![id]);
            }
        }
    }
    if !batch.session_upserts.is_empty() {
        if let (Ok(mut upsert_sess), Ok(mut del_pending)) = (
            tx.prepare_cached(
                "INSERT OR REPLACE INTO session_index (id, file_name, file_size, mtime_secs, mtime_nanos, summary_json)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            ),
            tx.prepare_cached("DELETE FROM pending_catgod_invalidations WHERE session_id = ?1"),
        ) {
            for (id, file_name, summary) in &batch.session_upserts {
                let Some((size, secs, nanos)) = file_stat_signature(&sessions_dir.join(file_name))
                else {
                    continue;
                };
                if let Ok(summary_json) = serde_json::to_string(summary) {
                    let _ = upsert_sess.execute(params![
                        id,
                        file_name,
                        size as i64,
                        secs,
                        nanos as i64,
                        summary_json
                    ]);
                }
                let _ = del_pending.execute(params![id]);
            }
        }
    }
    let _ = tx.commit();
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::runtime::theater::TheaterManager;

    fn make_test_card(id: &str, name: &str, body_kb: usize) -> CharacterCard {
        let pad = "异国旅店雨夜红茶长廊壁炉古籍".repeat((body_kb * 1024 / 42).max(1));
        CharacterCard {
            id: id.into(),
            name: name.into(),
            character_version: "1.0".into(),
            source_update_url: None,
            description: pad,
            personality: "温和".into(),
            scenario: "港口旅店".into(),
            first_mes: format!("你好，我是 {name}。"),
            mes_example: String::new(),
            system_prompt: String::new(),
            creator_notes: String::new(),
            post_history_instructions: String::new(),
            alternate_greetings: vec![format!("{name} 的第二开场白")],
            tags: vec!["测试".into()],
            visual_kind: CharacterVisualKind::CardAvatar,
            avatar_path: None,
            expression_sprites: BTreeMap::new(),
            voice_binding: None,
            memory_scope: MemoryScope::Isolated,
            lorebook: Vec::new(),
            linked_worldbooks: Vec::new(),
            regex_scripts: Vec::new(),
            tavern_helper_scripts: Vec::new(),
            ruby_analyzer_config: None,
            ..Default::default()
        }
    }

    #[test]
    fn lru_hot_cache_bounds_cards_and_sessions_and_pins_dirty_entries() {
        let root = std::env::temp_dir().join(format!(
            "elaina_lru_pin_test_{}_{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let mgr = TheaterManager::new(&root);

        // Persist 20 cards and 12 sessions (> MAX_HOT_CARDS=12 and > MAX_HOT_SESSIONS=8).
        for i in 0..20 {
            let card = make_test_card(&format!("card_lru_{i:02}"), &format!("角色{i:02}"), 4);
            mgr.save_authored_card(card, None).unwrap();
        }
        let mut session_ids = Vec::new();
        for i in 0..12 {
            let sess = mgr
                .create_session(&format!("card_lru_{i:02}"), Some(&format!("篇章{i:02}")), None)
                .unwrap();
            session_ids.push(sess.id);
        }

        // Fresh manager on warm index: 0 hot cards, 0 hot sessions!
        let mgr2 = TheaterManager::new(&root);
        let warm_stats = mgr2.cache_stats();
        assert!(warm_stats.index_db_exists, "theater_index.db must exist");
        assert_eq!(warm_stats.indexed_cards, 21); // 20 + builtin elaina
        assert_eq!(warm_stats.indexed_sessions, 12);
        assert_eq!(warm_stats.hot_cards, 0);
        assert_eq!(warm_stats.hot_sessions, 0);

        // Mutate card_lru_00 in memory (dirty, NOT saved yet!) and then load all 20 other cards.
        {
            let mut cat = mgr2.lock_catalog();
            cat.cards.get_mut("card_lru_00").unwrap().name = "未落盘修改角色".into();
            for i in 1..20 {
                let _ = cat.cards.get(&format!("card_lru_{i:02}")).unwrap();
            }
            // Dirty card_lru_00 MUST remain pinned and NEVER be evicted!
            assert!(
                cat.cards.is_hot("card_lru_00"),
                "dirty card must be pinned and never evicted"
            );
            assert_eq!(
                cat.cards.get_hot("card_lru_00").unwrap().name,
                "未落盘修改角色"
            );
            assert_eq!(
                cat.cards.hot_len(),
                MAX_HOT_CARDS,
                "clean LRU cards must still be bounded to MAX_HOT_CARDS"
            );
        }

        // Access all 12 sessions via public API and verify hot sessions stay <= MAX_HOT_SESSIONS.
        for sid in &session_ids {
            let _ = mgr2.get_session_payload(sid).unwrap();
        }
        let after_stats = mgr2.cache_stats();
        assert!(
            after_stats.hot_sessions <= MAX_HOT_SESSIONS,
            "hot sessions {} must stay <= {}",
            after_stats.hot_sessions,
            MAX_HOT_SESSIONS
        );

        drop(mgr2);
        drop(mgr);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn corrupt_sqlite_index_recovers_and_external_json_edit_invalidates_summary() {
        let root = std::env::temp_dir().join(format!(
            "elaina_index_recovery_test_{}_{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let mgr = TheaterManager::new(&root);
        let card = make_test_card("card_recover_01", "初版名称", 2);
        mgr.save_authored_card(card, None).unwrap();
        drop(mgr);

        let theater_dir = root.join("Data").join("Theater");
        let db_path = theater_dir.join(THEATER_INDEX_DB_FILE);
        assert!(db_path.is_file());

        // 1. Corrupt theater_index.db with garbage bytes -> fresh manager must rebuild cleanly.
        std::fs::write(&db_path, b"not a valid sqlite database!!").unwrap();
        let mgr2 = TheaterManager::new(&root);
        let snap2 = mgr2.snapshot_with_options(true, None).unwrap();
        let cards2 = snap2["cards"].as_array().unwrap();
        let found2 = cards2
            .iter()
            .find(|c| c["id"] == "card_recover_01")
            .expect("card recovered after corrupt index");
        assert_eq!(found2["name"], "初版名称");
        assert_eq!(mgr2.cache_stats().hot_cards, 0);
        drop(mgr2);

        // 2. Externally edit the JSON file on disk (different size) -> fresh manager must re-index it.
        let card_path = theater_dir
            .join(CATALOG_CARDS_DIR)
            .join("card_recover_01.json");
        let mut on_disk: CharacterCard =
            serde_json::from_slice(&std::fs::read(&card_path).unwrap()).unwrap();
        on_disk.name = "外部手动修改后的新名称".into();
        std::fs::write(&card_path, serde_json::to_vec(&on_disk).unwrap()).unwrap();

        let mgr3 = TheaterManager::new(&root);
        let snap3 = mgr3.snapshot_with_options(true, None).unwrap();
        let found3 = snap3["cards"]
            .as_array()
            .unwrap()
            .iter()
            .find(|c| c["id"] == "card_recover_01")
            .expect("externally edited card present");
        assert_eq!(found3["name"], "外部手动修改后的新名称");
        assert_eq!(mgr3.cache_stats().hot_cards, 0);
        drop(mgr3);

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn open_index_db_enables_wal_and_busy_timeout_and_preserves_db_on_busy() {
        let root = std::env::temp_dir().join(format!(
            "elaina_index_wal_busy_test_{}_{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let theater_dir = root.join("Data").join("Theater");
        std::fs::create_dir_all(&theater_dir).unwrap();

        // 1. open_index_db must configure WAL mode and 5000ms busy_timeout.
        let (conn, _) = open_index_db(&theater_dir).expect("open_index_db should succeed");
        let journal_mode: String = conn
            .query_row("PRAGMA journal_mode;", [], |row| row.get(0))
            .unwrap();
        let busy_timeout: i64 = conn
            .query_row("PRAGMA busy_timeout;", [], |row| row.get(0))
            .unwrap();
        assert_eq!(journal_mode.to_ascii_lowercase(), "wal");
        assert_eq!(busy_timeout, 5000);
        conn.execute(
            "INSERT INTO pending_catgod_invalidations (session_id) VALUES (?1)",
            params!["sess_busy_keep"],
        )
        .unwrap();
        drop(conn);

        // 2. Verify corruption classification helper distinguishes busy/locked vs corrupt.
        assert!(is_sqlite_corruption_error(&rusqlite::Error::SqliteFailure(
            rusqlite::ffi::Error::new(rusqlite::ffi::SQLITE_CORRUPT),
            None,
        )));
        assert!(is_sqlite_corruption_error(&rusqlite::Error::SqliteFailure(
            rusqlite::ffi::Error::new(rusqlite::ffi::SQLITE_NOTADB),
            None,
        )));
        assert!(!is_sqlite_corruption_error(&rusqlite::Error::SqliteFailure(
            rusqlite::ffi::Error::new(rusqlite::ffi::SQLITE_BUSY),
            None,
        )));
        assert!(!is_sqlite_corruption_error(&rusqlite::Error::SqliteFailure(
            rusqlite::ffi::Error::new(rusqlite::ffi::SQLITE_LOCKED),
            None,
        )));

        // 3. Hold an exclusive lock on theater_index.db and verify open_index_db_with_busy_timeout
        // fails gracefully WITHOUT deleting theater_index.db or wiping pending invalidations.
        let db_path = theater_dir.join(THEATER_INDEX_DB_FILE);
        assert!(db_path.is_file());
        let locker = Connection::open(&db_path).unwrap();
        locker
            .execute_batch(
                "PRAGMA locking_mode = EXCLUSIVE;
                 BEGIN EXCLUSIVE;
                 INSERT OR IGNORE INTO pending_catgod_invalidations (session_id) VALUES ('sess_locker');",
            )
            .unwrap();

        assert!(
            open_index_db_with_busy_timeout(&theater_dir, 20).is_none(),
            "concurrent open under exclusive lock should return None on SQLITE_BUSY"
        );
        assert!(
            db_path.is_file(),
            "SQLITE_BUSY must NEVER delete theater_index.db"
        );

        locker.execute_batch("COMMIT;").unwrap();
        drop(locker);

        // Reopen after lock release and confirm original rows are completely intact.
        let (reopened, _) = open_index_db(&theater_dir).expect("reopen after lock release");
        let pending = load_pending_catgod_invalidations(&reopened).unwrap();
        assert!(
            pending.contains("sess_busy_keep"),
            "existing pending_catgod_invalidations row must survive SQLITE_BUSY"
        );
        drop(reopened);

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn cold_session_summary_without_hydrating_turns_matches_ensure_story_tree() {
        use crate::domain::stage::{StageBeat, StageSurface, STAGE_BEAT_SCHEMA_ID};
        use crate::runtime::theater::{
            TheaterCompactionSettings, TheaterDrawingConfig, TheaterMemoryTableUpdateMode,
            TheaterStoryNode,
        };

        let card = CharacterCard {
            id: "card_cold_parity".into(),
            name: "Parity".into(),
            first_mes: "这是第一段开场白，描写雨夜的旅店大厅与炉火。".into(),
            alternate_greetings: vec![
                "这是第二段开场白，描写晨雾中的港镇码头与钟声。".into(),
            ],
            ..Default::default()
        };
        let mut card_store = CardStore::new(PathBuf::new(), MAX_HOT_CARDS);
        card_store.insert_cold_indexed(
            card.id.clone(),
            "card_cold_parity.json".into(),
            CardSummary::from_card(&card),
        );

        let mut greeting_seed = HashMap::new();
        greeting_seed.insert(
            card.id.clone(),
            Some((card.first_mes.clone(), card.alternate_greetings.clone())),
        );
        let greeting_cache = RwLock::new(greeting_seed);

        let make_beat = |seq: u64, text: &str| StageBeat {
            schema_id: STAGE_BEAT_SCHEMA_ID.into(),
            sequence: seq,
            surface: StageSurface::Theater,
            speaker_id: "elaina".into(),
            display_text: text.into(),
            speech_text: String::new(),
            speech_language: "zh".into(),
            emotion: "calm".into(),
            motion: "none".into(),
            posture: None,
            pause_after_ms: 0,
            presence_level: Default::default(),
            camera: None,
            scene_directive: None,
            final_beat: true,
        };

        let root_node = TheaterStoryNode {
            id: "node_0".into(),
            parent_id: None,
            user_input: None,
            user_attachments: Vec::new(),
            stage_turn: TheaterTurn {
                id: "node_0".into(),
                role: "stage".into(),
                user_input: None,
                user_attachments: Vec::new(),
                beats: vec![make_beat(
                    1,
                    "<think>internal</think>这是第二段开场白，描写晨雾中的港镇码头与钟声。",
                )],
                suggested_actions: Vec::new(),
                background_path: None,
                cg_path: None,
                cg_prompt: None,
                inline_illustrations: Vec::new(),
                thinking_text: None,
                metrics: None,
                stat_data: Some(json!({ "hp": 99 })),
                raw_output: Some("这是第二段开场白，描写晨雾中的港镇码头与钟声。".into()),
                extra: serde_json::Map::new(),
                created_at: "2026-12-26T00:00:00Z".into(),
            },
            stat_data: None,
            memory_tables: None,
            variables: None,
            lorebook_state: None,
            chat_metadata: None,
            extra: serde_json::Map::new(),
            content_revision: 0,
            created_at: "2026-12-26T00:00:00Z".into(),
        };

        let child_node = TheaterStoryNode {
            id: "node_1".into(),
            parent_id: Some("node_0".into()),
            user_input: Some("走向码头".into()),
            user_attachments: Vec::new(),
            stage_turn: TheaterTurn {
                id: "node_1".into(),
                role: "stage".into(),
                user_input: None,
                user_attachments: Vec::new(),
                beats: vec![make_beat(2, "海风吹过木栈道。")],
                suggested_actions: Vec::new(),
                background_path: None,
                cg_path: None,
                cg_prompt: None,
                inline_illustrations: Vec::new(),
                thinking_text: None,
                metrics: None,
                stat_data: None,
                raw_output: Some("海风吹过木栈道。".into()),
                extra: serde_json::Map::new(),
                created_at: "2026-12-26T00:01:00Z".into(),
            },
            stat_data: Some(json!({ "hp": 95 })),
            memory_tables: None,
            variables: None,
            lorebook_state: None,
            chat_metadata: None,
            extra: serde_json::Map::new(),
            content_revision: 0,
            created_at: "2026-12-26T00:01:00Z".into(),
        };

        // Branch sibling not on active path to verify turn_count walks active path only.
        let side_branch = TheaterStoryNode {
            id: "node_side".into(),
            parent_id: Some("node_0".into()),
            user_input: Some("留在旅店".into()),
            ..child_node.clone()
        };

        let disk_session = TheaterSession {
            id: "sess_cold_parity".into(),
            title: "Cold Parity".into(),
            card_id: card.id.clone(),
            greeting_index: None,
            memory_scope: MemoryScope::Isolated,
            flowback_opt_in: false,
            current_scene_tag: None,
            current_lighting: None,
            current_bgm_mood: None,
            current_background_path: None,
            turns: Vec::new(), // Omitted on disk!
            story_nodes: vec![root_node, side_branch, child_node],
            active_leaf_id: None, // Also verify active_leaf_id fallback matches ensure_story_tree!
            preset_id: None,
            persona_id: None,
            user_name_override: None,
            author_note: String::new(),
            author_note_depth: 4,
            author_note_role: Default::default(),
            scene_constraints: Vec::new(),
            story_summary: String::new(),
            branch_summaries: BTreeMap::new(),
            chronicles: Vec::new(),
            memory_tables: Vec::new(),
            memory_table_enabled: false,
            memory_table_auto_extract: true,
            memory_table_update_mode: TheaterMemoryTableUpdateMode::Sidecar,
            compaction: TheaterCompactionSettings::default(),
            stream_output: true,
            drawing: TheaterDrawingConfig::default(),
            provider_override: None,
            model_override: None,
            worldbook_ids: Vec::new(),
            variables: BTreeMap::new(),
            chat_metadata: serde_json::Map::new(),
            hidden_turn_ids: Vec::new(),
            history_window_anchor_node_id: None,
            branch_history_window_anchors: BTreeMap::new(),
            persona_analyzer_enabled: false,
            persona_analyzer_config: None,
            branch_persona_dossiers: BTreeMap::new(),
            mind_journal: None,
            resource_ledger: None,
            universal_status_config: None,
            branch_universal_states: BTreeMap::new(),
            world_inference_enabled: false,
            play_mode: Default::default(),
            budget_tier: Default::default(),
            guest_card_ids: Vec::new(),
            speaker_voice_map: BTreeMap::new(),
            prompt_injections: Vec::new(),
            last_prompt_trace: None,
            updated_at: "2026-12-26T00:01:00Z".into(),
        };

        // Fast zero-hydration cold summary path:
        let mut fast_session = disk_session.clone();
        let fast_summary = summarize_cold_session_without_hydrating_turns(
            &mut fast_session,
            &card_store,
            &greeting_cache,
        );
        assert!(
            fast_session.turns.is_empty(),
            "cold summary path must NOT hydrate session.turns"
        );

        // Reference ensure_story_tree() path:
        let mut ref_session = disk_session;
        ref_session.ensure_story_tree();
        let ref_greeting = infer_session_greeting_index(&ref_session, Some(&card));
        let ref_preview = extract_session_opening_preview(&ref_session);
        let ref_summary = SessionSummary::from_session(&ref_session, ref_greeting, ref_preview);

        assert_eq!(fast_summary.turn_count, 3);
        assert_eq!(fast_summary.greeting_index, Some(1));
        assert_eq!(
            serde_json::to_value(&fast_summary).unwrap(),
            serde_json::to_value(&ref_summary).unwrap(),
            "cold summary must match ensure_story_tree summary on every field"
        );
    }
}
