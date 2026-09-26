// JSON-backed Agent profile persistence adapter.
//
use std::path::{Path, PathBuf};
use std::sync::RwLock;

use crate::interface::{AgentProfile, AgentProfileStore};
use crate::{AppError, Result};

const DEFAULT_AGENT_PROFILE_ID: &str = "agent.elaina.default";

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
            for capability_id in [
                "capability.read_system_time",
                "capability.agent_memory",
                "capability.generate_image",
            ] {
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
                "capability.generate_image".into(),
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
                "capability.coding_agent_prepare_session".into(),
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
    #[test]
    fn coding_prepare_seed_does_not_expand_existing_allowlists() {
        let store = test_store();
        store.ensure_default_profile().unwrap();
        let mut profile = store.get(DEFAULT_AGENT_PROFILE_ID).unwrap().unwrap();
        assert!(profile.allowed_capabilities.iter().any(|id| id == "capability.coding_agent_prepare_session"));
        profile.allowed_capabilities.retain(|id| id != "capability.coding_agent_prepare_session");
        store.upsert(profile).unwrap();
        store.ensure_default_profile().unwrap();
        store.load().unwrap();
        assert!(!store.get(DEFAULT_AGENT_PROFILE_ID).unwrap().unwrap().allowed_capabilities.iter().any(|id| id == "capability.coding_agent_prepare_session"));
        std::fs::remove_dir_all(store.file_path.parent().unwrap()).unwrap();
    }

}
