use serde::{Deserialize, Serialize};
use std::fmt;

// ---------------------------------------------------------------------------
// Identity types
// ---------------------------------------------------------------------------

/// Stable identity of a game or activity participant.
///
/// Participants have durable identity that persists across sessions.
/// Controllers may change through audited events without replacing the
/// participant itself.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ParticipantId(pub String);

impl ParticipantId {
    pub fn new(id: impl Into<String>) -> Self {
        Self(id.into())
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for ParticipantId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "participant:{}", self.0)
    }
}

impl From<String> for ParticipantId {
    fn from(s: String) -> Self {
        Self(s)
    }
}

impl<'a> From<&'a str> for ParticipantId {
    fn from(s: &'a str) -> Self {
        Self(s.to_string())
    }
}

impl AsRef<str> for ParticipantId {
    fn as_ref(&self) -> &str {
        &self.0
    }
}

/// Team identity for grouping participants.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct TeamId(pub String);

impl TeamId {
    pub fn new(id: impl Into<String>) -> Self {
        Self(id.into())
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for TeamId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "team:{}", self.0)
    }
}

impl From<String> for TeamId {
    fn from(s: String) -> Self {
        Self(s)
    }
}

impl<'a> From<&'a str> for TeamId {
    fn from(s: &'a str) -> Self {
        Self(s.to_string())
    }
}

// ---------------------------------------------------------------------------
// Controller types
// ---------------------------------------------------------------------------

/// The kind of controller that drives a participant.
///
/// A controller makes action decisions on behalf of a participant.
/// Controllers can be human users, LLM agents, or cartridge-defined
/// scripted logic.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ControllerKind {
    /// A human user controls this participant.
    Human,
    /// An LLM agent controls this participant.
    Llm,
    /// No controller is currently assigned. The participant is waiting
    /// or paused.
    None,
    /// A cartridge-defined scripted controller, identified by name.
    Scripted(String),
}

/// A binding between a participant and its current controller.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ControllerBinding {
    /// The kind of controller.
    pub kind: ControllerKind,
    /// Optional human-readable label (e.g., display name, model name).
    pub label: Option<String>,
}

impl ControllerBinding {
    pub fn new(kind: ControllerKind) -> Self {
        Self { kind, label: None }
    }

    pub fn with_label(kind: ControllerKind, label: impl Into<String>) -> Self {
        Self {
            kind,
            label: Some(label.into()),
        }
    }

    /// Returns true if this controller can actively make decisions.
    pub fn is_active(&self) -> bool {
        matches!(
            self.kind,
            ControllerKind::Human | ControllerKind::Llm | ControllerKind::Scripted(_)
        )
    }
}

// ---------------------------------------------------------------------------
// Participant
// ---------------------------------------------------------------------------

/// A participant in an Activity instance.
///
/// Participants have stable identity and a current controller binding.
/// The participant itself persists; only the controller binding changes
/// over time.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Participant {
    pub id: ParticipantId,
    pub display_name: String,
    pub controller: ControllerBinding,
    pub team: Option<TeamId>,
}

impl Participant {
    pub fn new(
        id: impl Into<ParticipantId>,
        display_name: impl Into<String>,
        controller: ControllerBinding,
    ) -> Self {
        Self {
            id: id.into(),
            display_name: display_name.into(),
            controller,
            team: None,
        }
    }

    pub fn with_team(mut self, team: TeamId) -> Self {
        self.team = Some(team);
        self
    }
}

// ---------------------------------------------------------------------------
// Observer
// ---------------------------------------------------------------------------

/// A read-only observer of an Activity instance.
///
/// Observers can see a participant-visible projection but cannot submit
/// actions or affect state.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Observer {
    pub id: ParticipantId,
    pub display_name: String,
}

impl Observer {
    pub fn new(id: impl Into<ParticipantId>, display_name: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            display_name: display_name.into(),
        }
    }
}

// ---------------------------------------------------------------------------
// Team
// ---------------------------------------------------------------------------

/// A team groups participants for team-scoped visibility and coordination.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Team {
    pub id: TeamId,
    pub display_name: String,
    pub members: Vec<ParticipantId>,
}

impl Team {
    pub fn new(id: impl Into<TeamId>, display_name: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            display_name: display_name.into(),
            members: Vec::new(),
        }
    }

    pub fn with_members(mut self, members: Vec<ParticipantId>) -> Self {
        self.members = members;
        self
    }
}

// ---------------------------------------------------------------------------
// Visibility scope
// ---------------------------------------------------------------------------

/// Who may see an event, state projection, or fact.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum VisibilityScope {
    /// Visible to all participants and observers.
    Public,
    /// Visible only to a specific participant.
    Participant(ParticipantId),
    /// Visible only to members of a specific team.
    Team(TeamId),
    /// Visible only to GOD authority.
    AuthorityOnly,
}

impl Default for VisibilityScope {
    fn default() -> Self {
        Self::Public
    }
}

impl VisibilityScope {
    pub fn is_visible_to(&self, participant: &ParticipantId, teams: &[TeamId]) -> bool {
        match self {
            VisibilityScope::Public => true,
            VisibilityScope::Participant(id) => id == participant,
            VisibilityScope::Team(tid) => teams.contains(tid),
            VisibilityScope::AuthorityOnly => false,
        }
    }
}

// ---------------------------------------------------------------------------
// Membership policy
// ---------------------------------------------------------------------------

/// When participant membership changes are permitted.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum MembershipPolicy {
    /// The participant set is fixed after the Activity starts.
    FixedAfterStart,
    /// Participants may join or leave only at checkpoint boundaries.
    CheckpointOnly,
    /// Participants may join or leave dynamically at any time.
    Dynamic,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn participant_id_construction() {
        let id1 = ParticipantId::new("alice");
        let id2 = ParticipantId::from("bob");
        let id3: ParticipantId = "charlie".into();
        assert_eq!(id1.as_str(), "alice");
        assert_eq!(id2.as_str(), "bob");
        assert_eq!(id3.as_str(), "charlie");
        assert_eq!(ParticipantId::from("x").to_string(), "participant:x");
    }

    #[test]
    fn team_id_construction() {
        let id = TeamId::new("wolves");
        assert_eq!(id.as_str(), "wolves");
        assert_eq!(id.to_string(), "team:wolves");
    }

    #[test]
    fn controller_binding_active() {
        let human = ControllerBinding::new(ControllerKind::Human);
        let llm = ControllerBinding::new(ControllerKind::Llm);
        let none = ControllerBinding::new(ControllerKind::None);
        let scripted = ControllerBinding::new(ControllerKind::Scripted("ai_villager".into()));

        assert!(human.is_active());
        assert!(llm.is_active());
        assert!(!none.is_active());
        assert!(scripted.is_active());
    }

    #[test]
    fn participant_with_team() {
        let p = Participant::new(
            "alice",
            "Alice",
            ControllerBinding::new(ControllerKind::Human),
        )
        .with_team(TeamId::new("villagers"));
        assert_eq!(p.team, Some(TeamId::new("villagers")));
    }

    #[test]
    fn visibility_scope_checks() {
        let alice = ParticipantId::new("alice");
        let bob = ParticipantId::new("bob");
        let wolves = TeamId::new("wolves");
        let villagers = TeamId::new("villagers");

        assert!(VisibilityScope::Public.is_visible_to(&alice, &[]));
        assert!(VisibilityScope::Participant(alice.clone()).is_visible_to(&alice, &[]));
        assert!(!VisibilityScope::Participant(alice.clone()).is_visible_to(&bob, &[]));
        assert!(VisibilityScope::Team(wolves.clone()).is_visible_to(&bob, &[wolves.clone()]));
        assert!(!VisibilityScope::Team(wolves.clone()).is_visible_to(&bob, &[villagers]));
        assert!(!VisibilityScope::AuthorityOnly.is_visible_to(&alice, &[]));
    }

    #[test]
    fn observer_construction() {
        let obs = Observer::new("spectator_1", "Spectator");
        assert_eq!(obs.id.as_str(), "spectator_1");
    }

    #[test]
    fn membership_policy_serialization() {
        let policies = vec![
            MembershipPolicy::FixedAfterStart,
            MembershipPolicy::CheckpointOnly,
            MembershipPolicy::Dynamic,
        ];
        for policy in &policies {
            let json = serde_json::to_string(policy).unwrap();
            let back: MembershipPolicy = serde_json::from_str(&json).unwrap();
            assert_eq!(*policy, back);
        }
    }

    #[test]
    fn controller_binding_with_label() {
        let binding = ControllerBinding::with_label(ControllerKind::Llm, "Claude 4");
        assert_eq!(binding.label.as_deref(), Some("Claude 4"));
    }
}
