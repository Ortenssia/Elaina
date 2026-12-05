//! Pure domain contracts shared by Surface A (Desktop Companion) and
//! Surface B (Multimodal Visual Novel RP Theater).

pub mod beat;
pub mod character;
pub mod lorebook;
pub mod memory_firewall;
pub mod scene_cache;

pub use beat::{
    CameraCue, PresenceLevel, SceneDirective, StageBeat, StageSurface, STAGE_BEAT_SCHEMA_ID,
};
pub use character::{
    CharacterCard, CharacterVisualKind, LorebookEntry, MemoryScope, VoiceBinding,
};
pub use lorebook::{
    match_lorebook_entries, match_lorebook_entries_with_turns, LorebookBudget, LorebookMatch,
};
pub use memory_firewall::{
    can_flow_back_to_companion, can_read_companion_memory, resolve_memory_write_target,
    MemoryWriteTarget,
};
pub use scene_cache::{SceneCacheEntry, SceneCacheKey, SceneCacheManifest, SceneVisualKind};
