use serde::{Deserialize, Serialize};
use std::collections::HashSet;

use crate::{AppError, Result};

const AGENT_PRINCIPAL_PREFIX: &str = "agent.";
const DEFAULT_AGENT_PROFILE_ID: &str = "agent.elaina.default";

/// Stable profile contract used for capability exposure and audited identity.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AgentProfile {
    pub id: String,
    pub label: String,
    /// Serialized mirror of `id` for frontend compatibility. It is never an
    /// independent authorization input.
    pub principal: String,
    pub model_route: String,
    pub allowed_capabilities: Vec<String>,
    pub default_enabled: bool,
    pub created_at: String,
    pub updated_at: String,
}

/// Validate an audited Agent principal at every storage and dispatch boundary.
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

/// Storage port for Agent profiles.
pub trait AgentProfileStore: Send + Sync {
    fn list(&self) -> Result<Vec<AgentProfile>>;
    fn get(&self, id: &str) -> Result<Option<AgentProfile>>;
    fn upsert(&self, profile: AgentProfile) -> Result<()>;
    fn delete(&self, id: &str) -> Result<()>;

    fn active(&self) -> Result<Option<AgentProfile>> {
        Ok(self
            .list()?
            .into_iter()
            .find(|profile| profile.default_enabled))
    }

    fn set_active(&self, id: &str) -> Result<()> {
        let mut profiles = self.list()?;
        let mut found = false;
        for profile in &mut profiles {
            profile.default_enabled = profile.id == id;
            found |= profile.default_enabled;
        }
        if !found {
            return Err(AppError::NotFound(format!(
                "Agent profile '{id}' not found"
            )));
        }
        for profile in profiles {
            self.upsert(profile)?;
        }
        Ok(())
    }
}

/// Import a legacy batch without permitting replacement of an existing or
/// built-in principal. All identities are validated before the first write.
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
    existing_ids.insert(DEFAULT_AGENT_PROFILE_ID.into());
    for profile in profiles {
        if existing_ids.insert(profile.id.clone()) {
            store.upsert(profile)?;
        }
    }
    Ok(())
}
