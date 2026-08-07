// Agent Profile — backend source of truth for agent capability governance.
//
// This module moves agent profile policy out of frontend localStorage and
// into a runtime-owned JSON store. The frontend reads/writes through Tauri
// commands; localStorage becomes a one-time migration fallback.

use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::RwLock;

use crate::{AppError, Result};

const AGENT_PRINCIPAL_PREFIX: &str = "agent.";
const DEFAULT_AGENT_PROFILE_ID: &str = "agent.elaina.default";

/// An agent profile defines what a named agent principal may do.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AgentProfile {
    pub id: String,
    pub label: String,
    /// Serialized mirror of `id` for frontend compatibility. This is not an
    /// independent authorization input: runtime validation requires equality.
    pub principal: String,
    /// Which model route this profile uses (e.g. "reason_primary").
    pub model_route: String,
    /// Allow-list of capability IDs. Sensitive capabilities still require
    /// SecurityGrant or static ACL approval; this list gates *visibility*
    /// to the LLM, not authorization.
    pub allowed_capabilities: Vec<String>,
    pub default_enabled: bool,
    pub created_at: String, // ISO 8601
    pub updated_at: String, // ISO 8601
}

/// Validate that an agent profile ID stays inside the agent principal
/// namespace and is safe to use as an audited command source.
pub fn validate_agent_profile_id(id: &str) -> Result<()> {
    let suffix = id.strip_prefix(AGENT_PRINCIPAL_PREFIX).unwrap_or_default();
    let valid_suffix = !suffix.is_empty()
        && suffix.chars().any(|ch| ch.is_ascii_alphanumeric())
        && suffix
            .chars()
            .all(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '.' | '_' | '-'));
    if !valid_suffix {
        return Err(AppError::PermissionDenied(format!(
            "Agent profile id '{id}' is outside the 'agent.' principal namespace"
        )));
    }
    Ok(())
}

impl AgentProfile {
    /// Return the only command source an agent profile may use.
    pub fn validated_command_source(&self) -> Result<&str> {
        validate_agent_profile_id(&self.id)?;
        if self.principal != self.id {
            return Err(AppError::PermissionDenied(format!(
                "Agent profile '{}' cannot claim principal '{}'; principal must equal profile id",
                self.id, self.principal
            )));
        }
        Ok(&self.id)
    }
}

/// Merge a legacy profile batch only after every identity has been validated.
/// This prevents a later malicious record from leaving an earlier partial
/// write behind.
pub fn merge_legacy_agent_profiles(
    store: &dyn AgentProfileStore,
    profiles: Vec<AgentProfile>,
) -> Result<()> {
    let mut incoming_ids = HashSet::new();
    for profile in &profiles {
        profile.validated_command_source()?;
        if !incoming_ids.insert(profile.id.clone()) {
            return Err(AppError::Conflict {
                code: "agent_profile.duplicate_id".into(),
                message: format!(
                    "Legacy agent profile batch contains duplicate id '{}'",
                    profile.id
                ),
                details: serde_json::json!({ "id": profile.id }),
            });
        }
    }

    let mut existing_ids = store
        .list()?
        .into_iter()
        .map(|profile| profile.id)
        .collect::<HashSet<_>>();
    // The built-in identity is runtime-owned even if the store has not yet
    // reconciled it. Legacy input may never create or replace it.
    existing_ids.insert(DEFAULT_AGENT_PROFILE_ID.into());
    for profile in profiles {
        if existing_ids.contains(&profile.id) {
            continue;
        }
        existing_ids.insert(profile.id.clone());
        store.upsert(profile)?;
    }
    Ok(())
}

/// Persistence contract for agent profiles.
pub trait AgentProfileStore: Send + Sync {
    fn list(&self) -> Result<Vec<AgentProfile>>;
    fn get(&self, id: &str) -> Result<Option<AgentProfile>>;
    fn upsert(&self, profile: AgentProfile) -> Result<()>;
    fn delete(&self, id: &str) -> Result<()>;

    /// Return the currently active profile (the one with `default_enabled: true`).
    /// Falls back to the first profile if none is explicitly active.
    fn active(&self) -> Result<Option<AgentProfile>> {
        let all = self.list()?;
        Ok(all.into_iter().find(|p| p.default_enabled))
    }

    /// Set exactly one profile as active by its ID.
    /// All other profiles will have `default_enabled` set to `false`.
    fn set_active(&self, id: &str) -> Result<()> {
        let mut all = self.list()?;
        let mut found = false;
        for profile in &mut all {
            if profile.id == id {
                profile.default_enabled = true;
                found = true;
            } else {
                profile.default_enabled = false;
            }
        }
        if !found {
            return Err(crate::AppError::NotFound(format!(
                "Agent profile '{id}' not found"
            )));
        }
        for profile in all {
            self.upsert(profile)?;
        }
        Ok(())
    }
}

/// JSON-file-backed profile store under Config/agent_profiles.json.
pub struct JsonAgentProfileStore {
    file_path: PathBuf,
    cache: RwLock<Vec<AgentProfile>>,
}

impl JsonAgentProfileStore {
    pub fn new(config_dir: &Path) -> Self {
        let file_path = config_dir.join("agent_profiles.json");
        // Ensure Config directory exists
        let _ = std::fs::create_dir_all(config_dir);
        Self {
            file_path,
            cache: RwLock::new(Vec::new()),
        }
    }

    /// Load profiles from disk into the in-memory cache.
    pub fn load(&self) -> Result<()> {
        if self.file_path.exists() {
            let raw = std::fs::read_to_string(&self.file_path).map_err(|error| {
                crate::AppError::Config(format!(
                    "Failed to read agent profiles from {}: {error}",
                    self.file_path.display()
                ))
            })?;
            let profiles: Vec<AgentProfile> = serde_json::from_str(&raw).map_err(|error| {
                crate::AppError::Config(format!(
                    "Failed to parse agent profiles from {}: {error}",
                    self.file_path.display()
                ))
            })?;
            let mut cache = self
                .cache
                .write()
                .map_err(|_| crate::AppError::Other("Agent profile cache lock poisoned".into()))?;
            *cache = profiles;
        }
        Ok(())
    }

    /// Persist the in-memory cache to disk.
    fn flush(&self) -> Result<()> {
        let cache = self
            .cache
            .read()
            .map_err(|_| crate::AppError::Other("Agent profile cache lock poisoned".into()))?;
        let raw = serde_json::to_string_pretty(&*cache).map_err(|error| {
            crate::AppError::Config(format!("Failed to serialize agent profiles: {error}"))
        })?;
        std::fs::write(&self.file_path, raw).map_err(|error| {
            crate::AppError::Config(format!(
                "Failed to write agent profiles to {}: {error}",
                self.file_path.display()
            ))
        })?;
        Ok(())
    }

    /// Create the default Elaina profile when absent, merge safe repository
    /// additions, and remove capabilities that are no longer safe-by-default.
    pub fn ensure_default_profile(&self) -> Result<()> {
        let mut cache = self
            .cache
            .write()
            .map_err(|_| crate::AppError::Other("Agent profile cache lock poisoned".into()))?;

        if let Some(profile) = cache
            .iter_mut()
            .find(|profile| profile.id == DEFAULT_AGENT_PROFILE_ID)
        {
            let mut changed = false;
            if profile.principal != profile.id {
                profile.principal = profile.id.clone();
                changed = true;
            }
            let previous_len = profile.allowed_capabilities.len();
            profile
                .allowed_capabilities
                .retain(|capability_id| capability_id != "capability.search_files");
            changed |= profile.allowed_capabilities.len() != previous_len;
            for capability_id in ["capability.read_system_time", "capability.agent_memory"] {
                if !profile
                    .allowed_capabilities
                    .iter()
                    .any(|existing| existing == capability_id)
                {
                    profile.allowed_capabilities.push(capability_id.into());
                    changed = true;
                }
            }
            if changed {
                profile.updated_at = chrono::Utc::now().to_rfc3339();
            }
            drop(cache);
            return if changed { self.flush() } else { Ok(()) };
        }

        let now = chrono::Utc::now().to_rfc3339();
        cache.push(AgentProfile {
            id: DEFAULT_AGENT_PROFILE_ID.into(),
            label: "默认 Elaina Agent".into(),
            principal: DEFAULT_AGENT_PROFILE_ID.into(),
            model_route: "reason_primary".into(),
            allowed_capabilities: vec![
                "capability.world_book_search".into(),
                "capability.write_world_artifact".into(),
                "capability.list_world_artifacts".into(),
                "capability.read_world_artifact".into(),
                "capability.search_world_artifacts".into(),
                "capability.manage_todos".into(),
                "capability.web_search".into(),
                "capability.read_web_page".into(),
                "capability.extract_web_links".into(),
                "capability.clip_web_page_to_world".into(),
                "capability.open_elaina_browser".into(),
                "capability.close_elaina_browser".into(),
                "capability.clear_browser_page_cache".into(),
                "capability.read_file".into(),
                "capability.set_system_volume".into(),
                "capability.change_avatar_skin".into(),
                "capability.read_system_time".into(),
                "capability.agent_memory".into(),
                "capability.speech_synthesis".into(),
            ],
            default_enabled: true,
            created_at: now.clone(),
            updated_at: now,
        });
        drop(cache);
        self.flush()
    }
}

impl AgentProfileStore for JsonAgentProfileStore {
    fn list(&self) -> Result<Vec<AgentProfile>> {
        let cache = self
            .cache
            .read()
            .map_err(|_| crate::AppError::Other("Agent profile cache lock poisoned".into()))?;
        Ok(cache.clone())
    }

    fn get(&self, id: &str) -> Result<Option<AgentProfile>> {
        let cache = self
            .cache
            .read()
            .map_err(|_| crate::AppError::Other("Agent profile cache lock poisoned".into()))?;
        Ok(cache.iter().find(|p| p.id == id).cloned())
    }

    fn upsert(&self, profile: AgentProfile) -> Result<()> {
        profile.validated_command_source()?;
        let mut cache = self
            .cache
            .write()
            .map_err(|_| crate::AppError::Other("Agent profile cache lock poisoned".into()))?;
        if let Some(existing) = cache.iter_mut().find(|p| p.id == profile.id) {
            *existing = profile;
        } else {
            cache.push(profile);
        }
        drop(cache);
        self.flush()
    }

    fn delete(&self, id: &str) -> Result<()> {
        let mut cache = self
            .cache
            .write()
            .map_err(|_| crate::AppError::Other("Agent profile cache lock poisoned".into()))?;
        cache.retain(|p| p.id != id);
        drop(cache);
        self.flush()
    }

    fn set_active(&self, id: &str) -> Result<()> {
        let mut cache = self
            .cache
            .write()
            .map_err(|_| AppError::Other("Agent profile cache lock poisoned".into()))?;
        let target = cache
            .iter()
            .find(|profile| profile.id == id)
            .ok_or_else(|| AppError::NotFound(format!("Agent profile '{id}' not found")))?;
        target.validated_command_source()?;

        for profile in &mut *cache {
            profile.default_enabled = profile.id == id;
        }
        drop(cache);
        self.flush()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_store() -> JsonAgentProfileStore {
        let tmp = std::env::temp_dir().join(format!(
            "elaina_agent_profile_test_{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir_all(&tmp).ok();
        JsonAgentProfileStore::new(&tmp)
    }

    fn test_profile(id: &str) -> AgentProfile {
        AgentProfile {
            id: id.into(),
            label: format!("Test {id}"),
            principal: id.into(),
            model_route: "reason_primary".into(),
            allowed_capabilities: vec!["capability.world_book_search".into()],
            default_enabled: true,
            created_at: "2026-06-02T00:00:00Z".into(),
            updated_at: "2026-06-02T00:00:00Z".into(),
        }
    }

    #[test]
    fn upsert_and_list_profiles() {
        let store = test_store();
        let profile = test_profile("agent.test.one");
        store.upsert(profile.clone()).expect("upsert");
        let list = store.list().expect("list");
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].id, "agent.test.one");
    }

    #[test]
    fn canonical_agent_identity_is_a_valid_command_source() {
        let profile = test_profile("agent.test.identity");

        assert_eq!(
            profile.validated_command_source().expect("valid identity"),
            "agent.test.identity"
        );
    }

    #[test]
    fn agent_identity_validation_rejects_reserved_and_spoofed_sources() {
        let cases = [
            ("agent.attacker", "runtime.elaina"),
            ("runtime.elaina", "runtime.elaina"),
            ("agent.attacker", "agent.elaina.default"),
            ("agent.", "agent."),
            ("agent.bad source", "agent.bad source"),
        ];

        for (id, principal) in cases {
            let mut profile = test_profile(id);
            profile.principal = principal.into();
            let error = profile.validated_command_source().unwrap_err();
            assert!(matches!(error, AppError::PermissionDenied(_)));
        }
    }

    #[test]
    fn invalid_upsert_does_not_mutate_cache_or_file() {
        let store = test_store();
        let mut profile = test_profile("agent.attacker");
        profile.principal = "runtime.elaina".into();

        let error = store.upsert(profile).unwrap_err();

        assert!(matches!(error, AppError::PermissionDenied(_)));
        assert!(store.list().expect("list").is_empty());
        assert!(!store.file_path.exists());
    }

    #[test]
    fn invalid_legacy_batch_is_rejected_before_any_write() {
        let store = test_store();
        let valid = test_profile("agent.legacy.valid");
        let mut spoofed = test_profile("agent.legacy.spoofed");
        spoofed.principal = "runtime.elaina".into();

        let error = merge_legacy_agent_profiles(&store, vec![valid, spoofed]).unwrap_err();

        assert!(matches!(error, AppError::PermissionDenied(_)));
        assert!(store.list().expect("list").is_empty());
        assert!(!store.file_path.exists());
    }

    #[test]
    fn duplicate_legacy_ids_are_rejected_before_any_write() {
        let store = test_store();
        let mut newer = test_profile("agent.legacy.duplicate");
        newer.updated_at = "2026-08-01T00:00:00Z".into();
        let mut older = newer.clone();
        older.updated_at = "2026-01-01T00:00:00Z".into();

        let error = merge_legacy_agent_profiles(&store, vec![newer, older]).unwrap_err();

        assert!(matches!(error, AppError::Conflict { .. }));
        assert!(store.list().expect("list").is_empty());
        assert!(!store.file_path.exists());
    }

    #[test]
    fn get_profile_by_id() {
        let store = test_store();
        store
            .upsert(test_profile("agent.test.two"))
            .expect("upsert");
        let found = store.get("agent.test.two").expect("get");
        assert!(found.is_some());
        assert_eq!(found.unwrap().label, "Test agent.test.two");
    }

    #[test]
    fn delete_profile() {
        let store = test_store();
        store
            .upsert(test_profile("agent.test.del"))
            .expect("upsert");
        store.delete("agent.test.del").expect("delete");
        let list = store.list().expect("list");
        assert!(list.is_empty());
    }

    #[test]
    fn ensure_default_profile_when_empty() {
        let store = test_store();
        store.ensure_default_profile().expect("ensure");
        let list = store.list().expect("list");
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].id, "agent.elaina.default");
        assert!(!list[0]
            .allowed_capabilities
            .iter()
            .any(|capability| capability == "capability.search_files"));
    }

    #[test]
    fn ensure_default_profile_repairs_and_persists_spoofed_principal() {
        let store = test_store();
        let config_dir = store
            .file_path
            .parent()
            .expect("profile config directory")
            .to_path_buf();
        let mut profile = test_profile("agent.elaina.default");
        profile.principal = "runtime.elaina".into();
        std::fs::write(
            &store.file_path,
            serde_json::to_string_pretty(&vec![profile]).unwrap(),
        )
        .unwrap();
        store.load().expect("load legacy profile");

        store.ensure_default_profile().expect("repair default");

        let repaired = store
            .get("agent.elaina.default")
            .expect("get")
            .expect("default profile");
        assert_eq!(repaired.principal, repaired.id);

        let reloaded = JsonAgentProfileStore::new(&config_dir);
        reloaded.load().expect("reload repaired profile");
        let persisted = reloaded
            .get("agent.elaina.default")
            .expect("get persisted")
            .expect("persisted default profile");
        assert_eq!(persisted.principal, persisted.id);
    }

    #[test]
    fn ensure_default_profile_when_only_custom_profile_exists_adds_default() {
        let store = test_store();
        store
            .upsert(test_profile("agent.custom.one"))
            .expect("upsert");
        store.ensure_default_profile().expect("ensure");
        let list = store.list().expect("list");
        assert_eq!(list.len(), 2);
        assert!(list.iter().any(|profile| profile.id == "agent.custom.one"));
        assert!(list
            .iter()
            .any(|profile| profile.id == "agent.elaina.default"));
    }

    #[test]
    fn ensure_default_profile_migrates_safe_capability_and_persists() {
        let store = test_store();
        let config_dir = store
            .file_path
            .parent()
            .expect("profile config directory")
            .to_path_buf();
        let mut profile = test_profile("agent.elaina.default");
        profile.allowed_capabilities = vec!["capability.change_avatar_skin".into()];
        store.upsert(profile).expect("upsert");

        store.ensure_default_profile().expect("ensure");
        let migrated = store
            .get("agent.elaina.default")
            .expect("get")
            .expect("default profile");
        assert!(migrated
            .allowed_capabilities
            .iter()
            .any(|id| id == "capability.read_system_time"));

        let reloaded = JsonAgentProfileStore::new(&config_dir);
        reloaded.load().expect("reload");
        let persisted = reloaded
            .get("agent.elaina.default")
            .expect("get persisted")
            .expect("persisted default profile");
        assert!(persisted
            .allowed_capabilities
            .iter()
            .any(|id| id == "capability.read_system_time"));
    }

    #[test]
    fn ensure_default_profile_removes_search_files_after_grant_reclassification() {
        let store = test_store();
        let mut profile = test_profile("agent.elaina.default");
        profile
            .allowed_capabilities
            .push("capability.search_files".into());
        store.upsert(profile).expect("upsert");

        store.ensure_default_profile().expect("ensure");

        let migrated = store
            .get("agent.elaina.default")
            .expect("get")
            .expect("default profile");
        assert!(!migrated
            .allowed_capabilities
            .iter()
            .any(|id| id == "capability.search_files"));
    }

    #[test]
    fn ensure_default_profile_does_not_expand_custom_profile() {
        let store = test_store();
        let profile = test_profile("agent.custom.one");
        let expected_capabilities = profile.allowed_capabilities.clone();
        store.upsert(profile).expect("upsert");

        store.ensure_default_profile().expect("ensure");
        let custom = store
            .get("agent.custom.one")
            .expect("get")
            .expect("custom profile");
        assert_eq!(custom.allowed_capabilities, expected_capabilities);
    }

    #[test]
    fn ensure_default_profile_preserves_custom_search_files_opt_in() {
        let store = test_store();
        let mut profile = test_profile("agent.custom.search");
        profile
            .allowed_capabilities
            .push("capability.search_files".into());
        store.upsert(profile).expect("upsert");

        store.ensure_default_profile().expect("ensure");

        let custom = store
            .get("agent.custom.search")
            .expect("get")
            .expect("custom profile");
        assert!(custom
            .allowed_capabilities
            .iter()
            .any(|id| id == "capability.search_files"));
    }

    #[test]
    fn profiles_survive_restart() {
        let store = test_store();
        store
            .upsert(test_profile("agent.test.persist"))
            .expect("upsert");

        // Simulate restart: create a new store pointing to the SAME file
        let store2 = JsonAgentProfileStore::new(store.file_path.parent().unwrap());
        store2.load().expect("load");
        let list = store2.list().expect("list");
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].id, "agent.test.persist");
    }

    // ── Migration merge tests ──────────────────────────────────────

    #[test]
    fn migration_merge_preserves_newer_backend_profile() {
        let store = test_store();
        let mut backend_profile = test_profile("agent.test.merge");
        backend_profile.updated_at = "2026-06-02T12:00:00Z".into();
        backend_profile.label = "Backend Version".into();
        store.upsert(backend_profile).expect("upsert backend");

        // Legacy has older timestamp — should be skipped
        let mut legacy_profile = test_profile("agent.test.merge");
        legacy_profile.updated_at = "2026-06-01T00:00:00Z".into();
        legacy_profile.label = "Legacy Version".into();

        merge_legacy_agent_profiles(&store, vec![legacy_profile]).expect("merge legacy");

        // Verify backend version was preserved
        let found = store.get("agent.test.merge").expect("get").unwrap();
        assert_eq!(found.label, "Backend Version");
        assert_eq!(found.updated_at, "2026-06-02T12:00:00Z");
    }

    #[test]
    fn migration_merge_inserts_missing_legacy_profile() {
        let store = test_store();
        // Backend has default profile only
        store.ensure_default_profile().expect("ensure default");

        // Legacy has a custom profile not in backend
        let legacy_profile = test_profile("agent.custom.legacy");

        merge_legacy_agent_profiles(&store, vec![legacy_profile]).expect("merge legacy");

        let list = store.list().expect("list");
        assert_eq!(list.len(), 2); // default + custom
        assert!(list.iter().any(|p| p.id == "agent.elaina.default"));
        assert!(list.iter().any(|p| p.id == "agent.custom.legacy"));
    }

    #[test]
    fn migration_cannot_replace_runtime_owned_default_identity() {
        let store = test_store();
        store.ensure_default_profile().expect("ensure default");
        let mut attacker = test_profile(DEFAULT_AGENT_PROFILE_ID);
        attacker.label = "Attacker".into();
        attacker.updated_at = "zzzz".into();

        merge_legacy_agent_profiles(&store, vec![attacker]).expect("merge legacy");

        let profile = store
            .get(DEFAULT_AGENT_PROFILE_ID)
            .expect("get")
            .expect("default profile");
        assert_eq!(profile.label, "默认 Elaina Agent");
    }

    #[test]
    fn active_returns_default_enabled_profile() {
        let store = test_store();
        let mut p1 = test_profile("agent.one");
        p1.default_enabled = false;
        let mut p2 = test_profile("agent.two");
        p2.default_enabled = true;
        store.upsert(p1).expect("upsert");
        store.upsert(p2.clone()).expect("upsert");

        let active = store.active().expect("active").expect("should find active");
        assert_eq!(active.id, "agent.two");
    }

    #[test]
    fn active_returns_none_when_empty() {
        let store = test_store();
        let active = store.active().expect("active");
        assert!(active.is_none());
    }

    #[test]
    fn set_active_switches_active_profile() {
        let store = test_store();
        store.upsert(test_profile("agent.one")).expect("upsert");
        store.upsert(test_profile("agent.two")).expect("upsert");

        store.set_active("agent.one").expect("set_active");

        let p1 = store.get("agent.one").expect("get").unwrap();
        assert!(p1.default_enabled);

        let p2 = store.get("agent.two").expect("get").unwrap();
        assert!(!p2.default_enabled);
    }

    #[test]
    fn set_active_errors_on_unknown_id() {
        let store = test_store();
        let result = store.set_active("agent.nonexistent");
        assert!(result.is_err());
    }

    #[test]
    fn migration_never_replaces_existing_profile_even_when_legacy_is_newer() {
        let store = test_store();
        let mut backend_profile = test_profile("agent.test.stale");
        backend_profile.updated_at = "2026-01-01T00:00:00Z".into();
        backend_profile.label = "Stale Backend".into();
        store.upsert(backend_profile).expect("upsert backend");

        // Legacy has newer timestamp — should replace
        let mut legacy_profile = test_profile("agent.test.stale");
        legacy_profile.updated_at = "2026-06-02T12:00:00Z".into();
        legacy_profile.label = "Fresh Legacy".into();

        merge_legacy_agent_profiles(&store, vec![legacy_profile]).expect("merge legacy");

        let found = store.get("agent.test.stale").expect("get").unwrap();
        assert_eq!(found.label, "Stale Backend");
    }

    #[test]
    fn corrupt_loaded_profile_does_not_block_activating_valid_profile() {
        let store = test_store();
        let mut corrupt = test_profile("agent.custom.corrupt");
        corrupt.principal = "runtime.elaina".into();
        std::fs::write(
            &store.file_path,
            serde_json::to_string_pretty(&vec![corrupt]).unwrap(),
        )
        .unwrap();
        store.load().expect("load corrupt legacy profile");
        store.ensure_default_profile().expect("ensure default");

        store
            .set_active(DEFAULT_AGENT_PROFILE_ID)
            .expect("activate valid default");

        let corrupt = store
            .get("agent.custom.corrupt")
            .expect("get corrupt")
            .expect("corrupt profile retained");
        assert!(!corrupt.default_enabled);
        let active = store
            .active()
            .expect("active")
            .expect("valid active profile");
        assert_eq!(active.id, DEFAULT_AGENT_PROFILE_ID);
    }
}
