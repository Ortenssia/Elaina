//! Native Stardust package schemas.
//!
//! V6.0 supports versioned import/export packages:
//! - CharacterPackage
//! - PromptModulePackage
//! - WorldBookPackage
//! - ContentPackPackage
//! - StardustBundle

use serde::{Deserialize, Serialize};
use std::fmt;

use super::time::TickCount;

// ---------------------------------------------------------------------------
// Package identity
// ---------------------------------------------------------------------------

/// A stable identifier for a package type.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Hash)]
pub struct PackageId(pub String);

impl PackageId {
    pub fn new(id: impl Into<String>) -> Self {
        Self(id.into())
    }
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for PackageId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "pkg:{}", self.0)
    }
}

impl From<String> for PackageId {
    fn from(s: String) -> Self {
        Self(s)
    }
}

/// Semantic version for packages.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct PackageVersion(pub String);

impl PackageVersion {
    pub fn new(v: impl Into<String>) -> Self {
        Self(v.into())
    }
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// Content hash for integrity verification.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ContentHash(pub String);

impl ContentHash {
    pub fn new(h: impl Into<String>) -> Self {
        Self(h.into())
    }
}

// ---------------------------------------------------------------------------
// Package metadata
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PackageMetadata {
    pub id: PackageId,
    pub version: PackageVersion,
    pub content_hash: ContentHash,
    /// Optional author/source signature (proves origin, not capability).
    #[serde(default)]
    pub signature: Option<String>,
    /// Human-readable name.
    pub name: String,
    /// Human-readable description.
    #[serde(default)]
    pub description: String,
    /// Dependencies on other packages.
    #[serde(default)]
    pub dependencies: Vec<PackageDependency>,
    /// When this package was created.
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PackageDependency {
    pub package_id: PackageId,
    pub version: PackageVersion,
    /// If true, this dependency is required.
    #[serde(default = "default_true")]
    pub required: bool,
}

fn default_true() -> bool {
    true
}

// ---------------------------------------------------------------------------
// Package types
// ---------------------------------------------------------------------------

/// A character/profile package.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CharacterPackage {
    pub metadata: PackageMetadata,
    /// Core character identity fields.
    pub character: CharacterCore,
    /// Associated prompt modules.
    #[serde(default)]
    pub prompt_modules: Vec<PromptModuleRef>,
    /// World Book bindings.
    #[serde(default)]
    pub world_book_bindings: Vec<WorldBookBinding>,
}

/// Core character fields (SillyTavern-inspired, native schema).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CharacterCore {
    pub name: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub personality: String,
    #[serde(default)]
    pub scenario: String,
    #[serde(default)]
    pub first_message: String,
    #[serde(default)]
    pub alternate_greetings: Vec<String>,
    #[serde(default)]
    pub tags: Vec<String>,
    #[serde(default)]
    pub notes: String,
}

/// A prompt module package (reusable pre-prompt or jailbreak-style content).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PromptModulePackage {
    pub metadata: PackageMetadata,
    pub content: String,
    /// Slot where this module is inserted in the assembly order.
    pub slot: PromptSlot,
    #[serde(default)]
    pub ordering: i32,
}

/// Where a prompt module is inserted in the standard assembly order.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum PromptSlot {
    /// Before platform policy (very early, authoritative).
    PrePolicy,
    /// After platform policy, before character.
    PostPolicy,
    /// After character core, before World Book.
    PostCharacter,
    /// After World Book, before user input.
    PreInput,
    /// At the very end of the prompt.
    PostInput,
}

/// A World Book package — immutable shared content with triggers.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WorldBookPackage {
    pub metadata: PackageMetadata,
    pub entries: Vec<WorldBookEntry>,
}

/// A single World Book entry.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WorldBookEntry {
    pub key: String,
    pub content: String,
    #[serde(default)]
    pub triggers: Vec<TriggerPattern>,
    #[serde(default)]
    pub insertion_position: InsertionPosition,
    #[serde(default)]
    pub priority: i32,
    #[serde(default)]
    pub group: Option<String>,
    #[serde(default)]
    pub exclusive_group: Option<String>,
    #[serde(default)]
    pub visibility: super::participant::VisibilityScope,
}

/// How a World Book entry is triggered.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TriggerPattern {
    /// Always included.
    Always,
    /// Keyword or regex match against input.
    Keyword(String),
    /// Matches an authoritative state predicate.
    StatePredicate(String),
    /// Triggered by a specific Activity event kind.
    ActivityEvent(String),
    /// Semantic retrieval query.
    Semantic(String),
}

/// Where in the prompt the World Book entry is inserted.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum InsertionPosition {
    InContext,
    BeforeCharacter,
    AfterCharacter,
    AtEnd,
}

impl Default for InsertionPosition {
    fn default() -> Self {
        Self::InContext
    }
}

/// A content pack package (images, data files, etc.).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ContentPackPackage {
    pub metadata: PackageMetadata,
    pub content_type: String,
    pub files: Vec<ContentPackFile>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ContentPackFile {
    pub path: String,
    pub data: String, // base64-encoded
    pub content_hash: String,
}

/// A Stardust bundle records a composition of packages without flattening.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StardustBundle {
    pub metadata: PackageMetadata,
    pub components: Vec<BundleComponent>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BundleComponent {
    pub package_id: PackageId,
    pub version: PackageVersion,
    pub content_hash: ContentHash,
}

// ---------------------------------------------------------------------------
// Profile composition types
// ---------------------------------------------------------------------------

/// Reference to a prompt module within a character.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PromptModuleRef {
    pub module_id: PackageId,
    pub version: PackageVersion,
    #[serde(default)]
    pub enabled: bool,
    #[serde(default)]
    pub ordering_override: Option<i32>,
}

/// A binding between a character and a World Book package.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WorldBookBinding {
    pub book_id: PackageId,
    pub version: PackageVersion,
    #[serde(default)]
    pub groups: Vec<String>,
    #[serde(default)]
    pub priority_overrides: Vec<PriorityOverride>,
    #[serde(default)]
    pub visibility: super::participant::VisibilityScope,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PriorityOverride {
    pub entry_key: String,
    pub priority: i32,
}

/// Character-cartridge profile — per-cartridge character settings.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CharacterCartridgeProfile {
    pub character_id: PackageId,
    pub cartridge_id: super::CartridgeId,
    #[serde(default)]
    pub role: Option<String>,
    #[serde(default)]
    pub role_prompt: Option<String>,
    #[serde(default)]
    pub decision_strategy: String,
}

/// Participant configuration snapshot — frozen at Activity start.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ParticipantBindingSnapshot {
    pub participant_id: String,
    pub character_package_id: PackageId,
    pub character_package_version: PackageVersion,
    pub cartridge_profile: Option<CharacterCartridgeProfile>,
    pub prompt_module_ids: Vec<String>,
    pub world_book_bindings: Vec<WorldBookBinding>,
    pub assembled_at: String,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::activity::VisibilityScope;

    #[test]
    fn package_id_display() {
        let id = PackageId::new("elaina.default");
        assert_eq!(id.to_string(), "pkg:elaina.default");
    }

    #[test]
    fn character_package_construction() {
        let pkg = CharacterPackage {
            metadata: PackageMetadata {
                id: PackageId::new("char.elaina"),
                version: PackageVersion::new("1.0.0"),
                content_hash: ContentHash::new("abc123"),
                signature: None,
                name: "Elaina".into(),
                description: "The gray witch".into(),
                dependencies: vec![],
                created_at: "2026-01-01T00:00:00Z".into(),
            },
            character: CharacterCore {
                name: "Elaina".into(),
                description: "A traveling witch".into(),
                personality: "Curious and kind".into(),
                scenario: "Traveling the world".into(),
                first_message: "Hello!".into(),
                alternate_greetings: vec!["Hi!".into()],
                tags: vec!["witch".into()],
                notes: "".into(),
            },
            prompt_modules: vec![],
            world_book_bindings: vec![],
        };
        assert_eq!(pkg.character.name, "Elaina");
    }

    #[test]
    fn world_book_entry_with_trigger() {
        let entry = WorldBookEntry {
            key: "灰之魔女".into(),
            content: "伊蕾娜是旅行者".into(),
            triggers: vec![TriggerPattern::Keyword("伊蕾娜".into())],
            insertion_position: InsertionPosition::InContext,
            priority: 100,
            group: None,
            exclusive_group: None,
            visibility: VisibilityScope::Public,
        };
        assert!(matches!(entry.triggers[0], TriggerPattern::Keyword(_)));
    }

    #[test]
    fn prompt_slot_ordering() {
        let slots = vec![
            PromptSlot::PrePolicy,
            PromptSlot::PostPolicy,
            PromptSlot::PostCharacter,
            PromptSlot::PreInput,
            PromptSlot::PostInput,
        ];
        assert_eq!(slots.len(), 5);
    }

    #[test]
    fn stardust_bundle_construction() {
        let bundle = StardustBundle {
            metadata: PackageMetadata {
                id: PackageId::new("bundle.village"),
                version: PackageVersion::new("1.0.0"),
                content_hash: ContentHash::new("def456"),
                signature: None,
                name: "Village Bundle".into(),
                description: "".into(),
                dependencies: vec![],
                created_at: "2026-06-01T00:00:00Z".into(),
            },
            components: vec![BundleComponent {
                package_id: PackageId::new("char.villager"),
                version: PackageVersion::new("1.0.0"),
                content_hash: ContentHash::new("hash1"),
            }],
        };
        assert_eq!(bundle.components.len(), 1);
    }

    #[test]
    fn participant_binding_snapshot() {
        let snapshot = ParticipantBindingSnapshot {
            participant_id: "alice".into(),
            character_package_id: PackageId::new("char.alice"),
            character_package_version: PackageVersion::new("1.0.0"),
            cartridge_profile: None,
            prompt_module_ids: vec![],
            world_book_bindings: vec![],
            assembled_at: "2026-06-01T00:00:00Z".into(),
        };
        assert_eq!(snapshot.participant_id, "alice");
    }
}
