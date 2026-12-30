//! Increment B + C Four-Part Living Mind domain schema, branch-local ancestor replay,
//! guarded analyzer validation, stability/fissure/transformative `MindEvent` engine,
//! bounded prose cue projection, director review actions, and conflict-preserving sync merge.

use std::collections::{HashMap, HashSet, VecDeque};

use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::budget::estimate_domain_tokens;
use super::persona_analyzer::normalize_ontology_npc_key;
use super::universal_state::TheaterAwarenessLevel;

pub const THEATER_MIND_JOURNAL_SCHEMA_VERSION: u32 = 1;
pub const DEFAULT_LIVING_MIND_CUE_MAX_CHARS: usize = 1_400;
pub const DEFAULT_LIVING_MIND_CUE_MAX_TOKENS: usize = 2_048;

const MAX_MIND_OPS_PER_DELTA: usize = 16;
const MAX_MIND_TEXT_CHARS: usize = 360;
const MAX_MIND_SHORT_TEXT_CHARS: usize = 160;
const MAX_MIND_LIST_ITEMS: usize = 12;

fn default_true() -> bool {
    true
}

fn default_mind_journal_schema_version() -> u32 {
    THEATER_MIND_JOURNAL_SCHEMA_VERSION
}

fn now_unix_secs() -> u64 {
    chrono::Utc::now().timestamp().max(0) as u64
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TheaterMindAxis {
    #[serde(rename = "fieldology", alias = "field")]
    Field,
    Ontology,
    Epistemology,
    Teleology,
}

impl TheaterMindAxis {
    pub fn as_key(self) -> &'static str {
        match self {
            Self::Field => "fieldology",
            Self::Ontology => "ontology",
            Self::Epistemology => "epistemology",
            Self::Teleology => "teleology",
        }
    }

    pub fn cue_label_zh(self) -> &'static str {
        match self {
            Self::Field => "眼里的世界",
            Self::Ontology => "不可替代",
            Self::Epistemology => "知情与判断",
            Self::Teleology => "追求与底线",
        }
    }
}

/// Structural ideological attractors (used for dynamic tension & sliding, NEVER as static boxes).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TheaterIdeologyPole {
    #[default]
    Order,
    Conflict,
    Center,
    Void,
}

impl TheaterIdeologyPole {
    pub fn label_zh(self) -> &'static str {
        match self {
            Self::Order => "秩序",
            Self::Conflict => "冲突",
            Self::Center => "中心",
            Self::Void => "虚无",
        }
    }
}

/// Dynamic motion state of an actor's ideological tension vector.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TheaterIdeologyMotion {
    #[default]
    Anchored,
    Oscillating,
    Sliding,
    Rupturing,
}

impl TheaterIdeologyMotion {
    pub fn label_zh(self) -> &'static str {
        match self {
            Self::Anchored => "固守",
            Self::Oscillating => "震荡",
            Self::Sliding => "滑移",
            Self::Rupturing => "临界",
        }
    }
}

/// Partial tension patch decoded from analyzer JSON BEFORE serde defaults fire.
/// Preserves exact field presence so omitted or null fields never silently reset
/// an established domain/eros tension vector to `Order + Anchored`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct TheaterIdeologyTensionPatch {
    pub primary: Option<TheaterIdeologyPole>,
    /// `None` = key omitted (preserve existing `pulling`);
    /// `Some(None)` = explicit `null`/`"none"` (clear `pulling`);
    /// `Some(Some(pole))` = set `pulling` to `pole`.
    pub pulling: Option<Option<TheaterIdeologyPole>>,
    pub motion: Option<TheaterIdeologyMotion>,
}

impl TheaterIdeologyTensionPatch {
    pub fn apply_to(self, base: TheaterIdeologyTension) -> TheaterIdeologyTension {
        let primary = self.primary.unwrap_or(base.primary);
        let pulling = match self.pulling {
            Some(explicit) => explicit,
            None => base.pulling,
        };
        let motion = self.motion.unwrap_or(base.motion);
        TheaterIdeologyTension {
            primary,
            pulling,
            motion,
        }
        .normalized()
    }
}

fn deserialize_optional_nullable_pole<'de, D>(
    deserializer: D,
) -> Result<Option<Option<TheaterIdeologyPole>>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    Ok(Some(Option::<TheaterIdeologyPole>::deserialize(deserializer)?))
}

#[derive(Debug, Clone, Copy, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawTensionPatch {
    #[serde(default)]
    primary: Option<TheaterIdeologyPole>,
    #[serde(default, deserialize_with = "deserialize_optional_nullable_pole")]
    pulling: Option<Option<TheaterIdeologyPole>>,
    #[serde(default)]
    motion: Option<TheaterIdeologyMotion>,
}

impl From<RawTensionPatch> for TheaterIdeologyTensionPatch {
    fn from(raw: RawTensionPatch) -> Self {
        Self {
            primary: raw.primary,
            pulling: raw.pulling,
            motion: raw.motion,
        }
    }
}

/// Dynamic ideological tension vector: primary pole currently holding ground vs optional
/// counter-pole pulling the subject, plus motion state.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TheaterIdeologyTension {
    #[serde(default)]
    pub primary: TheaterIdeologyPole,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pulling: Option<TheaterIdeologyPole>,
    #[serde(default)]
    pub motion: TheaterIdeologyMotion,
}

impl TheaterIdeologyTension {
    pub fn normalized(mut self) -> Self {
        if self.pulling == Some(self.primary) {
            self.pulling = None;
        }
        if self.pulling.is_none() && self.motion != TheaterIdeologyMotion::Anchored {
            // Keep motion only if rupturing/oscillating has a real counter-pole; otherwise allow rupturing/anchored cleanly.
            if self.motion == TheaterIdeologyMotion::Sliding {
                self.motion = TheaterIdeologyMotion::Anchored;
            }
        }
        self
    }

    pub fn format_vector_zh(self) -> String {
        let t = self.normalized();
        match t.pulling {
            Some(pull) => {
                let arrow = match t.motion {
                    TheaterIdeologyMotion::Oscillating => "⇄",
                    TheaterIdeologyMotion::Sliding | TheaterIdeologyMotion::Rupturing => "→",
                    TheaterIdeologyMotion::Anchored => "↔",
                };
                format!(
                    "{} {} {} · {}",
                    t.primary.label_zh(),
                    arrow,
                    pull.label_zh(),
                    t.motion.label_zh()
                )
            }
            None => format!("{} · {}", t.primary.label_zh(), t.motion.label_zh()),
        }
    }
}

/// Single active state for one of the four ideological domains (Field / Ontology / Epistemology / Teleology).
/// Updated via supersession (never append-only claim pile-up).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TheaterIdeologyDomainState {
    pub axis: TheaterMindAxis,
    #[serde(default)]
    pub tension: TheaterIdeologyTension,
    #[serde(default)]
    pub foundation: String,
    #[serde(default)]
    pub anchor_or_boundary: String,
    #[serde(default)]
    pub fissure_or_tension: String,
    #[serde(default)]
    pub evidence_ids: Vec<String>,
    #[serde(default)]
    pub manual_lock: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub locked_by: Option<String>,
    #[serde(default)]
    pub revision: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub updated_at_node_id: Option<String>,
}

/// Dedicated Love & Sex (爱欲与亲密) ideological structure for cards/actors with romantic,
/// possessive, taboo, or erotic entanglement. Strictly models psychological/ideological structure
/// (love-vs-lust split, desire-vs-jouissance loop, intimacy taboo & trigger) — NEVER physical stats.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TheaterMindErosAxis {
    #[serde(default)]
    pub tension: TheaterIdeologyTension,
    #[serde(default)]
    pub love_vs_lust_split: String,
    #[serde(default)]
    pub desire_vs_jouissance: String,
    #[serde(default)]
    pub intimacy_taboo_and_trigger: String,
    #[serde(default)]
    pub evidence_ids: Vec<String>,
    #[serde(default)]
    pub manual_lock: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub locked_by: Option<String>,
    #[serde(default)]
    pub revision: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub updated_at_node_id: Option<String>,
}

/// Grounded sliding trajectory record whenever a domain's ideological tension shifts.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TheaterMindIdeologyShift {
    pub id: String,
    pub target_domain: String,
    #[serde(default)]
    pub node_id: String,
    #[serde(default)]
    pub revision: u64,
    #[serde(default)]
    pub from_tension: TheaterIdeologyTension,
    #[serde(default)]
    pub to_tension: TheaterIdeologyTension,
    #[serde(default)]
    pub failing_premise: String,
    #[serde(default)]
    pub summary: String,
    #[serde(default)]
    pub evidence_ids: Vec<String>,
    #[serde(default)]
    pub reverted: bool,
}

/// Unified dynamic ideological state for one NPC on the active branch path.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TheaterMindIdeologyState {
    #[serde(default)]
    pub causal_loop: String,
    #[serde(default, alias = "field", skip_serializing_if = "Option::is_none")]
    pub fieldology: Option<TheaterIdeologyDomainState>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ontology: Option<TheaterIdeologyDomainState>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub epistemology: Option<TheaterIdeologyDomainState>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub teleology: Option<TheaterIdeologyDomainState>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub eros: Option<TheaterMindErosAxis>,
    #[serde(default)]
    pub shifts: Vec<TheaterMindIdeologyShift>,
}

impl TheaterMindIdeologyState {
    pub fn has_any_content(&self) -> bool {
        !self.causal_loop.trim().is_empty()
            || self.fieldology.is_some()
            || self.ontology.is_some()
            || self.epistemology.is_some()
            || self.teleology.is_some()
            || self.eros.is_some()
    }

    pub fn active_domain_count(&self) -> usize {
        [
            self.fieldology.is_some(),
            self.ontology.is_some(),
            self.epistemology.is_some(),
            self.teleology.is_some(),
        ]
        .into_iter()
        .filter(|b| *b)
        .count()
    }

    pub fn locked_domain_count(&self) -> usize {
        let mut count = 0usize;
        for d in [
            &self.fieldology,
            &self.ontology,
            &self.epistemology,
            &self.teleology,
        ] {
            if d.as_ref().is_some_and(|x| x.manual_lock) {
                count += 1;
            }
        }
        if self.eros.as_ref().is_some_and(|e| e.manual_lock) {
            count += 1;
        }
        count
    }

    pub fn domain_ref(&self, axis: TheaterMindAxis) -> Option<&TheaterIdeologyDomainState> {
        match axis {
            TheaterMindAxis::Field => self.fieldology.as_ref(),
            TheaterMindAxis::Ontology => self.ontology.as_ref(),
            TheaterMindAxis::Epistemology => self.epistemology.as_ref(),
            TheaterMindAxis::Teleology => self.teleology.as_ref(),
        }
    }

    pub fn domain_mut(&mut self, axis: TheaterMindAxis) -> &mut Option<TheaterIdeologyDomainState> {
        match axis {
            TheaterMindAxis::Field => &mut self.fieldology,
            TheaterMindAxis::Ontology => &mut self.ontology,
            TheaterMindAxis::Epistemology => &mut self.epistemology,
            TheaterMindAxis::Teleology => &mut self.teleology,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TheaterMindStabilityKind {
    #[default]
    Tentative,
    Habitual,
    IdentityBound,
    AuthorFixed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TheaterMindAwarenessKind {
    #[default]
    Avowed,
    ImplicitHypothesis,
    Recognized,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TheaterMindEventStatus {
    #[default]
    Proposed,
    Confirmed,
    Rejected,
    Withdrawn,
    NeedsReview,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TheaterMindAgendaStatus {
    #[default]
    Intent,
    Opportunity,
    Action,
    Outcome,
    Deferred,
    Cancelled,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TheaterMindReviewAction {
    ConfirmEvent,
    RejectEvent,
    WithdrawEvent,
    LockClaim,
    UnlockClaim,
    EditClaim,
    ResolveConflict,
    LockIdeologyDomain,
    UnlockIdeologyDomain,
    EditIdeologyDomain,
    RevertIdeologyShift,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TheaterMindActorRef {
    pub actor_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub author_entity_id: Option<String>,
    pub canonical_name: String,
    #[serde(default)]
    pub aliases: Vec<String>,
    #[serde(default)]
    pub source: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub first_seen_node_id: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TheaterMindEvidenceRef {
    pub id: String,
    #[serde(default)]
    pub kind: String,
    #[serde(default)]
    pub source_id: String,
    #[serde(default)]
    pub source_revision: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub node_id: Option<String>,
    #[serde(default)]
    pub scope: String,
    #[serde(default)]
    pub owner: String,
    #[serde(default)]
    pub excerpt: String,
    #[serde(default)]
    pub invalidated: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TheaterMindClaim {
    pub id: String,
    pub axis: TheaterMindAxis,
    pub actor_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub conditions: Option<String>,
    pub text: String,
    #[serde(default)]
    pub basis: String,
    #[serde(default)]
    pub evidence_ids: Vec<String>,
    #[serde(default)]
    pub stability: TheaterMindStabilityKind,
    #[serde(default)]
    pub resistance_factors: Vec<String>,
    #[serde(default)]
    pub unresolved_counterexamples: Vec<String>,
    #[serde(default)]
    pub manual_lock: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub locked_by: Option<String>,
    #[serde(default)]
    pub revision: u64,
    #[serde(default = "default_true")]
    pub active: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TheaterMindBelief {
    pub id: String,
    pub fact_ref: String,
    pub actor_id: String,
    #[serde(default)]
    pub level: TheaterAwarenessLevel,
    #[serde(default)]
    pub believed_detail: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub open_question: Option<String>,
    #[serde(default)]
    pub source: String,
    #[serde(default)]
    pub as_of_node_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub superseded_by: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TheaterMindInterpretation {
    pub id: String,
    pub actor_id: String,
    pub hypothesis: String,
    #[serde(default)]
    pub alternatives: Vec<String>,
    #[serde(default)]
    pub support_evidence_ids: Vec<String>,
    #[serde(default)]
    pub counter_evidence_ids: Vec<String>,
    #[serde(default)]
    pub awareness: TheaterMindAwarenessKind,
    #[serde(default = "default_true")]
    pub director_only: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TheaterMindEvent {
    pub id: String,
    pub actor_id: String,
    #[serde(default)]
    pub origin_node_ids: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub recognized_at_node_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub effective_from_node_id: Option<String>,
    #[serde(default)]
    pub before_claims: Vec<String>,
    #[serde(default)]
    pub after_claims: Vec<String>,
    #[serde(default)]
    pub retained_claims: Vec<String>,
    #[serde(default)]
    pub reinterprets_evidence_ids: Vec<String>,
    #[serde(default)]
    pub failing_assumption: String,
    #[serde(default)]
    pub distinguishing_choice: String,
    #[serde(default)]
    pub status: TheaterMindEventStatus,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub status_reason: Option<String>,
    #[serde(default)]
    pub revision: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TheaterMindAgenda {
    pub id: String,
    pub owner_id: String,
    #[serde(default)]
    pub target_ids: Vec<String>,
    pub intent: String,
    #[serde(default)]
    pub preconditions: Vec<String>,
    #[serde(default)]
    pub authority: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub time_window: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub story_deadline: Option<String>,
    #[serde(default)]
    pub status: TheaterMindAgendaStatus,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub outcome_ref: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub settled_key: Option<String>,
    #[serde(default)]
    pub disclosed_to: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "camelCase")]
pub enum TheaterMindDeltaOp {
    #[serde(rename_all = "camelCase")]
    RecordObservation {
        claim_id: String,
        axis: TheaterMindAxis,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        target_id: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        conditions: Option<String>,
        text: String,
        #[serde(default)]
        basis: String,
        #[serde(default)]
        evidence_ids: Vec<String>,
        #[serde(default)]
        stability: TheaterMindStabilityKind,
        #[serde(default)]
        resistance_factors: Vec<String>,
    },
    #[serde(rename_all = "camelCase")]
    RecordTension {
        claim_id: String,
        counterexample: String,
        #[serde(default)]
        evidence_ids: Vec<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        resistance_factor: Option<String>,
    },
    #[serde(rename_all = "camelCase")]
    ProposeInterpretation {
        interpretation_id: String,
        hypothesis: String,
        #[serde(default)]
        alternatives: Vec<String>,
        #[serde(default)]
        support_evidence_ids: Vec<String>,
        #[serde(default)]
        counter_evidence_ids: Vec<String>,
        #[serde(default)]
        awareness: TheaterMindAwarenessKind,
        #[serde(default = "default_true")]
        director_only: bool,
    },
    #[serde(rename_all = "camelCase")]
    RecordBelief {
        belief_id: String,
        fact_ref: String,
        #[serde(default)]
        level: TheaterAwarenessLevel,
        #[serde(default)]
        believed_detail: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        open_question: Option<String>,
        #[serde(default)]
        source: String,
        #[serde(default)]
        evidence_ids: Vec<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        supersedes_belief_id: Option<String>,
    },
    #[serde(rename_all = "camelCase")]
    SuggestAction {
        agenda_id: String,
        #[serde(default)]
        target_ids: Vec<String>,
        intent: String,
        #[serde(default)]
        preconditions: Vec<String>,
        #[serde(default)]
        authority: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        time_window: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        story_deadline: Option<String>,
        #[serde(default)]
        status: TheaterMindAgendaStatus,
        #[serde(default)]
        evidence_ids: Vec<String>,
        #[serde(default)]
        disclosed_to: Vec<String>,
    },
    #[serde(rename_all = "camelCase")]
    ProposeEvent {
        event_id: String,
        #[serde(default)]
        origin_node_ids: Vec<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        recognized_at_node_id: Option<String>,
        #[serde(default)]
        before_claims: Vec<String>,
        #[serde(default)]
        after_claims: Vec<String>,
        #[serde(default)]
        retained_claims: Vec<String>,
        #[serde(default)]
        reinterprets_evidence_ids: Vec<String>,
        failing_assumption: String,
        distinguishing_choice: String,
    },
    #[serde(rename_all = "camelCase")]
    ManualEditClaim {
        claim_id: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        axis: Option<TheaterMindAxis>,
        text: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        stability: Option<TheaterMindStabilityKind>,
        #[serde(default = "default_true")]
        lock: bool,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        locked_by: Option<String>,
    },
    #[serde(rename_all = "camelCase")]
    DirectorConfirmEvent {
        event_id: String,
        effective_from_node_id: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        reason: Option<String>,
    },
    #[serde(rename_all = "camelCase")]
    DirectorRejectEvent {
        event_id: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        reason: Option<String>,
    },
    #[serde(rename_all = "camelCase")]
    DirectorWithdrawEvent {
        event_id: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        reason: Option<String>,
    },
    #[serde(rename_all = "camelCase")]
    DirectorSetClaimLock {
        claim_id: String,
        locked: bool,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        locked_by: Option<String>,
    },
    #[serde(rename_all = "camelCase")]
    InvalidateEvidence {
        evidence_id: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        reason: Option<String>,
    },
    #[serde(rename_all = "camelCase")]
    SettleAgenda {
        agenda_id: String,
        status: TheaterMindAgendaStatus,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        outcome_ref: Option<String>,
        settled_key: String,
        #[serde(default)]
        disclosed_to: Vec<String>,
    },
    #[serde(rename_all = "camelCase")]
    UpdateIdeologyDomain {
        axis: TheaterMindAxis,
        #[serde(default)]
        tension: TheaterIdeologyTension,
        #[serde(skip)]
        tension_patch: Option<TheaterIdeologyTensionPatch>,
        #[serde(
            default,
            alias = "worldHorizon",
            alias = "realVsFacade",
            alias = "truthAndLens",
            alias = "ultimateTelos"
        )]
        foundation: String,
        #[serde(
            default,
            alias = "boundaryAndTaboo",
            alias = "selfAnchor",
            alias = "disavowalDefense",
            alias = "sacrificeAndRedline"
        )]
        anchor_or_boundary: String,
        #[serde(
            default,
            alias = "fieldFissure",
            alias = "ontologicalFissure",
            alias = "blindSpot",
            alias = "avowedVsDrive"
        )]
        fissure_or_tension: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        causal_loop: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        failing_premise: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        shift_summary: Option<String>,
        #[serde(default)]
        evidence_ids: Vec<String>,
    },
    #[serde(rename_all = "camelCase")]
    UpdateErosAxis {
        #[serde(default)]
        tension: TheaterIdeologyTension,
        #[serde(skip)]
        tension_patch: Option<TheaterIdeologyTensionPatch>,
        #[serde(default)]
        love_vs_lust_split: String,
        #[serde(default)]
        desire_vs_jouissance: String,
        #[serde(default)]
        intimacy_taboo_and_trigger: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        failing_premise: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        shift_summary: Option<String>,
        #[serde(default)]
        evidence_ids: Vec<String>,
    },
    #[serde(rename_all = "camelCase")]
    DirectorSetIdeologyLock {
        target_domain: String,
        locked: bool,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        locked_by: Option<String>,
    },
    #[serde(rename_all = "camelCase")]
    DirectorEditIdeologyDomain {
        target_domain: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        tension: Option<TheaterIdeologyTension>,
        #[serde(default)]
        field1: String,
        #[serde(default)]
        field2: String,
        #[serde(default)]
        field3: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        causal_loop: Option<String>,
        #[serde(default = "default_true")]
        lock: bool,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        locked_by: Option<String>,
    },
    #[serde(rename_all = "camelCase")]
    DirectorRevertIdeologyShift {
        shift_id: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        reason: Option<String>,
    },
    #[serde(rename_all = "camelCase")]
    NoOp {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        reason: Option<String>,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TheaterMindDelta {
    pub id: String,
    pub node_id: String,
    pub actor_id: String,
    #[serde(default)]
    pub base_revision: u64,
    #[serde(default)]
    pub revision: u64,
    #[serde(default)]
    pub ops: Vec<TheaterMindDeltaOp>,
    pub request_id: String,
    pub origin: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_fingerprint: Option<String>,
    #[serde(default)]
    pub created_at: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TheaterMindConflictRecord {
    pub id: String,
    pub actor_id: String,
    pub base_revision: u64,
    pub local_delta_id: String,
    pub remote_delta_id: String,
    pub common_confirmed_revision: u64,
    #[serde(default)]
    pub reason: String,
    #[serde(default)]
    pub resolved: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TheaterMindJournal {
    #[serde(default = "default_mind_journal_schema_version")]
    pub schema_version: u32,
    #[serde(default)]
    pub actors: Vec<TheaterMindActorRef>,
    #[serde(default)]
    pub evidence: Vec<TheaterMindEvidenceRef>,
    #[serde(default)]
    pub deltas: Vec<TheaterMindDelta>,
    #[serde(default)]
    pub conflicts: Vec<TheaterMindConflictRecord>,
    #[serde(default)]
    pub applied_request_ids: Vec<String>,
    #[serde(default)]
    pub settled_agenda_keys: Vec<String>,
    #[serde(default)]
    pub revision: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_error: Option<String>,
}

impl Default for TheaterMindJournal {
    fn default() -> Self {
        Self {
            schema_version: THEATER_MIND_JOURNAL_SCHEMA_VERSION,
            actors: Vec::new(),
            evidence: Vec::new(),
            deltas: Vec::new(),
            conflicts: Vec::new(),
            applied_request_ids: Vec::new(),
            settled_agenda_keys: Vec::new(),
            revision: 0,
            last_error: None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TheaterMindActorSummaryItem {
    pub actor_id: String,
    pub canonical_name: String,
    #[serde(default)]
    pub aliases: Vec<String>,
    pub claim_count: usize,
    pub tension_count: usize,
    pub pending_event_count: usize,
    pub confirmed_event_count: usize,
    pub active_agenda_count: usize,
    pub locked_claim_count: usize,
    pub has_conflict: bool,
    pub revision: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_updated_node_id: Option<String>,
    #[serde(default)]
    pub ideology_domain_count: usize,
    #[serde(default)]
    pub has_eros_axis: bool,
    #[serde(default)]
    pub ideology_shift_count: usize,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TheaterMindJournalSummary {
    pub schema_version: u32,
    pub enabled: bool,
    pub template_id: String,
    pub journal_revision: u64,
    #[serde(default)]
    pub actors: Vec<TheaterMindActorSummaryItem>,
    pub total_conflicts: usize,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_error: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TheaterMindActorView {
    pub actor: TheaterMindActorRef,
    pub revision: u64,
    #[serde(default)]
    pub ideology: TheaterMindIdeologyState,
    #[serde(default)]
    pub claims: Vec<TheaterMindClaim>,
    #[serde(default)]
    pub beliefs: Vec<TheaterMindBelief>,
    #[serde(default)]
    pub interpretations: Vec<TheaterMindInterpretation>,
    #[serde(default)]
    pub events: Vec<TheaterMindEvent>,
    #[serde(default)]
    pub agendas: Vec<TheaterMindAgenda>,
    #[serde(default)]
    pub conflicts: Vec<TheaterMindConflictRecord>,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TheaterMindHistoryPage {
    pub session_id: String,
    pub leaf_id: String,
    pub director_mode: bool,
    pub journal_revision: u64,
    #[serde(default)]
    pub actors: Vec<TheaterMindActorSummaryItem>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub selected_actor_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub actor_view: Option<TheaterMindActorView>,
    #[serde(default)]
    pub evidence: Vec<TheaterMindEvidenceRef>,
    #[serde(default)]
    pub deltas: Vec<TheaterMindDelta>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub next_cursor: Option<usize>,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TheaterMindReviewResult {
    pub applied: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub conflict_reason: Option<String>,
    pub journal_revision: u64,
    pub actor_revision: u64,
    pub summary: TheaterMindJournalSummary,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub actor_view: Option<TheaterMindActorView>,
}

fn push_unique_string(target: &mut Vec<String>, item: String) {
    let trimmed = item.trim();
    if trimmed.is_empty() {
        return;
    }
    if !target.iter().any(|s| s == trimmed) {
        target.push(trimmed.to_string());
    }
}

fn merge_unique_strings(target: &mut Vec<String>, items: &[String]) {
    for item in items {
        push_unique_string(target, item.clone());
    }
}

fn truncate_unicode_chars(input: &str, max_chars: usize) -> String {
    if max_chars == 0 {
        return String::new();
    }
    let count = input.chars().count();
    if count <= max_chars {
        return input.to_string();
    }
    if max_chars == 1 {
        return "…".into();
    }
    let mut out: String = input.chars().take(max_chars - 1).collect();
    out.push('…');
    out
}

fn is_player_actor(actor: &TheaterMindActorRef, player_names: &[&str]) -> bool {
    let mut player_keys: HashSet<String> = HashSet::new();
    for &builtin in &["user", "{{user}}", "玩家", "主角(玩家)"] {
        let k = normalize_ontology_npc_key(builtin);
        if !k.is_empty() {
            player_keys.insert(k);
        }
    }
    for &name in player_names {
        let k = normalize_ontology_npc_key(name);
        if !k.is_empty() {
            player_keys.insert(k);
        }
    }

    let check = |s: &str| {
        let k = normalize_ontology_npc_key(s);
        !k.is_empty() && player_keys.contains(&k)
    };

    check(&actor.actor_id)
        || check(&actor.canonical_name)
        || actor.aliases.iter().any(|a| check(a))
}

fn collect_invalidated_evidence_ids(
    journal: &TheaterMindJournal,
    ancestor_set: &HashSet<&str>,
) -> HashSet<String> {
    let mut invalidated: HashSet<String> = journal
        .evidence
        .iter()
        .filter(|e| e.invalidated)
        .map(|e| e.id.clone())
        .collect();
    for delta in &journal.deltas {
        if !ancestor_set.contains(delta.node_id.as_str()) {
            continue;
        }
        for op in &delta.ops {
            if let TheaterMindDeltaOp::InvalidateEvidence { evidence_id, .. } = op {
                invalidated.insert(evidence_id.clone());
            }
        }
    }
    invalidated
}

fn extract_dropped_delta_ids(eligible_deltas: &[&TheaterMindDelta]) -> HashSet<String> {
    let mut dropped = HashSet::new();
    for delta in eligible_deltas {
        if delta.origin != "director" && delta.origin != "author" {
            continue;
        }
        for op in &delta.ops {
            if let TheaterMindDeltaOp::NoOp { reason: Some(r) } = op {
                if let Some(idx) = r.find(":drop=") {
                    let tail = &r[idx + ":drop=".len()..];
                    let drop_id = tail.split(':').next().unwrap_or("").trim();
                    if !drop_id.is_empty() {
                        dropped.insert(drop_id.to_string());
                    }
                }
            }
        }
    }
    dropped
}

/// Strictly branch-local replay of `TheaterMindJournal` along `ancestor_node_ids`.
///
/// - Applies ONLY deltas whose `node_id` is in `ancestor_node_ids` (in ancestor order).
/// - Enforces three-timestamp `MindEvent` semantics: a `Confirmed` event applies its
///   `before_claims -> after_claims` transition ONLY when `effective_from_node_id` is
///   present in `ancestor_node_ids`.
/// - Preserves `manual_lock` claims against subsequent non-director model ops.
/// - Excludes invalidated evidence from active support.
/// - Holds back conflicting deltas at `common_confirmed_revision` while unresolved conflicts exist.
/// - When `include_director_only == false`, strips `director_only` / `ImplicitHypothesis`
///   interpretations and unconfirmed `MindEvent` proposals so player views never leak spoilers.
pub fn replay_mind_journal_for_path(
    journal: &TheaterMindJournal,
    ancestor_node_ids: &[String],
    actor_id_filter: Option<&str>,
    include_director_only: bool,
) -> Vec<TheaterMindActorView> {
    let ancestor_order: HashMap<&str, usize> = ancestor_node_ids
        .iter()
        .enumerate()
        .map(|(i, id)| (id.as_str(), i))
        .collect();
    let ancestor_set: HashSet<&str> = ancestor_order.keys().copied().collect();

    let invalidated_evidence = collect_invalidated_evidence_ids(journal, &ancestor_set);

    // Collect and sort branch-local deltas in ancestor order, then revision, then insertion order.
    let mut eligible: Vec<(usize, usize, u64, &TheaterMindDelta)> = journal
        .deltas
        .iter()
        .enumerate()
        .filter_map(|(orig_idx, delta)| {
            let &anc_pos = ancestor_order.get(delta.node_id.as_str())?;
            Some((anc_pos, orig_idx, delta.revision, delta))
        })
        .collect();
    eligible.sort_by_key(|&(anc_pos, orig_idx, rev, _)| (anc_pos, rev, orig_idx));
    let eligible_refs: Vec<&TheaterMindDelta> = eligible.iter().map(|t| t.3).collect();

    let dropped_delta_ids = extract_dropped_delta_ids(&eligible_refs);

    // Compute held-back deltas and revision caps from unresolved sync conflicts.
    let mut held_delta_ids: HashSet<&str> = HashSet::new();
    let mut unresolved_cap_by_actor: HashMap<&str, u64> = HashMap::new();
    for conflict in &journal.conflicts {
        if conflict.resolved {
            continue;
        }
        held_delta_ids.insert(conflict.local_delta_id.as_str());
        held_delta_ids.insert(conflict.remote_delta_id.as_str());
        unresolved_cap_by_actor
            .entry(conflict.actor_id.as_str())
            .and_modify(|cap| *cap = (*cap).min(conflict.common_confirmed_revision))
            .or_insert(conflict.common_confirmed_revision);
    }

    let mut out = Vec::new();
    for actor in &journal.actors {
        if let Some(filter_id) = actor_id_filter {
            if actor.actor_id != filter_id {
                continue;
            }
        }

        let mut actor_revision: u64 = 0;
        let mut ideology = TheaterMindIdeologyState::default();
        let mut claims: Vec<TheaterMindClaim> = Vec::new();
        let mut beliefs: Vec<TheaterMindBelief> = Vec::new();
        let mut interpretations: Vec<TheaterMindInterpretation> = Vec::new();
        let mut events: Vec<TheaterMindEvent> = Vec::new();
        let mut agendas: Vec<TheaterMindAgenda> = Vec::new();

        enum PriorIdeologySnapshot {
            Domain(TheaterMindAxis, TheaterIdeologyDomainState),
            Eros(TheaterMindErosAxis),
        }
        let mut shift_snapshots: HashMap<String, PriorIdeologySnapshot> = HashMap::new();

        let mut claim_had_evidence: HashMap<String, bool> = HashMap::new();
        let mut interp_had_support: HashMap<String, bool> = HashMap::new();
        let mut event_deactivated_claims: HashMap<String, Vec<String>> = HashMap::new();

        let conflict_cap = unresolved_cap_by_actor.get(actor.actor_id.as_str()).copied();

        for &delta in &eligible_refs {
            if delta.actor_id != actor.actor_id {
                continue;
            }
            if dropped_delta_ids.contains(delta.id.as_str()) {
                continue;
            }
            if held_delta_ids.contains(delta.id.as_str()) {
                continue;
            }
            if let Some(cap) = conflict_cap {
                if delta.base_revision >= cap && delta.revision > cap {
                    continue;
                }
            }

            let is_director = delta.origin == "director" || delta.origin == "author";
            actor_revision = actor_revision.max(delta.revision);

            for op in &delta.ops {
                match op {
                    TheaterMindDeltaOp::RecordObservation {
                        claim_id,
                        axis,
                        target_id,
                        conditions,
                        text,
                        basis,
                        evidence_ids,
                        stability,
                        resistance_factors,
                    } => {
                        if let Some(existing) = claims.iter_mut().find(|c| c.id == *claim_id) {
                            if existing.manual_lock && !is_director {
                                continue;
                            }
                            existing.axis = *axis;
                            existing.target_id = target_id.clone();
                            existing.conditions = conditions.clone();
                            existing.text = text.clone();
                            existing.basis = basis.clone();
                            merge_unique_strings(&mut existing.evidence_ids, evidence_ids);
                            existing.stability = *stability;
                            merge_unique_strings(
                                &mut existing.resistance_factors,
                                resistance_factors,
                            );
                            existing.revision = delta.revision;
                            existing.active = true;
                            if !existing.evidence_ids.is_empty() {
                                claim_had_evidence.insert(claim_id.clone(), true);
                            }
                        } else {
                            let had_ev = !evidence_ids.is_empty();
                            claim_had_evidence.insert(claim_id.clone(), had_ev);
                            claims.push(TheaterMindClaim {
                                id: claim_id.clone(),
                                axis: *axis,
                                actor_id: actor.actor_id.clone(),
                                target_id: target_id.clone(),
                                conditions: conditions.clone(),
                                text: text.clone(),
                                basis: basis.clone(),
                                evidence_ids: evidence_ids.clone(),
                                stability: *stability,
                                resistance_factors: resistance_factors.clone(),
                                unresolved_counterexamples: Vec::new(),
                                manual_lock: false,
                                locked_by: None,
                                revision: delta.revision,
                                active: true,
                            });
                        }
                    }
                    TheaterMindDeltaOp::RecordTension {
                        claim_id,
                        counterexample,
                        evidence_ids,
                        resistance_factor,
                    } => {
                        if let Some(existing) = claims.iter_mut().find(|c| c.id == *claim_id) {
                            if existing.manual_lock && !is_director {
                                continue;
                            }
                            push_unique_string(
                                &mut existing.unresolved_counterexamples,
                                counterexample.clone(),
                            );
                            merge_unique_strings(&mut existing.evidence_ids, evidence_ids);
                            if let Some(rf) = resistance_factor {
                                push_unique_string(&mut existing.resistance_factors, rf.clone());
                            }
                            existing.revision = delta.revision;
                        } else {
                            let mut rf_list = Vec::new();
                            if let Some(rf) = resistance_factor {
                                push_unique_string(&mut rf_list, rf.clone());
                            }
                            let had_ev = !evidence_ids.is_empty();
                            claim_had_evidence.insert(claim_id.clone(), had_ev);
                            claims.push(TheaterMindClaim {
                                id: claim_id.clone(),
                                axis: TheaterMindAxis::Epistemology,
                                actor_id: actor.actor_id.clone(),
                                target_id: None,
                                conditions: None,
                                text: counterexample.clone(),
                                basis: "open_tension".into(),
                                evidence_ids: evidence_ids.clone(),
                                stability: TheaterMindStabilityKind::Tentative,
                                resistance_factors: rf_list,
                                unresolved_counterexamples: vec![counterexample.clone()],
                                manual_lock: false,
                                locked_by: None,
                                revision: delta.revision,
                                active: true,
                            });
                        }
                    }
                    TheaterMindDeltaOp::ProposeInterpretation {
                        interpretation_id,
                        hypothesis,
                        alternatives,
                        support_evidence_ids,
                        counter_evidence_ids,
                        awareness,
                        director_only,
                    } => {
                        let effective_director_only = *director_only
                            || *awareness == TheaterMindAwarenessKind::ImplicitHypothesis;
                        if !support_evidence_ids.is_empty() {
                            interp_had_support.insert(interpretation_id.clone(), true);
                        }
                        if let Some(existing) = interpretations
                            .iter_mut()
                            .find(|i| i.id == *interpretation_id)
                        {
                            existing.hypothesis = hypothesis.clone();
                            existing.alternatives = alternatives.clone();
                            existing.support_evidence_ids = support_evidence_ids.clone();
                            existing.counter_evidence_ids = counter_evidence_ids.clone();
                            existing.awareness = *awareness;
                            existing.director_only = effective_director_only;
                        } else {
                            interpretations.push(TheaterMindInterpretation {
                                id: interpretation_id.clone(),
                                actor_id: actor.actor_id.clone(),
                                hypothesis: hypothesis.clone(),
                                alternatives: alternatives.clone(),
                                support_evidence_ids: support_evidence_ids.clone(),
                                counter_evidence_ids: counter_evidence_ids.clone(),
                                awareness: *awareness,
                                director_only: effective_director_only,
                            });
                        }
                    }
                    TheaterMindDeltaOp::RecordBelief {
                        belief_id,
                        fact_ref,
                        level,
                        believed_detail,
                        open_question,
                        source,
                        evidence_ids: _,
                        supersedes_belief_id,
                    } => {
                        if let Some(old_id) = supersedes_belief_id {
                            if let Some(old) = beliefs.iter_mut().find(|b| b.id == *old_id) {
                                old.superseded_by = Some(belief_id.clone());
                            }
                        }
                        for existing in &mut beliefs {
                            if existing.fact_ref == *fact_ref
                                && existing.id != *belief_id
                                && existing.superseded_by.is_none()
                            {
                                existing.superseded_by = Some(belief_id.clone());
                            }
                        }
                        if let Some(existing) = beliefs.iter_mut().find(|b| b.id == *belief_id) {
                            existing.fact_ref = fact_ref.clone();
                            existing.level = *level;
                            existing.believed_detail = believed_detail.clone();
                            existing.open_question = open_question.clone();
                            existing.source = source.clone();
                            existing.as_of_node_id = delta.node_id.clone();
                            existing.superseded_by = None;
                        } else {
                            beliefs.push(TheaterMindBelief {
                                id: belief_id.clone(),
                                fact_ref: fact_ref.clone(),
                                actor_id: actor.actor_id.clone(),
                                level: *level,
                                believed_detail: believed_detail.clone(),
                                open_question: open_question.clone(),
                                source: source.clone(),
                                as_of_node_id: delta.node_id.clone(),
                                superseded_by: None,
                            });
                        }
                    }
                    TheaterMindDeltaOp::SuggestAction {
                        agenda_id,
                        target_ids,
                        intent,
                        preconditions,
                        authority,
                        time_window,
                        story_deadline,
                        status,
                        evidence_ids: _,
                        disclosed_to,
                    } => {
                        let safe_status = if delta.origin == "analyzer"
                            && matches!(
                                status,
                                TheaterMindAgendaStatus::Outcome | TheaterMindAgendaStatus::Action
                            ) {
                            TheaterMindAgendaStatus::Intent
                        } else {
                            *status
                        };
                        if let Some(existing) = agendas.iter_mut().find(|a| a.id == *agenda_id) {
                            existing.target_ids = target_ids.clone();
                            existing.intent = intent.clone();
                            existing.preconditions = preconditions.clone();
                            existing.authority = authority.clone();
                            existing.time_window = time_window.clone();
                            existing.story_deadline = story_deadline.clone();
                            if !matches!(existing.status, TheaterMindAgendaStatus::Outcome) {
                                existing.status = safe_status;
                            }
                            merge_unique_strings(&mut existing.disclosed_to, disclosed_to);
                        } else {
                            agendas.push(TheaterMindAgenda {
                                id: agenda_id.clone(),
                                owner_id: actor.actor_id.clone(),
                                target_ids: target_ids.clone(),
                                intent: intent.clone(),
                                preconditions: preconditions.clone(),
                                authority: authority.clone(),
                                time_window: time_window.clone(),
                                story_deadline: story_deadline.clone(),
                                status: safe_status,
                                outcome_ref: None,
                                settled_key: None,
                                disclosed_to: disclosed_to.clone(),
                            });
                        }
                    }
                    TheaterMindDeltaOp::ProposeEvent {
                        event_id,
                        origin_node_ids,
                        recognized_at_node_id,
                        before_claims,
                        after_claims,
                        retained_claims,
                        reinterprets_evidence_ids,
                        failing_assumption,
                        distinguishing_choice,
                    } => {
                        if let Some(existing) = events.iter_mut().find(|e| e.id == *event_id) {
                            if !is_director
                                && !matches!(
                                    existing.status,
                                    TheaterMindEventStatus::Proposed
                                        | TheaterMindEventStatus::NeedsReview
                                )
                            {
                                continue;
                            }
                            existing.origin_node_ids = origin_node_ids.clone();
                            existing.recognized_at_node_id = recognized_at_node_id
                                .clone()
                                .or_else(|| Some(delta.node_id.clone()));
                            existing.before_claims = before_claims.clone();
                            existing.after_claims = after_claims.clone();
                            existing.retained_claims = retained_claims.clone();
                            existing.reinterprets_evidence_ids = reinterprets_evidence_ids.clone();
                            existing.failing_assumption = failing_assumption.clone();
                            existing.distinguishing_choice = distinguishing_choice.clone();
                            existing.revision = delta.revision;
                        } else {
                            events.push(TheaterMindEvent {
                                id: event_id.clone(),
                                actor_id: actor.actor_id.clone(),
                                origin_node_ids: origin_node_ids.clone(),
                                recognized_at_node_id: recognized_at_node_id
                                    .clone()
                                    .or_else(|| Some(delta.node_id.clone())),
                                effective_from_node_id: None,
                                before_claims: before_claims.clone(),
                                after_claims: after_claims.clone(),
                                retained_claims: retained_claims.clone(),
                                reinterprets_evidence_ids: reinterprets_evidence_ids.clone(),
                                failing_assumption: failing_assumption.clone(),
                                distinguishing_choice: distinguishing_choice.clone(),
                                status: TheaterMindEventStatus::Proposed,
                                status_reason: None,
                                revision: delta.revision,
                            });
                        }
                    }
                    TheaterMindDeltaOp::ManualEditClaim {
                        claim_id,
                        axis,
                        text,
                        stability,
                        lock,
                        locked_by,
                    } => {
                        if !is_director {
                            continue;
                        }
                        if let Some(existing) = claims.iter_mut().find(|c| c.id == *claim_id) {
                            if let Some(ax) = axis {
                                existing.axis = *ax;
                            }
                            existing.text = text.clone();
                            if let Some(st) = stability {
                                existing.stability = *st;
                            }
                            existing.manual_lock = *lock;
                            existing.locked_by = if *lock {
                                locked_by.clone().or_else(|| Some("director".into()))
                            } else {
                                None
                            };
                            existing.revision = delta.revision;
                            existing.active = true;
                        } else {
                            claims.push(TheaterMindClaim {
                                id: claim_id.clone(),
                                axis: axis.unwrap_or(TheaterMindAxis::Ontology),
                                actor_id: actor.actor_id.clone(),
                                target_id: None,
                                conditions: None,
                                text: text.clone(),
                                basis: "manual_edit".into(),
                                evidence_ids: Vec::new(),
                                stability: stability
                                    .unwrap_or(TheaterMindStabilityKind::AuthorFixed),
                                resistance_factors: Vec::new(),
                                unresolved_counterexamples: Vec::new(),
                                manual_lock: *lock,
                                locked_by: if *lock {
                                    locked_by.clone().or_else(|| Some("director".into()))
                                } else {
                                    None
                                },
                                revision: delta.revision,
                                active: true,
                            });
                        }
                    }
                    TheaterMindDeltaOp::DirectorSetClaimLock {
                        claim_id,
                        locked,
                        locked_by,
                    } => {
                        if !is_director {
                            continue;
                        }
                        if let Some(existing) = claims.iter_mut().find(|c| c.id == *claim_id) {
                            existing.manual_lock = *locked;
                            existing.locked_by = if *locked {
                                locked_by.clone().or_else(|| Some("director".into()))
                            } else {
                                None
                            };
                            existing.revision = delta.revision;
                        }
                    }
                    TheaterMindDeltaOp::DirectorConfirmEvent {
                        event_id,
                        effective_from_node_id,
                        reason,
                    } => {
                        if !is_director {
                            continue;
                        }
                        let Some(ev_idx) = events.iter().position(|e| e.id == *event_id) else {
                            continue;
                        };
                        events[ev_idx].status = TheaterMindEventStatus::Confirmed;
                        events[ev_idx].effective_from_node_id =
                            Some(effective_from_node_id.clone());
                        events[ev_idx].status_reason = reason.clone();
                        events[ev_idx].revision = delta.revision;

                        // Three-timestamp gate: claim revision takes effect ONLY when
                        // `effective_from_node_id` lies on the replayed ancestor path.
                        if ancestor_set.contains(effective_from_node_id.as_str()) {
                            let before_list = events[ev_idx].before_claims.clone();
                            let after_list = events[ev_idx].after_claims.clone();
                            let retained_list = events[ev_idx].retained_claims.clone();
                            let ev_refs = events[ev_idx].reinterprets_evidence_ids.clone();

                            let mut deactivated = Vec::new();
                            for claim in &mut claims {
                                if claim.manual_lock {
                                    continue;
                                }
                                let is_retained = retained_list
                                    .iter()
                                    .any(|r| r == &claim.id || r == &claim.text);
                                if is_retained {
                                    claim.active = true;
                                    continue;
                                }
                                let is_before = before_list
                                    .iter()
                                    .any(|b| b == &claim.id || b == &claim.text);
                                if is_before && claim.active {
                                    claim.active = false;
                                    claim.revision = delta.revision;
                                    deactivated.push(claim.id.clone());
                                }
                            }
                            event_deactivated_claims.insert(event_id.clone(), deactivated);

                            for (idx, after) in after_list.iter().enumerate() {
                                if let Some(existing) =
                                    claims.iter_mut().find(|c| c.id == *after)
                                {
                                    if !existing.manual_lock {
                                        existing.active = true;
                                        existing.revision = delta.revision;
                                    }
                                } else {
                                    let synth_id = format!("evt:{event_id}:after:{idx}");
                                    if let Some(existing) =
                                        claims.iter_mut().find(|c| c.id == synth_id)
                                    {
                                        if !existing.manual_lock {
                                            existing.text = after.clone();
                                            existing.active = true;
                                            existing.revision = delta.revision;
                                        }
                                    } else {
                                        claims.push(TheaterMindClaim {
                                            id: synth_id,
                                            axis: TheaterMindAxis::Ontology,
                                            actor_id: actor.actor_id.clone(),
                                            target_id: None,
                                            conditions: None,
                                            text: after.clone(),
                                            basis: format!("confirmed_event:{event_id}"),
                                            evidence_ids: ev_refs.clone(),
                                            stability: TheaterMindStabilityKind::IdentityBound,
                                            resistance_factors: Vec::new(),
                                            unresolved_counterexamples: Vec::new(),
                                            manual_lock: false,
                                            locked_by: None,
                                            revision: delta.revision,
                                            active: true,
                                        });
                                    }
                                }
                            }
                        }
                    }
                    TheaterMindDeltaOp::DirectorRejectEvent { event_id, reason } => {
                        if !is_director {
                            continue;
                        }
                        if let Some(ev) = events.iter_mut().find(|e| e.id == *event_id) {
                            ev.status = TheaterMindEventStatus::Rejected;
                            ev.status_reason = reason.clone();
                            ev.revision = delta.revision;
                        }
                    }
                    TheaterMindDeltaOp::DirectorWithdrawEvent { event_id, reason } => {
                        if !is_director {
                            continue;
                        }
                        if let Some(ev) = events.iter_mut().find(|e| e.id == *event_id) {
                            ev.status = TheaterMindEventStatus::Withdrawn;
                            ev.status_reason = reason.clone();
                            ev.revision = delta.revision;
                            let synth_prefix = format!("evt:{event_id}:after:");
                            let after_ids = ev.after_claims.clone();
                            for claim in &mut claims {
                                if claim.manual_lock {
                                    continue;
                                }
                                if claim.id.starts_with(&synth_prefix)
                                    || after_ids.iter().any(|a| a == &claim.id)
                                {
                                    claim.active = false;
                                    claim.revision = delta.revision;
                                }
                            }
                            if let Some(restored) = event_deactivated_claims.remove(event_id) {
                                for cid in restored {
                                    if let Some(claim) =
                                        claims.iter_mut().find(|c| c.id == cid)
                                    {
                                        if !claim.manual_lock {
                                            claim.active = true;
                                            claim.revision = delta.revision;
                                        }
                                    }
                                }
                            }
                        }
                    }
                    TheaterMindDeltaOp::SettleAgenda {
                        agenda_id,
                        status,
                        outcome_ref,
                        settled_key,
                        disclosed_to,
                    } => {
                        if delta.origin == "analyzer" {
                            continue;
                        }
                        if let Some(existing) = agendas.iter_mut().find(|a| a.id == *agenda_id) {
                            existing.status = *status;
                            existing.outcome_ref = outcome_ref.clone();
                            existing.settled_key = Some(settled_key.clone());
                            merge_unique_strings(&mut existing.disclosed_to, disclosed_to);
                        }
                    }
                    TheaterMindDeltaOp::UpdateIdeologyDomain {
                        axis,
                        tension,
                        tension_patch,
                        foundation,
                        anchor_or_boundary,
                        fissure_or_tension,
                        causal_loop,
                        failing_premise,
                        shift_summary,
                        evidence_ids,
                    } => {
                        // Lock check MUST precede `causal_loop` and all state writes (M02).
                        let prev_snapshot = ideology.domain_ref(*axis).cloned();
                        if prev_snapshot.as_ref().is_some_and(|e| e.manual_lock) && !is_director {
                            continue;
                        }
                        let is_analyzer_origin = delta.origin == "analyzer";
                        if let Some(loop_text) = causal_loop
                            .as_deref()
                            .map(str::trim)
                            .filter(|s| !s.is_empty())
                        {
                            // Prevent analyzer causal_loop updates from bypassing any actor-level domain lock.
                            let locked_blocks_loop = !is_director
                                && ideology.locked_domain_count() > 0
                                && !ideology.causal_loop.trim().is_empty();
                            if !locked_blocks_loop {
                                ideology.causal_loop = loop_text.to_string();
                            }
                        }

                        // Patch-safe merge: preserve established slots on blank inputs, and for ordinary
                        // analyzer updates preserve established core `foundation` & `primary` pole
                        // BEFORE calling `.normalized()` so a rejected primary flip never clears `pulling`.
                        let norm_tension = match (&prev_snapshot, tension_patch) {
                            (Some(existing), Some(patch)) if is_analyzer_origin => {
                                TheaterIdeologyTensionPatch {
                                    primary: None,
                                    pulling: patch.pulling,
                                    motion: patch.motion,
                                }
                                .apply_to(existing.tension)
                            }
                            (Some(existing), Some(patch)) => patch.apply_to(existing.tension),
                            (None, Some(patch)) => {
                                patch.apply_to(TheaterIdeologyTension::default())
                            }
                            (Some(existing), None) if is_analyzer_origin => {
                                TheaterIdeologyTension {
                                    primary: existing.tension.primary,
                                    pulling: tension.pulling,
                                    motion: tension.motion,
                                }
                                .normalized()
                            }
                            (_, None) => tension.normalized(),
                        };

                        let merged_foundation = match &prev_snapshot {
                            Some(existing)
                                if is_analyzer_origin && !existing.foundation.trim().is_empty() =>
                            {
                                existing.foundation.clone()
                            }
                            Some(existing) if foundation.trim().is_empty() => {
                                existing.foundation.clone()
                            }
                            _ => foundation.trim().to_string(),
                        };
                        let merged_anchor = match &prev_snapshot {
                            Some(existing) if anchor_or_boundary.trim().is_empty() => {
                                existing.anchor_or_boundary.clone()
                            }
                            _ => anchor_or_boundary.trim().to_string(),
                        };
                        let merged_fissure = match &prev_snapshot {
                            Some(existing) if fissure_or_tension.trim().is_empty() => {
                                existing.fissure_or_tension.clone()
                            }
                            _ => fissure_or_tension.trim().to_string(),
                        };
                        let mut merged_ev = prev_snapshot
                            .as_ref()
                            .map(|e| {
                                e.evidence_ids
                                    .iter()
                                    .filter(|id| !invalidated_evidence.contains(id.as_str()))
                                    .cloned()
                                    .collect::<Vec<_>>()
                            })
                            .unwrap_or_default();
                        merge_unique_strings(&mut merged_ev, evidence_ids);

                        if let Some(ref existing) = prev_snapshot {
                            let tension_changed = existing.tension != norm_tension;
                            let has_explicit_shift = failing_premise
                                .as_deref()
                                .map(str::trim)
                                .is_some_and(|s| !s.is_empty())
                                || shift_summary
                                    .as_deref()
                                    .map(str::trim)
                                    .is_some_and(|s| !s.is_empty());
                            if tension_changed || has_explicit_shift {
                                let shift_id = format!("shift:{}:{}", delta.id, axis.as_key());
                                shift_snapshots.insert(
                                    shift_id.clone(),
                                    PriorIdeologySnapshot::Domain(*axis, existing.clone()),
                                );
                                let summary_text = shift_summary
                                    .as_deref()
                                    .map(str::trim)
                                    .filter(|s| !s.is_empty())
                                    .map(ToOwned::to_owned)
                                    .unwrap_or_else(|| {
                                        format!(
                                            "{} → {}",
                                            existing.tension.format_vector_zh(),
                                            norm_tension.format_vector_zh()
                                        )
                                    });
                                ideology.shifts.push(TheaterMindIdeologyShift {
                                    id: shift_id,
                                    target_domain: axis.as_key().to_string(),
                                    node_id: delta.node_id.clone(),
                                    revision: delta.revision,
                                    from_tension: existing.tension,
                                    to_tension: norm_tension,
                                    failing_premise: failing_premise
                                        .as_deref()
                                        .map(str::trim)
                                        .unwrap_or("")
                                        .to_string(),
                                    summary: summary_text,
                                    evidence_ids: evidence_ids.clone(),
                                    reverted: false,
                                });
                            }
                        }
                        let preserved_lock = prev_snapshot.as_ref().is_some_and(|e| e.manual_lock);
                        let preserved_locked_by =
                            prev_snapshot.as_ref().and_then(|e| e.locked_by.clone());
                        *ideology.domain_mut(*axis) = Some(TheaterIdeologyDomainState {
                            axis: *axis,
                            tension: norm_tension,
                            foundation: merged_foundation,
                            anchor_or_boundary: merged_anchor,
                            fissure_or_tension: merged_fissure,
                            evidence_ids: merged_ev,
                            manual_lock: preserved_lock,
                            locked_by: preserved_locked_by,
                            revision: delta.revision,
                            updated_at_node_id: Some(delta.node_id.clone()),
                        });
                    }
                    TheaterMindDeltaOp::UpdateErosAxis {
                        tension,
                        tension_patch,
                        love_vs_lust_split,
                        desire_vs_jouissance,
                        intimacy_taboo_and_trigger,
                        failing_premise,
                        shift_summary,
                        evidence_ids,
                    } => {
                        let prev_eros = ideology.eros.clone();
                        if prev_eros.as_ref().is_some_and(|e| e.manual_lock) && !is_director {
                            continue;
                        }
                        let norm_tension = match (&prev_eros, tension_patch) {
                            (Some(existing), Some(patch)) => patch.apply_to(existing.tension),
                            (None, Some(patch)) => {
                                patch.apply_to(TheaterIdeologyTension::default())
                            }
                            (_, None) => tension.normalized(),
                        };
                        let merged_split = match &prev_eros {
                            Some(existing) if love_vs_lust_split.trim().is_empty() => {
                                existing.love_vs_lust_split.clone()
                            }
                            _ => love_vs_lust_split.trim().to_string(),
                        };
                        let merged_desire = match &prev_eros {
                            Some(existing) if desire_vs_jouissance.trim().is_empty() => {
                                existing.desire_vs_jouissance.clone()
                            }
                            _ => desire_vs_jouissance.trim().to_string(),
                        };
                        let merged_taboo = match &prev_eros {
                            Some(existing) if intimacy_taboo_and_trigger.trim().is_empty() => {
                                existing.intimacy_taboo_and_trigger.clone()
                            }
                            _ => intimacy_taboo_and_trigger.trim().to_string(),
                        };
                        let mut merged_ev = prev_eros
                            .as_ref()
                            .map(|e| {
                                e.evidence_ids
                                    .iter()
                                    .filter(|id| !invalidated_evidence.contains(id.as_str()))
                                    .cloned()
                                    .collect::<Vec<_>>()
                            })
                            .unwrap_or_default();
                        merge_unique_strings(&mut merged_ev, evidence_ids);

                        if let Some(ref existing) = prev_eros {
                            let tension_changed = existing.tension != norm_tension;
                            let has_explicit_shift = failing_premise
                                .as_deref()
                                .map(str::trim)
                                .is_some_and(|s| !s.is_empty())
                                || shift_summary
                                    .as_deref()
                                    .map(str::trim)
                                    .is_some_and(|s| !s.is_empty());
                            if tension_changed || has_explicit_shift {
                                let shift_id = format!("shift:{}:eros", delta.id);
                                shift_snapshots.insert(
                                    shift_id.clone(),
                                    PriorIdeologySnapshot::Eros(existing.clone()),
                                );
                                let summary_text = shift_summary
                                    .as_deref()
                                    .map(str::trim)
                                    .filter(|s| !s.is_empty())
                                    .map(ToOwned::to_owned)
                                    .unwrap_or_else(|| {
                                        format!(
                                            "{} → {}",
                                            existing.tension.format_vector_zh(),
                                            norm_tension.format_vector_zh()
                                        )
                                    });
                                ideology.shifts.push(TheaterMindIdeologyShift {
                                    id: shift_id,
                                    target_domain: "eros".to_string(),
                                    node_id: delta.node_id.clone(),
                                    revision: delta.revision,
                                    from_tension: existing.tension,
                                    to_tension: norm_tension,
                                    failing_premise: failing_premise
                                        .as_deref()
                                        .map(str::trim)
                                        .unwrap_or("")
                                        .to_string(),
                                    summary: summary_text,
                                    evidence_ids: evidence_ids.clone(),
                                    reverted: false,
                                });
                            }
                        }
                        let preserved_lock = prev_eros.as_ref().is_some_and(|e| e.manual_lock);
                        let preserved_locked_by =
                            prev_eros.as_ref().and_then(|e| e.locked_by.clone());
                        ideology.eros = Some(TheaterMindErosAxis {
                            tension: norm_tension,
                            love_vs_lust_split: merged_split,
                            desire_vs_jouissance: merged_desire,
                            intimacy_taboo_and_trigger: merged_taboo,
                            evidence_ids: merged_ev,
                            manual_lock: preserved_lock,
                            locked_by: preserved_locked_by,
                            revision: delta.revision,
                            updated_at_node_id: Some(delta.node_id.clone()),
                        });
                    }
                    TheaterMindDeltaOp::DirectorSetIdeologyLock {
                        target_domain,
                        locked,
                        locked_by,
                    } => {
                        if !is_director {
                            continue;
                        }
                        let locker = if *locked {
                            locked_by.clone().or_else(|| Some("director".into()))
                        } else {
                            None
                        };
                        match target_domain.trim().to_ascii_lowercase().as_str() {
                            "fieldology" | "field" => {
                                if let Some(d) = ideology.fieldology.as_mut() {
                                    d.manual_lock = *locked;
                                    d.locked_by = locker;
                                    d.revision = delta.revision;
                                }
                            }
                            "ontology" => {
                                if let Some(d) = ideology.ontology.as_mut() {
                                    d.manual_lock = *locked;
                                    d.locked_by = locker;
                                    d.revision = delta.revision;
                                }
                            }
                            "epistemology" => {
                                if let Some(d) = ideology.epistemology.as_mut() {
                                    d.manual_lock = *locked;
                                    d.locked_by = locker;
                                    d.revision = delta.revision;
                                }
                            }
                            "teleology" => {
                                if let Some(d) = ideology.teleology.as_mut() {
                                    d.manual_lock = *locked;
                                    d.locked_by = locker;
                                    d.revision = delta.revision;
                                }
                            }
                            "eros" => {
                                if let Some(e) = ideology.eros.as_mut() {
                                    e.manual_lock = *locked;
                                    e.locked_by = locker;
                                    e.revision = delta.revision;
                                }
                            }
                            _ => {}
                        }
                    }
                    TheaterMindDeltaOp::DirectorEditIdeologyDomain {
                        target_domain,
                        tension,
                        field1,
                        field2,
                        field3,
                        causal_loop,
                        lock,
                        locked_by,
                    } => {
                        if !is_director {
                            continue;
                        }
                        if let Some(loop_text) = causal_loop
                            .as_deref()
                            .map(str::trim)
                            .filter(|s| !s.is_empty())
                        {
                            ideology.causal_loop = loop_text.to_string();
                        }
                        let locker = if *lock {
                            locked_by.clone().or_else(|| Some("director".into()))
                        } else {
                            None
                        };
                        match target_domain.trim().to_ascii_lowercase().as_str() {
                            "fieldology" | "field" | "ontology" | "epistemology" | "teleology" => {
                                let axis = match target_domain.trim().to_ascii_lowercase().as_str() {
                                    "fieldology" | "field" => TheaterMindAxis::Field,
                                    "ontology" => TheaterMindAxis::Ontology,
                                    "epistemology" => TheaterMindAxis::Epistemology,
                                    _ => TheaterMindAxis::Teleology,
                                };
                                let slot = ideology.domain_mut(axis);
                                let prev_tension = slot
                                    .as_ref()
                                    .map(|d| d.tension)
                                    .unwrap_or_default();
                                let prev_ev = slot
                                    .as_ref()
                                    .map(|d| d.evidence_ids.clone())
                                    .unwrap_or_default();
                                *slot = Some(TheaterIdeologyDomainState {
                                    axis,
                                    tension: tension.unwrap_or(prev_tension).normalized(),
                                    foundation: field1.trim().to_string(),
                                    anchor_or_boundary: field2.trim().to_string(),
                                    fissure_or_tension: field3.trim().to_string(),
                                    evidence_ids: prev_ev,
                                    manual_lock: *lock,
                                    locked_by: locker,
                                    revision: delta.revision,
                                    updated_at_node_id: Some(delta.node_id.clone()),
                                });
                            }
                            "eros" => {
                                let prev_tension = ideology
                                    .eros
                                    .as_ref()
                                    .map(|e| e.tension)
                                    .unwrap_or_default();
                                let prev_ev = ideology
                                    .eros
                                    .as_ref()
                                    .map(|e| e.evidence_ids.clone())
                                    .unwrap_or_default();
                                ideology.eros = Some(TheaterMindErosAxis {
                                    tension: tension.unwrap_or(prev_tension).normalized(),
                                    love_vs_lust_split: field1.trim().to_string(),
                                    desire_vs_jouissance: field2.trim().to_string(),
                                    intimacy_taboo_and_trigger: field3.trim().to_string(),
                                    evidence_ids: prev_ev,
                                    manual_lock: *lock,
                                    locked_by: locker,
                                    revision: delta.revision,
                                    updated_at_node_id: Some(delta.node_id.clone()),
                                });
                            }
                            _ => {}
                        }
                    }
                    TheaterMindDeltaOp::DirectorRevertIdeologyShift { shift_id, .. } => {
                        if !is_director {
                            continue;
                        }
                        if let Some(shift) =
                            ideology.shifts.iter_mut().find(|s| s.id == *shift_id)
                        {
                            shift.reverted = true;
                        }
                        if let Some(prior) = shift_snapshots.remove(shift_id) {
                            match prior {
                                PriorIdeologySnapshot::Domain(axis, mut prev) => {
                                    prev.revision = delta.revision;
                                    *ideology.domain_mut(axis) = Some(prev);
                                }
                                PriorIdeologySnapshot::Eros(mut prev) => {
                                    prev.revision = delta.revision;
                                    ideology.eros = Some(prev);
                                }
                            }
                        }
                    }
                    TheaterMindDeltaOp::InvalidateEvidence { .. }
                    | TheaterMindDeltaOp::NoOp { .. } => {}
                }
            }
        }

        // Post-pass 1: exclude invalidated evidence from active support.
        for claim in &mut claims {
            claim
                .evidence_ids
                .retain(|id| !invalidated_evidence.contains(id));
            let had_ev = claim_had_evidence.get(&claim.id).copied().unwrap_or(false);
            if had_ev
                && claim.evidence_ids.is_empty()
                && !claim.manual_lock
                && claim.stability != TheaterMindStabilityKind::AuthorFixed
            {
                claim.active = false;
            }
        }
        for interp in &mut interpretations {
            interp
                .support_evidence_ids
                .retain(|id| !invalidated_evidence.contains(id));
            interp
                .counter_evidence_ids
                .retain(|id| !invalidated_evidence.contains(id));
        }
        interpretations.retain(|interp| {
            let had_support = interp_had_support.get(&interp.id).copied().unwrap_or(false);
            !(had_support && interp.support_evidence_ids.is_empty())
        });
        for ev in &mut events {
            ev.reinterprets_evidence_ids
                .retain(|id| !invalidated_evidence.contains(id));
        }

        // Post-pass 2: Player-view vs Director-view visibility boundary.
        if !include_director_only {
            interpretations.retain(|interp| {
                !interp.director_only
                    && interp.awareness != TheaterMindAwarenessKind::ImplicitHypothesis
            });
            events.retain(|ev| {
                ev.status == TheaterMindEventStatus::Confirmed
                    && ev
                        .effective_from_node_id
                        .as_deref()
                        .is_some_and(|eff| ancestor_set.contains(eff))
            });
        }

        let actor_conflicts: Vec<TheaterMindConflictRecord> = if include_director_only {
            journal
                .conflicts
                .iter()
                .filter(|c| c.actor_id == actor.actor_id && !c.resolved)
                .cloned()
                .collect()
        } else {
            Vec::new()
        };

        for domain in [
            &mut ideology.fieldology,
            &mut ideology.ontology,
            &mut ideology.epistemology,
            &mut ideology.teleology,
        ] {
            if let Some(d) = domain.as_mut() {
                d.evidence_ids
                    .retain(|id| !invalidated_evidence.contains(id));
            }
        }
        if let Some(e) = ideology.eros.as_mut() {
            e.evidence_ids
                .retain(|id| !invalidated_evidence.contains(id));
        }
        for shift in &mut ideology.shifts {
            shift
                .evidence_ids
                .retain(|id| !invalidated_evidence.contains(id));
        }

        out.push(TheaterMindActorView {
            actor: actor.clone(),
            revision: actor_revision,
            ideology,
            claims,
            beliefs,
            interpretations,
            events,
            agendas,
            conflicts: actor_conflicts,
        });
    }

    out
}

/// Build lightweight IPC summary for `TheaterSessionIpcRef.mindJournalSummary`.
pub fn build_mind_journal_summary(
    journal: Option<&TheaterMindJournal>,
    enabled: bool,
    template_id: &str,
    ancestor_node_ids: &[String],
) -> TheaterMindJournalSummary {
    let Some(journal) = journal else {
        return TheaterMindJournalSummary {
            schema_version: THEATER_MIND_JOURNAL_SCHEMA_VERSION,
            enabled,
            template_id: template_id.to_string(),
            journal_revision: 0,
            actors: Vec::new(),
            total_conflicts: 0,
            last_error: None,
        };
    };

    let ancestor_order: HashMap<&str, usize> = ancestor_node_ids
        .iter()
        .enumerate()
        .map(|(i, id)| (id.as_str(), i))
        .collect();

    let views = replay_mind_journal_for_path(journal, ancestor_node_ids, None, true);
    let mut actors = Vec::with_capacity(views.len());

    for view in views {
        let last_updated_node_id = journal
            .deltas
            .iter()
            .filter(|d| d.actor_id == view.actor.actor_id)
            .filter_map(|d| {
                let &pos = ancestor_order.get(d.node_id.as_str())?;
                Some((pos, d.revision, d.node_id.as_str()))
            })
            .max_by_key(|&(pos, rev, _)| (pos, rev))
            .map(|(_, _, nid)| nid.to_string());

        let claim_count = view.claims.iter().filter(|c| c.active).count();
        let tension_count: usize = view
            .claims
            .iter()
            .filter(|c| c.active)
            .map(|c| c.unresolved_counterexamples.len())
            .sum();
        let pending_event_count = view
            .events
            .iter()
            .filter(|e| {
                matches!(
                    e.status,
                    TheaterMindEventStatus::Proposed | TheaterMindEventStatus::NeedsReview
                )
            })
            .count();
        let confirmed_event_count = view
            .events
            .iter()
            .filter(|e| e.status == TheaterMindEventStatus::Confirmed)
            .count();
        let active_agenda_count = view
            .agendas
            .iter()
            .filter(|a| {
                matches!(
                    a.status,
                    TheaterMindAgendaStatus::Intent
                        | TheaterMindAgendaStatus::Opportunity
                        | TheaterMindAgendaStatus::Action
                )
            })
            .count();
        let locked_claim_count = view
            .claims
            .iter()
            .filter(|c| c.active && c.manual_lock)
            .count()
            + view.ideology.locked_domain_count();
        let has_conflict = !view.conflicts.is_empty();
        let ideology_domain_count = view.ideology.active_domain_count();
        let has_eros_axis = view.ideology.eros.is_some();
        let ideology_shift_count = view
            .ideology
            .shifts
            .iter()
            .filter(|s| !s.reverted)
            .count();

        actors.push(TheaterMindActorSummaryItem {
            actor_id: view.actor.actor_id,
            canonical_name: view.actor.canonical_name,
            aliases: view.actor.aliases,
            claim_count,
            tension_count,
            pending_event_count,
            confirmed_event_count,
            active_agenda_count,
            locked_claim_count,
            has_conflict,
            revision: view.revision,
            last_updated_node_id,
            ideology_domain_count,
            has_eros_axis,
            ideology_shift_count,
        });
    }

    let total_conflicts = journal.conflicts.iter().filter(|c| !c.resolved).count();

    TheaterMindJournalSummary {
        schema_version: journal.schema_version,
        enabled,
        template_id: template_id.to_string(),
        journal_revision: journal.revision,
        actors,
        total_conflicts,
        last_error: journal.last_error.clone(),
    }
}

/// Build a paginated history & inspection page for `theater_get_mind_history`.
pub fn build_mind_history_page(
    journal: Option<&TheaterMindJournal>,
    session_id: &str,
    leaf_id: &str,
    ancestor_node_ids: &[String],
    actor_id: Option<&str>,
    director_mode: bool,
    cursor: usize,
    limit: usize,
) -> TheaterMindHistoryPage {
    let Some(journal) = journal else {
        return TheaterMindHistoryPage {
            session_id: session_id.to_string(),
            leaf_id: leaf_id.to_string(),
            director_mode,
            journal_revision: 0,
            actors: Vec::new(),
            selected_actor_id: actor_id.map(ToOwned::to_owned),
            actor_view: None,
            evidence: Vec::new(),
            deltas: Vec::new(),
            next_cursor: None,
        };
    };

    let mut summary = build_mind_journal_summary(
        Some(journal),
        true,
        "living_mind_four",
        ancestor_node_ids,
    );
    if !director_mode {
        // Player view must never expose hidden proposal counts, conflict counts, or internal tensions.
        for item in &mut summary.actors {
            item.tension_count = 0;
            item.pending_event_count = 0;
            item.has_conflict = false;
        }
    }

    let views = replay_mind_journal_for_path(journal, ancestor_node_ids, None, director_mode);
    let selected_actor_id = actor_id
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToOwned::to_owned)
        .or_else(|| views.first().map(|v| v.actor.actor_id.clone()));

    let actor_view = selected_actor_id
        .as_deref()
        .and_then(|aid| views.into_iter().find(|v| v.actor.actor_id == aid));

    let ancestor_order: HashMap<&str, usize> = ancestor_node_ids
        .iter()
        .enumerate()
        .map(|(i, id)| (id.as_str(), i))
        .collect();

    // Branch-local deltas for the selected actor (or all actors if none), newest first.
    let mut matching_deltas: Vec<(usize, u64, usize, TheaterMindDelta)> = journal
        .deltas
        .iter()
        .enumerate()
        .filter_map(|(orig_idx, d)| {
            let &anc_pos = ancestor_order.get(d.node_id.as_str())?;
            if let Some(sel) = selected_actor_id.as_deref() {
                if d.actor_id != sel {
                    return None;
                }
            }
            if !director_mode {
                // In player mode do not leak raw analyzer deltas containing director-only hypotheses or proposals.
                let has_director_only_op = d.ops.iter().any(|op| {
                    matches!(
                        op,
                        TheaterMindDeltaOp::ProposeInterpretation {
                            director_only: true,
                            ..
                        } | TheaterMindDeltaOp::ProposeInterpretation {
                            awareness: TheaterMindAwarenessKind::ImplicitHypothesis,
                            ..
                        } | TheaterMindDeltaOp::ProposeEvent { .. }
                    )
                });
                if has_director_only_op {
                    return None;
                }
            }
            Some((anc_pos, d.revision, orig_idx, d.clone()))
        })
        .collect();
    matching_deltas.sort_by(|a, b| (b.0, b.1, b.2).cmp(&(a.0, a.1, a.2)));

    let page_limit = limit.clamp(1, 100);
    let total = matching_deltas.len();
    let start = cursor.min(total);
    let end = (start + page_limit).min(total);
    let deltas: Vec<TheaterMindDelta> = matching_deltas[start..end]
        .iter()
        .map(|t| t.3.clone())
        .collect();
    let next_cursor = (end < total).then_some(end);

    let evidence: Vec<TheaterMindEvidenceRef> = if director_mode {
        journal
            .evidence
            .iter()
            .filter(|e| {
                e.node_id
                    .as_deref()
                    .map(|nid| ancestor_order.contains_key(nid))
                    .unwrap_or(true)
            })
            .cloned()
            .collect()
    } else {
        journal
            .evidence
            .iter()
            .filter(|e| {
                !e.invalidated
                    && !e.scope.eq_ignore_ascii_case("director")
                    && !e.scope.eq_ignore_ascii_case("offstage")
                    && e.node_id
                        .as_deref()
                        .map(|nid| ancestor_order.contains_key(nid))
                        .unwrap_or(true)
            })
            .cloned()
            .collect()
    };

    TheaterMindHistoryPage {
        session_id: session_id.to_string(),
        leaf_id: leaf_id.to_string(),
        director_mode,
        journal_revision: journal.revision,
        actors: summary.actors,
        selected_actor_id,
        actor_view,
        evidence,
        deltas,
        next_cursor,
    }
}

fn check_text_len(label: &str, text: &str, max_chars: usize) -> Result<(), String> {
    if text.chars().count() > max_chars {
        return Err(format!(
            "{label} exceeds maximum length ({} > {max_chars} chars)",
            text.chars().count()
        ));
    }
    Ok(())
}

fn check_list_caps(label: &str, list: &[String], max_item_chars: usize) -> Result<(), String> {
    if list.len() > MAX_MIND_LIST_ITEMS {
        return Err(format!(
            "{label} exceeds maximum item count ({} > {MAX_MIND_LIST_ITEMS})",
            list.len()
        ));
    }
    for item in list {
        check_text_len(label, item, max_item_chars)?;
    }
    Ok(())
}

/// Strictly validate and commit a single analyzer (or non-director) `TheaterMindDelta`.
///
/// Returns:
/// - `Ok(false)` on duplicate `request_id` (idempotent no-op without mutation).
/// - `Ok(true)` when validated and committed.
/// - `Err(reason)` without mutating `journal` when any guard fails (player profiling,
///   unknown actor, unknown/invalidated evidence, stale `base_revision`, unresolved conflict,
///   mismatched `source_fingerprint`, unauthorized op, or runaway text length).
pub fn validate_and_apply_analyzer_delta(
    journal: &mut TheaterMindJournal,
    ancestor_node_ids: &[String],
    expected_node_id: &str,
    expected_source_fingerprint: Option<&str>,
    player_names: &[&str],
    delta: TheaterMindDelta,
) -> Result<bool, String> {
    validate_and_apply_analyzer_delta_with_citable_evidence(
        journal,
        ancestor_node_ids,
        expected_node_id,
        expected_source_fingerprint,
        player_names,
        None,
        delta,
    )
}

/// Validates and commits an analyzer (or non-director) `TheaterMindDelta` against active
/// ancestry, optional post-trim citable evidence IDs, lock guards, non-core preservation,
/// and patch-before-default normalization into complete stored deltas.
pub fn validate_and_apply_analyzer_delta_with_citable_evidence(
    journal: &mut TheaterMindJournal,
    ancestor_node_ids: &[String],
    expected_node_id: &str,
    expected_source_fingerprint: Option<&str>,
    player_names: &[&str],
    allowed_evidence_ids: Option<&HashSet<String>>,
    mut delta: TheaterMindDelta,
) -> Result<bool, String> {
    if delta.request_id.trim().is_empty() {
        return Err("missing requestId".into());
    }
    // 1. Idempotent duplicate request_id check.
    if journal
        .applied_request_ids
        .iter()
        .any(|id| id == &delta.request_id)
    {
        return Ok(false);
    }

    // 2. Node ID & ancestry check.
    if delta.node_id != expected_node_id {
        return Err(format!(
            "delta node_id '{}' does not match expected '{}'",
            delta.node_id, expected_node_id
        ));
    }
    let ancestor_set: HashSet<&str> = ancestor_node_ids.iter().map(String::as_str).collect();
    if !ancestor_set.contains(expected_node_id) {
        return Err(format!(
            "expected_node_id '{}' is not on active ancestor path",
            expected_node_id
        ));
    }

    // 3. Source fingerprint check.
    if let Some(expected_fp) = expected_source_fingerprint {
        if delta.source_fingerprint.as_deref() != Some(expected_fp) {
            return Err("stale or mismatched source_fingerprint".into());
        }
    }

    // 4. Actor existence & player profiling exclusion.
    let Some(actor) = journal.actors.iter().find(|a| a.actor_id == delta.actor_id) else {
        return Err(format!("unknown actor_id '{}'", delta.actor_id));
    };
    if is_player_actor(actor, player_names) {
        return Err(format!(
            "player profiling is forbidden for actor '{}'",
            actor.canonical_name
        ));
    }

    // 5. Unresolved sync conflict pauses auto-updates for this actor.
    if journal
        .conflicts
        .iter()
        .any(|c| c.actor_id == delta.actor_id && !c.resolved)
    {
        return Err(format!(
            "actor '{}' has unresolved sync conflict; auto-updates paused",
            delta.actor_id
        ));
    }

    // 6. Stale base_revision check on current ancestor path.
    let current_view =
        replay_mind_journal_for_path(journal, ancestor_node_ids, Some(&delta.actor_id), true)
            .into_iter()
            .next();
    let current_actor_rev = current_view.as_ref().map(|v| v.revision).unwrap_or(0);
    if delta.base_revision != current_actor_rev {
        return Err(format!(
            "stale base_revision for actor '{}': expected {}, got {}",
            delta.actor_id, current_actor_rev, delta.base_revision
        ));
    }

    // 7. Evidence set (active ancestry + non-invalidated) & op count cap.
    if delta.ops.len() > MAX_MIND_OPS_PER_DELTA {
        return Err(format!(
            "delta ops count ({}) exceeds cap ({MAX_MIND_OPS_PER_DELTA})",
            delta.ops.len()
        ));
    }

    let invalidated = collect_invalidated_evidence_ids(journal, &ancestor_set);
    let valid_evidence_ids: HashSet<&str> = journal
        .evidence
        .iter()
        .filter(|e| {
            !e.invalidated
                && !invalidated.contains(&e.id)
                && e.node_id
                    .as_deref()
                    .map_or(true, |nid| ancestor_set.contains(nid))
        })
        .map(|e| e.id.as_str())
        .collect();

    let is_analyzer = delta.origin == "analyzer";

    let validate_evidence_refs =
        |refs: &[String], require_non_empty: bool| -> Result<(), String> {
            if require_non_empty && refs.is_empty() {
                return Err("analyzer mutation requires at least one valid evidenceId".into());
            }
            if refs.len() > MAX_MIND_LIST_ITEMS {
                return Err(format!(
                    "evidenceIds count ({}) exceeds cap ({MAX_MIND_LIST_ITEMS})",
                    refs.len()
                ));
            }
            for ev_id in refs {
                if !valid_evidence_ids.contains(ev_id.as_str()) {
                    return Err(format!(
                        "unknown, off-branch, or invalidated evidence_id '{ev_id}'"
                    ));
                }
                if is_analyzer {
                    if let Some(allowed) = allowed_evidence_ids {
                        if !allowed.contains(ev_id.as_str()) {
                            return Err(format!(
                                "evidence_id '{ev_id}' is outside the active post-trim citable evidence list"
                            ));
                        }
                    }
                }
            }
            Ok(())
        };

    // Track evolving ideology state across multiple ops within the same delta so
    // sequential patches normalize deterministically against active state.
    let mut working_ideology = current_view
        .as_ref()
        .map(|v| v.ideology.clone())
        .unwrap_or_default();

    // 8. Per-op authorization, schema, evidence, lock, non-core, patch-merge, and length checks.
    for op in &mut delta.ops {
        match op {
            TheaterMindDeltaOp::RecordObservation {
                claim_id,
                conditions,
                text,
                basis,
                evidence_ids,
                resistance_factors,
                ..
            } => {
                if claim_id.trim().is_empty() || text.trim().is_empty() {
                    return Err("recordObservation requires non-empty claimId and text".into());
                }
                check_text_len("claimId", claim_id, MAX_MIND_SHORT_TEXT_CHARS)?;
                check_text_len("claim text", text, MAX_MIND_TEXT_CHARS)?;
                check_text_len("claim basis", basis, MAX_MIND_TEXT_CHARS)?;
                if let Some(cond) = conditions {
                    check_text_len("claim conditions", cond, MAX_MIND_TEXT_CHARS)?;
                }
                check_list_caps("resistanceFactors", resistance_factors, MAX_MIND_TEXT_CHARS)?;
                validate_evidence_refs(evidence_ids, is_analyzer)?;
            }
            TheaterMindDeltaOp::RecordTension {
                claim_id,
                counterexample,
                evidence_ids,
                resistance_factor,
            } => {
                if claim_id.trim().is_empty() || counterexample.trim().is_empty() {
                    return Err(
                        "recordTension requires non-empty claimId and counterexample".into(),
                    );
                }
                check_text_len("claimId", claim_id, MAX_MIND_SHORT_TEXT_CHARS)?;
                check_text_len("counterexample", counterexample, MAX_MIND_TEXT_CHARS)?;
                if let Some(rf) = resistance_factor {
                    check_text_len("resistanceFactor", rf, MAX_MIND_TEXT_CHARS)?;
                }
                validate_evidence_refs(evidence_ids, is_analyzer)?;
            }
            TheaterMindDeltaOp::ProposeInterpretation {
                interpretation_id,
                hypothesis,
                alternatives,
                support_evidence_ids,
                counter_evidence_ids,
                ..
            } => {
                if interpretation_id.trim().is_empty() || hypothesis.trim().is_empty() {
                    return Err(
                        "proposeInterpretation requires non-empty interpretationId and hypothesis"
                            .into(),
                    );
                }
                check_text_len(
                    "interpretationId",
                    interpretation_id,
                    MAX_MIND_SHORT_TEXT_CHARS,
                )?;
                check_text_len("hypothesis", hypothesis, MAX_MIND_TEXT_CHARS)?;
                check_list_caps("alternatives", alternatives, MAX_MIND_TEXT_CHARS)?;
                validate_evidence_refs(support_evidence_ids, is_analyzer)?;
                validate_evidence_refs(counter_evidence_ids, false)?;
            }
            TheaterMindDeltaOp::RecordBelief {
                belief_id,
                fact_ref,
                level,
                believed_detail,
                open_question,
                source,
                evidence_ids,
                ..
            } => {
                if belief_id.trim().is_empty() || fact_ref.trim().is_empty() {
                    return Err("recordBelief requires non-empty beliefId and factRef".into());
                }
                check_text_len("beliefId", belief_id, MAX_MIND_SHORT_TEXT_CHARS)?;
                check_text_len("factRef", fact_ref, MAX_MIND_SHORT_TEXT_CHARS)?;
                check_text_len("believedDetail", believed_detail, MAX_MIND_TEXT_CHARS)?;
                if let Some(q) = open_question {
                    check_text_len("openQuestion", q, MAX_MIND_TEXT_CHARS)?;
                }
                check_text_len("belief source", source, MAX_MIND_TEXT_CHARS)?;
                validate_evidence_refs(
                    evidence_ids,
                    is_analyzer && *level != TheaterAwarenessLevel::Unaware,
                )?;
            }
            TheaterMindDeltaOp::SuggestAction {
                agenda_id,
                intent,
                preconditions,
                authority,
                time_window,
                story_deadline,
                status,
                evidence_ids,
                disclosed_to,
                target_ids,
            } => {
                if agenda_id.trim().is_empty() || intent.trim().is_empty() {
                    return Err("suggestAction requires non-empty agendaId and intent".into());
                }
                if is_analyzer
                    && matches!(
                        status,
                        TheaterMindAgendaStatus::Outcome | TheaterMindAgendaStatus::Action
                    )
                {
                    return Err(
                        "analyzer suggestAction cannot invent settled offstage actions or outcomes"
                            .into(),
                    );
                }
                check_text_len("agendaId", agenda_id, MAX_MIND_SHORT_TEXT_CHARS)?;
                check_text_len("intent", intent, MAX_MIND_TEXT_CHARS)?;
                check_text_len("authority", authority, MAX_MIND_SHORT_TEXT_CHARS)?;
                if let Some(tw) = time_window {
                    check_text_len("timeWindow", tw, MAX_MIND_SHORT_TEXT_CHARS)?;
                }
                if let Some(sd) = story_deadline {
                    check_text_len("storyDeadline", sd, MAX_MIND_SHORT_TEXT_CHARS)?;
                }
                check_list_caps("targetIds", target_ids, MAX_MIND_SHORT_TEXT_CHARS)?;
                check_list_caps("preconditions", preconditions, MAX_MIND_TEXT_CHARS)?;
                check_list_caps("disclosedTo", disclosed_to, MAX_MIND_SHORT_TEXT_CHARS)?;
                validate_evidence_refs(evidence_ids, is_analyzer)?;
            }
            TheaterMindDeltaOp::ProposeEvent {
                event_id,
                origin_node_ids,
                before_claims,
                after_claims,
                retained_claims,
                reinterprets_evidence_ids,
                failing_assumption,
                distinguishing_choice,
                ..
            } => {
                if event_id.trim().is_empty() {
                    return Err("proposeEvent requires non-empty eventId".into());
                }
                if failing_assumption.trim().is_empty() || distinguishing_choice.trim().is_empty() {
                    return Err(
                        "proposeEvent must specify both failingAssumption and distinguishingChoice"
                            .into(),
                    );
                }
                check_text_len("eventId", event_id, MAX_MIND_SHORT_TEXT_CHARS)?;
                check_text_len("failingAssumption", failing_assumption, MAX_MIND_TEXT_CHARS)?;
                check_text_len(
                    "distinguishingChoice",
                    distinguishing_choice,
                    MAX_MIND_TEXT_CHARS,
                )?;
                check_list_caps("originNodeIds", origin_node_ids, MAX_MIND_SHORT_TEXT_CHARS)?;
                check_list_caps("beforeClaims", before_claims, MAX_MIND_TEXT_CHARS)?;
                check_list_caps("afterClaims", after_claims, MAX_MIND_TEXT_CHARS)?;
                check_list_caps("retainedClaims", retained_claims, MAX_MIND_TEXT_CHARS)?;
                validate_evidence_refs(reinterprets_evidence_ids, is_analyzer)?;
            }
            TheaterMindDeltaOp::UpdateIdeologyDomain {
                axis,
                tension,
                tension_patch,
                foundation,
                anchor_or_boundary,
                fissure_or_tension,
                causal_loop,
                failing_premise,
                shift_summary,
                evidence_ids,
            } => {
                let existing = working_ideology.domain_ref(*axis).cloned();
                let incoming_loop = causal_loop
                    .as_deref()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(ToOwned::to_owned);

                // M02: Block analyzer causal_loop mutation when target domain or actor-level
                // lock forbids bypassing locked ideology state.
                if is_analyzer {
                    if let Some(ref loop_text) = incoming_loop {
                        let target_locked = existing.as_ref().is_some_and(|e| e.manual_lock);
                        let actor_locked_existing_loop = working_ideology.locked_domain_count() > 0
                            && !working_ideology.causal_loop.trim().is_empty()
                            && loop_text.as_str() != working_ideology.causal_loop.trim();
                        if target_locked {
                            return Err(format!(
                                "cannot mutate causalLoop while ideology domain '{}' is manually locked",
                                axis.as_key()
                            ));
                        }
                        if actor_locked_existing_loop {
                            return Err(
                                "cannot overwrite causalLoop while an ideology domain is manually locked"
                                    .into(),
                            );
                        }
                    }
                }

                let has_tension_update = tension_patch.is_some_and(|p| {
                    p.primary.is_some() || p.pulling.is_some() || p.motion.is_some()
                });
                if existing.is_none()
                    && foundation.trim().is_empty()
                    && anchor_or_boundary.trim().is_empty()
                    && fissure_or_tension.trim().is_empty()
                {
                    return Err(
                        "updateIdeologyDomain requires at least one non-empty domain slot".into(),
                    );
                }
                if existing.is_some()
                    && !has_tension_update
                    && foundation.trim().is_empty()
                    && anchor_or_boundary.trim().is_empty()
                    && fissure_or_tension.trim().is_empty()
                    && incoming_loop.is_none()
                    && failing_premise
                        .as_deref()
                        .map(str::trim)
                        .unwrap_or("")
                        .is_empty()
                    && shift_summary
                        .as_deref()
                        .map(str::trim)
                        .unwrap_or("")
                        .is_empty()
                {
                    return Err(
                        "updateIdeologyDomain requires at least one non-empty domain slot or tension patch"
                            .into(),
                    );
                }

                check_text_len("ideology foundation", foundation, MAX_MIND_TEXT_CHARS)?;
                check_text_len(
                    "ideology anchorOrBoundary",
                    anchor_or_boundary,
                    MAX_MIND_TEXT_CHARS,
                )?;
                check_text_len(
                    "ideology fissureOrTension",
                    fissure_or_tension,
                    MAX_MIND_TEXT_CHARS,
                )?;
                if let Some(cl) = causal_loop {
                    check_text_len("causalLoop", cl, MAX_MIND_TEXT_CHARS)?;
                }
                if let Some(fp) = failing_premise {
                    check_text_len("failingPremise", fp, MAX_MIND_TEXT_CHARS)?;
                }
                if let Some(ss) = shift_summary {
                    check_text_len("shiftSummary", ss, MAX_MIND_TEXT_CHARS)?;
                }
                validate_evidence_refs(evidence_ids, is_analyzer)?;

                // Skip normalization/non-core rejection when target is locked (matches t12 lock-skip contract
                // when no causal_loop bypass was attempted).
                if let Some(ref ex) = existing {
                    if ex.manual_lock && is_analyzer {
                        *tension_patch = None;
                        continue;
                    }
                }

                // M01 + M06: Resolve partial patch against active state into a complete stored delta,
                // enforcing non-core guard on established `foundation` & `primary` BEFORE applying
                // `tension_patch` so a rejected `primary` flip equal to `existing.pulling` cannot
                // accidentally clear `existing.pulling` during `.normalized()`.
                let base_tension = existing.as_ref().map(|e| e.tension).unwrap_or_default();
                let incoming_primary = match tension_patch {
                    Some(patch) => patch.primary,
                    None => Some(tension.primary),
                };
                let mut resolved_tension = match (&existing, *tension_patch) {
                    (Some(_), Some(patch)) if is_analyzer => {
                        let guarded_patch = TheaterIdeologyTensionPatch {
                            primary: None,
                            pulling: patch.pulling,
                            motion: patch.motion,
                        };
                        guarded_patch.apply_to(base_tension)
                    }
                    (_, Some(patch)) => patch.apply_to(base_tension),
                    (Some(ex), None) if is_analyzer => TheaterIdeologyTension {
                        primary: ex.tension.primary,
                        pulling: tension.pulling,
                        motion: tension.motion,
                    }
                    .normalized(),
                    (_, None) => tension.normalized(),
                };

                let mut resolved_foundation = foundation.trim().to_string();
                let mut resolved_anchor = anchor_or_boundary.trim().to_string();
                let mut resolved_fissure = fissure_or_tension.trim().to_string();

                if let Some(ref ex) = existing {
                    let has_established_foundation = !ex.foundation.trim().is_empty();
                    let attempted_foundation_rewrite = is_analyzer
                        && has_established_foundation
                        && !resolved_foundation.is_empty()
                        && resolved_foundation != ex.foundation.trim();
                    let attempted_primary_flip = is_analyzer
                        && incoming_primary.is_some_and(|p| p != ex.tension.primary);

                    // Non-core guard: preserve established `foundation` & `primary` on ordinary analyzer updates.
                    if is_analyzer {
                        resolved_tension.primary = ex.tension.primary;
                        resolved_tension = resolved_tension.normalized();
                        if has_established_foundation {
                            resolved_foundation = ex.foundation.clone();
                        }
                    } else if resolved_foundation.is_empty() {
                        resolved_foundation = ex.foundation.clone();
                    }

                    if resolved_anchor.is_empty() {
                        resolved_anchor = ex.anchor_or_boundary.clone();
                    }
                    if resolved_fissure.is_empty() {
                        resolved_fissure = ex.fissure_or_tension.clone();
                    }

                    if attempted_foundation_rewrite || attempted_primary_flip {
                        let local_changed = resolved_tension != ex.tension
                            || resolved_anchor != ex.anchor_or_boundary
                            || resolved_fissure != ex.fissure_or_tension
                            || incoming_loop
                                .as_deref()
                                .is_some_and(|l| l != working_ideology.causal_loop.trim());
                        if !local_changed {
                            return Err(format!(
                                "ordinary analyzer updateIdeologyDomain on '{}' cannot rewrite established foundation or flip primary pole without director/Event confirmation",
                                axis.as_key()
                            ));
                        }
                        let notice = "核心基底与主极已保留，需导演确认后方可改写";
                        let updated_summary = match shift_summary
                            .as_deref()
                            .map(str::trim)
                            .filter(|s| !s.is_empty())
                        {
                            Some(existing_sum) if !existing_sum.contains(notice) => {
                                clamp_mind_prose(&format!("{existing_sum}（{notice}）"), MAX_MIND_TEXT_CHARS)
                            }
                            Some(existing_sum) => existing_sum.to_string(),
                            None => notice.to_string(),
                        };
                        *shift_summary = Some(updated_summary);
                    }

                    // Merge core provenance with new evidence IDs without silently dropping core refs.
                    let mut merged_ev: Vec<String> = ex
                        .evidence_ids
                        .iter()
                        .filter(|id| valid_evidence_ids.contains(id.as_str()))
                        .cloned()
                        .collect();
                    merge_unique_strings(&mut merged_ev, evidence_ids);
                    if merged_ev.len() > MAX_MIND_LIST_ITEMS {
                        return Err(format!(
                            "merged core + new evidenceIds count ({}) for '{}' exceeds cap ({MAX_MIND_LIST_ITEMS}); core provenance cannot be dropped",
                            merged_ev.len(),
                            axis.as_key()
                        ));
                    }
                    *evidence_ids = merged_ev;
                }

                // Store complete normalized delta so persisted logs remain self-contained for old readers.
                *tension = resolved_tension;
                *tension_patch = None;
                *foundation = resolved_foundation.clone();
                *anchor_or_boundary = resolved_anchor.clone();
                *fissure_or_tension = resolved_fissure.clone();

                if let Some(ref loop_text) = incoming_loop {
                    working_ideology.causal_loop = loop_text.clone();
                }
                *working_ideology.domain_mut(*axis) = Some(TheaterIdeologyDomainState {
                    axis: *axis,
                    tension: resolved_tension,
                    foundation: resolved_foundation,
                    anchor_or_boundary: resolved_anchor,
                    fissure_or_tension: resolved_fissure,
                    evidence_ids: evidence_ids.clone(),
                    manual_lock: existing.as_ref().is_some_and(|e| e.manual_lock),
                    locked_by: existing.as_ref().and_then(|e| e.locked_by.clone()),
                    revision: current_actor_rev + 1,
                    updated_at_node_id: Some(delta.node_id.clone()),
                });
            }
            TheaterMindDeltaOp::UpdateErosAxis {
                tension,
                tension_patch,
                love_vs_lust_split,
                desire_vs_jouissance,
                intimacy_taboo_and_trigger,
                failing_premise,
                shift_summary,
                evidence_ids,
            } => {
                let existing = working_ideology.eros.clone();
                let has_tension_update = tension_patch.is_some_and(|p| {
                    p.primary.is_some() || p.pulling.is_some() || p.motion.is_some()
                });
                if existing.is_none()
                    && love_vs_lust_split.trim().is_empty()
                    && desire_vs_jouissance.trim().is_empty()
                    && intimacy_taboo_and_trigger.trim().is_empty()
                {
                    return Err(
                        "updateErosAxis requires at least one non-empty eros slot".into(),
                    );
                }
                if existing.is_some()
                    && !has_tension_update
                    && love_vs_lust_split.trim().is_empty()
                    && desire_vs_jouissance.trim().is_empty()
                    && intimacy_taboo_and_trigger.trim().is_empty()
                    && failing_premise
                        .as_deref()
                        .map(str::trim)
                        .unwrap_or("")
                        .is_empty()
                    && shift_summary
                        .as_deref()
                        .map(str::trim)
                        .unwrap_or("")
                        .is_empty()
                {
                    return Err(
                        "updateErosAxis requires at least one non-empty eros slot or tension patch"
                            .into(),
                    );
                }
                check_text_len("loveVsLustSplit", love_vs_lust_split, MAX_MIND_TEXT_CHARS)?;
                check_text_len(
                    "desireVsJouissance",
                    desire_vs_jouissance,
                    MAX_MIND_TEXT_CHARS,
                )?;
                check_text_len(
                    "intimacyTabooAndTrigger",
                    intimacy_taboo_and_trigger,
                    MAX_MIND_TEXT_CHARS,
                )?;
                if let Some(fp) = failing_premise {
                    check_text_len("failingPremise", fp, MAX_MIND_TEXT_CHARS)?;
                }
                if let Some(ss) = shift_summary {
                    check_text_len("shiftSummary", ss, MAX_MIND_TEXT_CHARS)?;
                }
                validate_evidence_refs(evidence_ids, is_analyzer)?;

                if let Some(ref ex) = existing {
                    if ex.manual_lock && is_analyzer {
                        *tension_patch = None;
                        continue;
                    }
                }

                let base_tension = existing.as_ref().map(|e| e.tension).unwrap_or_default();
                let resolved_tension = match tension_patch {
                    Some(patch) => patch.apply_to(base_tension),
                    None => tension.normalized(),
                };
                let mut resolved_split = love_vs_lust_split.trim().to_string();
                let mut resolved_desire = desire_vs_jouissance.trim().to_string();
                let mut resolved_taboo = intimacy_taboo_and_trigger.trim().to_string();

                if let Some(ref ex) = existing {
                    if resolved_split.is_empty() {
                        resolved_split = ex.love_vs_lust_split.clone();
                    }
                    if resolved_desire.is_empty() {
                        resolved_desire = ex.desire_vs_jouissance.clone();
                    }
                    if resolved_taboo.is_empty() {
                        resolved_taboo = ex.intimacy_taboo_and_trigger.clone();
                    }
                    let mut merged_ev: Vec<String> = ex
                        .evidence_ids
                        .iter()
                        .filter(|id| valid_evidence_ids.contains(id.as_str()))
                        .cloned()
                        .collect();
                    merge_unique_strings(&mut merged_ev, evidence_ids);
                    if merged_ev.len() > MAX_MIND_LIST_ITEMS {
                        return Err(format!(
                            "merged core + new evidenceIds count ({}) for 'eros' exceeds cap ({MAX_MIND_LIST_ITEMS}); core provenance cannot be dropped",
                            merged_ev.len()
                        ));
                    }
                    *evidence_ids = merged_ev;
                }

                *tension = resolved_tension;
                *tension_patch = None;
                *love_vs_lust_split = resolved_split.clone();
                *desire_vs_jouissance = resolved_desire.clone();
                *intimacy_taboo_and_trigger = resolved_taboo.clone();

                working_ideology.eros = Some(TheaterMindErosAxis {
                    tension: resolved_tension,
                    love_vs_lust_split: resolved_split,
                    desire_vs_jouissance: resolved_desire,
                    intimacy_taboo_and_trigger: resolved_taboo,
                    evidence_ids: evidence_ids.clone(),
                    manual_lock: existing.as_ref().is_some_and(|e| e.manual_lock),
                    locked_by: existing.as_ref().and_then(|e| e.locked_by.clone()),
                    revision: current_actor_rev + 1,
                    updated_at_node_id: Some(delta.node_id.clone()),
                });
            }
            TheaterMindDeltaOp::ManualEditClaim { .. }
            | TheaterMindDeltaOp::DirectorConfirmEvent { .. }
            | TheaterMindDeltaOp::DirectorRejectEvent { .. }
            | TheaterMindDeltaOp::DirectorWithdrawEvent { .. }
            | TheaterMindDeltaOp::DirectorSetClaimLock { .. }
            | TheaterMindDeltaOp::DirectorSetIdeologyLock { .. }
            | TheaterMindDeltaOp::DirectorEditIdeologyDomain { .. }
            | TheaterMindDeltaOp::DirectorRevertIdeologyShift { .. }
            | TheaterMindDeltaOp::SettleAgenda { .. } => {
                if is_analyzer {
                    return Err("unauthorized privileged op for analyzer origin".into());
                }
            }
            TheaterMindDeltaOp::InvalidateEvidence { .. } => {
                if is_analyzer {
                    return Err("analyzer cannot invalidate evidence".into());
                }
            }
            TheaterMindDeltaOp::NoOp { reason } => {
                if let Some(r) = reason {
                    check_text_len("noOp reason", r, MAX_MIND_TEXT_CHARS)?;
                }
            }
        }
    }

    // 9. Commit atomically with monotonic journal revision.
    journal.revision += 1;
    delta.revision = journal.revision;
    if delta.id.trim().is_empty() {
        delta.id = format!("delta:{}:{}:{}", delta.node_id, delta.actor_id, delta.revision);
    }
    if delta.created_at == 0 {
        delta.created_at = now_unix_secs();
    }
    journal.applied_request_ids.push(delta.request_id.clone());
    journal.deltas.push(delta);
    journal.last_error = None;
    Ok(true)
}

/// Apply a director review action with optimistic concurrency (`expected_revision`).
#[allow(clippy::too_many_arguments)]
pub fn apply_director_review_action(
    journal: &mut TheaterMindJournal,
    ancestor_node_ids: &[String],
    leaf_id: &str,
    actor_id: &str,
    expected_revision: u64,
    target_id: &str,
    action: TheaterMindReviewAction,
    edited_text: Option<String>,
    reason: Option<String>,
    enabled: bool,
    template_id: &str,
) -> TheaterMindReviewResult {
    let make_reject = |journal: &TheaterMindJournal, actor_rev: u64, msg: String| {
        let summary =
            build_mind_journal_summary(Some(journal), enabled, template_id, ancestor_node_ids);
        let actor_view =
            replay_mind_journal_for_path(journal, ancestor_node_ids, Some(actor_id), true)
                .into_iter()
                .next();
        TheaterMindReviewResult {
            applied: false,
            conflict_reason: Some(msg),
            journal_revision: journal.revision,
            actor_revision: actor_rev,
            summary,
            actor_view,
        }
    };

    if !journal.actors.iter().any(|a| a.actor_id == actor_id) {
        return make_reject(journal, 0, format!("actor '{actor_id}' not found"));
    }

    let current_view =
        replay_mind_journal_for_path(journal, ancestor_node_ids, Some(actor_id), true)
            .into_iter()
            .next();
    let current_actor_rev = current_view.as_ref().map(|v| v.revision).unwrap_or(0);

    if expected_revision != current_actor_rev {
        return make_reject(
            journal,
            current_actor_rev,
            format!(
                "revision conflict: expected {expected_revision}, current actor revision is {current_actor_rev}"
            ),
        );
    }

    let op = match action {
        TheaterMindReviewAction::ConfirmEvent => {
            let exists = current_view
                .as_ref()
                .is_some_and(|v| v.events.iter().any(|e| e.id == target_id));
            if !exists {
                return make_reject(
                    journal,
                    current_actor_rev,
                    format!("event '{target_id}' not found on active branch"),
                );
            }
            TheaterMindDeltaOp::DirectorConfirmEvent {
                event_id: target_id.to_string(),
                effective_from_node_id: leaf_id.to_string(),
                reason,
            }
        }
        TheaterMindReviewAction::RejectEvent => {
            let exists = current_view
                .as_ref()
                .is_some_and(|v| v.events.iter().any(|e| e.id == target_id));
            if !exists {
                return make_reject(
                    journal,
                    current_actor_rev,
                    format!("event '{target_id}' not found on active branch"),
                );
            }
            TheaterMindDeltaOp::DirectorRejectEvent {
                event_id: target_id.to_string(),
                reason,
            }
        }
        TheaterMindReviewAction::WithdrawEvent => {
            let exists = current_view
                .as_ref()
                .is_some_and(|v| v.events.iter().any(|e| e.id == target_id));
            if !exists {
                return make_reject(
                    journal,
                    current_actor_rev,
                    format!("event '{target_id}' not found on active branch"),
                );
            }
            TheaterMindDeltaOp::DirectorWithdrawEvent {
                event_id: target_id.to_string(),
                reason,
            }
        }
        TheaterMindReviewAction::LockClaim => {
            let exists = current_view
                .as_ref()
                .is_some_and(|v| v.claims.iter().any(|c| c.id == target_id));
            if !exists {
                return make_reject(
                    journal,
                    current_actor_rev,
                    format!("claim '{target_id}' not found on active branch"),
                );
            }
            TheaterMindDeltaOp::DirectorSetClaimLock {
                claim_id: target_id.to_string(),
                locked: true,
                locked_by: Some("director".into()),
            }
        }
        TheaterMindReviewAction::UnlockClaim => {
            let exists = current_view
                .as_ref()
                .is_some_and(|v| v.claims.iter().any(|c| c.id == target_id));
            if !exists {
                return make_reject(
                    journal,
                    current_actor_rev,
                    format!("claim '{target_id}' not found on active branch"),
                );
            }
            TheaterMindDeltaOp::DirectorSetClaimLock {
                claim_id: target_id.to_string(),
                locked: false,
                locked_by: None,
            }
        }
        TheaterMindReviewAction::EditClaim => {
            let text = edited_text.unwrap_or_default().trim().to_string();
            if text.is_empty() {
                return make_reject(
                    journal,
                    current_actor_rev,
                    "edit_claim requires non-empty editedText".into(),
                );
            }
            if let Err(err) = check_text_len("editedText", &text, MAX_MIND_TEXT_CHARS) {
                return make_reject(journal, current_actor_rev, err);
            }
            let existing_axis = current_view
                .as_ref()
                .and_then(|v| v.claims.iter().find(|c| c.id == target_id))
                .map(|c| c.axis);
            TheaterMindDeltaOp::ManualEditClaim {
                claim_id: target_id.to_string(),
                axis: existing_axis,
                text,
                stability: None,
                lock: true,
                locked_by: Some("director".into()),
            }
        }
        TheaterMindReviewAction::ResolveConflict => {
            let Some(conflict) = journal
                .conflicts
                .iter_mut()
                .find(|c| c.id == target_id && c.actor_id == actor_id && !c.resolved)
            else {
                return make_reject(
                    journal,
                    current_actor_rev,
                    format!("unresolved conflict '{target_id}' not found for actor '{actor_id}'"),
                );
            };
            conflict.resolved = true;
            let choice = edited_text
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty());
            let dropped = match choice {
                Some("local") => Some(conflict.remote_delta_id.clone()),
                Some("remote") => Some(conflict.local_delta_id.clone()),
                Some(sel) if sel == conflict.local_delta_id => {
                    Some(conflict.remote_delta_id.clone())
                }
                Some(sel) if sel == conflict.remote_delta_id => {
                    Some(conflict.local_delta_id.clone())
                }
                _ => None,
            };
            let audit_reason = match (dropped, reason) {
                (Some(drop_id), Some(r)) => {
                    format!("resolved_conflict:{target_id}:drop={drop_id}:{r}")
                }
                (Some(drop_id), None) => format!("resolved_conflict:{target_id}:drop={drop_id}"),
                (None, Some(r)) => format!("resolved_conflict:{target_id}:{r}"),
                (None, None) => format!("resolved_conflict:{target_id}"),
            };
            TheaterMindDeltaOp::NoOp {
                reason: Some(audit_reason),
            }
        }
        TheaterMindReviewAction::LockIdeologyDomain
        | TheaterMindReviewAction::UnlockIdeologyDomain => {
            let key = target_id.trim().to_ascii_lowercase();
            let norm_key = if key == "field" {
                "fieldology".to_string()
            } else {
                key
            };
            if !matches!(
                norm_key.as_str(),
                "fieldology" | "ontology" | "epistemology" | "teleology" | "eros"
            ) {
                return make_reject(
                    journal,
                    current_actor_rev,
                    format!("unknown ideology target domain '{target_id}'"),
                );
            }
            let locked = matches!(action, TheaterMindReviewAction::LockIdeologyDomain);
            TheaterMindDeltaOp::DirectorSetIdeologyLock {
                target_domain: norm_key,
                locked,
                locked_by: if locked { Some("director".into()) } else { None },
            }
        }
        TheaterMindReviewAction::EditIdeologyDomain => {
            let key = target_id.trim().to_ascii_lowercase();
            let norm_key = if key == "field" {
                "fieldology".to_string()
            } else {
                key
            };
            if !matches!(
                norm_key.as_str(),
                "fieldology" | "ontology" | "epistemology" | "teleology" | "eros"
            ) {
                return make_reject(
                    journal,
                    current_actor_rev,
                    format!("unknown ideology target domain '{target_id}'"),
                );
            }
            #[derive(Deserialize)]
            #[serde(rename_all = "camelCase")]
            struct EditPayload {
                #[serde(default)]
                tension: Option<TheaterIdeologyTension>,
                #[serde(default)]
                field1: String,
                #[serde(default)]
                field2: String,
                #[serde(default)]
                field3: String,
                #[serde(default)]
                causal_loop: Option<String>,
            }
            let raw_payload = edited_text.unwrap_or_default();
            let parsed: EditPayload = match serde_json::from_str(raw_payload.trim()) {
                Ok(p) => p,
                Err(e) => {
                    return make_reject(
                        journal,
                        current_actor_rev,
                        format!("edit_ideology_domain requires JSON payload: {e}"),
                    );
                }
            };
            if parsed.field1.trim().is_empty()
                && parsed.field2.trim().is_empty()
                && parsed.field3.trim().is_empty()
            {
                return make_reject(
                    journal,
                    current_actor_rev,
                    "edit_ideology_domain requires at least one non-empty field".into(),
                );
            }
            for (name, val) in [
                ("field1", &parsed.field1),
                ("field2", &parsed.field2),
                ("field3", &parsed.field3),
            ] {
                if let Err(err) = check_text_len(name, val, MAX_MIND_TEXT_CHARS) {
                    return make_reject(journal, current_actor_rev, err);
                }
            }
            if let Some(ref cl) = parsed.causal_loop {
                if let Err(err) = check_text_len("causalLoop", cl, MAX_MIND_TEXT_CHARS) {
                    return make_reject(journal, current_actor_rev, err);
                }
            }
            TheaterMindDeltaOp::DirectorEditIdeologyDomain {
                target_domain: norm_key,
                tension: parsed.tension.map(|t| t.normalized()),
                field1: parsed.field1,
                field2: parsed.field2,
                field3: parsed.field3,
                causal_loop: parsed.causal_loop,
                lock: true,
                locked_by: Some("director".into()),
            }
        }
        TheaterMindReviewAction::RevertIdeologyShift => {
            let exists = current_view.as_ref().is_some_and(|v| {
                v.ideology
                    .shifts
                    .iter()
                    .any(|s| s.id == target_id && !s.reverted)
            });
            if !exists {
                return make_reject(
                    journal,
                    current_actor_rev,
                    format!("active ideology shift '{target_id}' not found on active branch"),
                );
            }
            TheaterMindDeltaOp::DirectorRevertIdeologyShift {
                shift_id: target_id.to_string(),
                reason,
            }
        }
    };

    journal.revision += 1;
    let new_rev = journal.revision;
    let request_id = format!("director:{leaf_id}:{actor_id}:{new_rev}");
    let delta = TheaterMindDelta {
        id: format!("delta:director:{leaf_id}:{actor_id}:{new_rev}"),
        node_id: leaf_id.to_string(),
        actor_id: actor_id.to_string(),
        base_revision: current_actor_rev,
        revision: new_rev,
        ops: vec![op],
        request_id: request_id.clone(),
        origin: "director".into(),
        source_fingerprint: None,
        created_at: now_unix_secs(),
    };
    journal.applied_request_ids.push(request_id);
    journal.deltas.push(delta);

    let summary =
        build_mind_journal_summary(Some(journal), enabled, template_id, ancestor_node_ids);
    let actor_view =
        replay_mind_journal_for_path(journal, ancestor_node_ids, Some(actor_id), true)
            .into_iter()
            .next();
    let actor_revision = actor_view.as_ref().map(|v| v.revision).unwrap_or(new_rev);

    TheaterMindReviewResult {
        applied: true,
        conflict_reason: None,
        journal_revision: journal.revision,
        actor_revision,
        summary,
        actor_view,
    }
}

/// Returns active legacy `TheaterMindClaim`s that survive alongside dynamic `ideology` / `eros`
/// domains (M03: unified mixed effective view shared across Director UI, analyzer readback,
/// and `@D2` RP prompt projection).
///
/// A legacy claim survives if:
/// 1. Its `axis` has no populated dynamic domain (so a single `eros` entry or partial dynamic
///    domains NEVER suppress surviving legacy claims on uncovered axes), OR
/// 2. The claim is targeted (`target_id`) or conditional (`conditions`), preserving object
///    exceptions and situational rules even when an unscoped dynamic domain exists on that axis.
pub fn surviving_legacy_claims_for_view(view: &TheaterMindActorView) -> Vec<&TheaterMindClaim> {
    let domain_has_prose = |axis: TheaterMindAxis| -> bool {
        view.ideology.domain_ref(axis).is_some_and(|d| {
            !d.foundation.trim().is_empty()
                || !d.anchor_or_boundary.trim().is_empty()
                || !d.fissure_or_tension.trim().is_empty()
        })
    };
    view.claims
        .iter()
        .filter(|c| {
            if !c.active || c.text.trim().is_empty() {
                return false;
            }
            let is_targeted_or_conditional = c
                .target_id
                .as_deref()
                .map(str::trim)
                .is_some_and(|s| !s.is_empty())
                || c.conditions
                    .as_deref()
                    .map(str::trim)
                    .is_some_and(|s| !s.is_empty());
            !domain_has_prose(c.axis) || is_targeted_or_conditional
        })
        .collect()
}

fn contains_negation_or_condition_marker(text: &str) -> bool {
    const ZH_MARKERS: &[&str] = &[
        "不", "非", "未", "无", "别", "绝", "禁", "除非", "但", "条件", "唯独", "除了", "仅当",
        "只有", "切勿", "不能", "不可", "拒绝",
    ];
    if ZH_MARKERS.iter().any(|m| text.contains(m)) {
        return true;
    }
    let lower = text.to_ascii_lowercase();
    if lower.contains("only if") || lower.contains("can't") || lower.contains("won't") {
        return true;
    }
    for token in lower.split(|c: char| !c.is_ascii_alphanumeric()) {
        if matches!(
            token,
            "not" | "never" | "unless" | "except" | "without" | "cannot" | "forbid" | "refuse"
        ) {
            return true;
        }
    }
    false
}

fn dropped_suffix_qualifies_preceding(dropped: &str) -> bool {
    let trimmed = dropped.trim_start();
    if trimmed.is_empty() {
        return false;
    }
    const QUALIFIERS: &[&str] = &[
        "但", "除非", "不过", "然而", "条件", "（条件", "(条件", "唯独", "除了", "仅当", "只有",
        "但是", "却", "反倒", "否则",
    ];
    if QUALIFIERS.iter().any(|q| trimmed.contains(q)) {
        return true;
    }
    let lower = trimmed.to_ascii_lowercase();
    ["unless", "except", "but ", "however", "only if", "not "]
        .iter()
        .any(|q| lower.contains(q))
}

fn split_complete_sentences(text: &str) -> Vec<&str> {
    let mut parts = Vec::new();
    let mut start = 0usize;
    let bytes = text.as_bytes();
    for (idx, ch) in text.char_indices() {
        let is_zh_term = matches!(ch, '。' | '！' | '？' | '；');
        let is_en_term = matches!(ch, '.' | '!' | '?' | ';')
            && bytes
                .get(idx + ch.len_utf8())
                .map_or(true, |b| b.is_ascii_whitespace());
        if is_zh_term || is_en_term {
            let end = idx + ch.len_utf8();
            let seg = text[start..end].trim();
            if !seg.is_empty() {
                parts.push(seg);
            }
            start = end;
        }
    }
    if start < text.len() {
        let tail = text[start..].trim();
        if !tail.is_empty() {
            parts.push(tail);
        }
    }
    parts
}

fn fit_cue_clause_negation_safe(
    clause: &str,
    budget_chars: usize,
    budget_tokens: usize,
    allow_plain_fallback: bool,
) -> Option<String> {
    if budget_chars < 4 || budget_tokens == 0 {
        return None;
    }
    let fits = |s: &str| -> bool {
        !s.is_empty()
            && s.chars().count() <= budget_chars
            && estimate_domain_tokens(s) <= budget_tokens
    };
    if fits(clause) {
        return Some(clause.to_string());
    }

    // Try taking a prefix of complete sentences ONLY if the dropped suffix does NOT carry
    // a contrastive/conditional qualifier that would alter or flip the retained prefix.
    let sentences = split_complete_sentences(clause);
    if sentences.len() > 1 {
        let mut prefix = String::new();
        let mut kept_count = 0usize;
        for seg in &sentences {
            let candidate = if prefix.is_empty() {
                (*seg).to_string()
            } else {
                format!("{prefix}{seg}")
            };
            if fits(&candidate) {
                prefix = candidate;
                kept_count += 1;
            } else {
                break;
            }
        }
        if kept_count > 0 && kept_count < sentences.len() {
            let dropped = sentences[kept_count..].join("");
            if !dropped_suffix_qualifies_preceding(&dropped) {
                return Some(prefix);
            }
            // Dropped suffix qualifies/negates the prefix -> drop the entire clause!
            return None;
        }
    }

    // Never mid-sentence truncate any clause containing negation or condition markers.
    if !allow_plain_fallback || contains_negation_or_condition_marker(clause) {
        return None;
    }

    // Pure non-negated, unconditional fallback (only when actor has 0 cues emitted so far).
    let mut cap = budget_chars;
    while cap >= 4 {
        let clipped = truncate_unicode_chars(clause, cap);
        if !clipped.trim().is_empty() && fits(&clipped) {
            return Some(clipped);
        }
        cap = cap.saturating_sub(8);
    }
    None
}

fn build_actor_priority_cue_clauses(view: &TheaterMindActorView) -> Vec<String> {
    let mut priority_1: Vec<String> = Vec::new();
    let mut priority_2: Vec<String> = Vec::new();
    let mut priority_3: Vec<String> = Vec::new();

    // Priority 1a: Scoped beliefs (omit `Unaware` unknown-unknowns so we never leak secrets).
    for b in view.beliefs.iter().filter(|b| b.superseded_by.is_none()) {
        let detail = b.believed_detail.trim();
        let piece = match b.level {
            TheaterAwarenessLevel::Known => (!detail.is_empty()).then(|| format!("已知：{detail}")),
            TheaterAwarenessLevel::PartiallyInformed => {
                let q = b
                    .open_question
                    .as_deref()
                    .map(str::trim)
                    .filter(|s| !s.is_empty());
                match (detail.is_empty(), q) {
                    (false, Some(q)) => Some(format!("线索：{detail}（疑问：{q}）")),
                    (false, None) => Some(format!("部分得知：{detail}")),
                    (true, Some(q)) => Some(format!("疑问：{q}")),
                    (true, None) => None,
                }
            }
            TheaterAwarenessLevel::Misled => {
                (!detail.is_empty()).then(|| format!("误以为：{detail}"))
            }
            TheaterAwarenessLevel::Unaware => b
                .open_question
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(|q| format!("疑问：{q}")),
        };
        if let Some(p) = piece {
            priority_1.push(format!("- 认知边界：{p}"));
        }
    }

    // Priority 1b: Active grounded agendas (intent/opportunity/action only).
    for a in view.agendas.iter().filter(|a| {
        matches!(
            a.status,
            TheaterMindAgendaStatus::Intent
                | TheaterMindAgendaStatus::Opportunity
                | TheaterMindAgendaStatus::Action
        ) && !a.intent.trim().is_empty()
    }) {
        priority_1.push(format!("- 当前动向：{}", a.intent.trim()));
    }

    // Priority 1c: Targeted or conditional surviving legacy claims (object exceptions & conditions).
    let surviving_legacy = surviving_legacy_claims_for_view(view);
    for c in &surviving_legacy {
        let is_scoped = c
            .target_id
            .as_deref()
            .map(str::trim)
            .is_some_and(|s| !s.is_empty())
            || c.conditions
                .as_deref()
                .map(str::trim)
                .is_some_and(|s| !s.is_empty());
        if is_scoped {
            let mut piece = c.text.trim().to_string();
            if let Some(cond) = c
                .conditions
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
            {
                piece.push_str(&format!("（条件：{cond}）"));
            }
            priority_1.push(format!("- {}：{piece}", c.axis.cue_label_zh()));
        }
    }

    // Priority 2: Unified per-axis dynamic ideology OR surviving unscoped legacy claims (strictly zero-jargon).
    let join_parts = |parts: &[(&str, &str)]| -> String {
        parts
            .iter()
            .filter_map(|(k, v)| {
                let vt = v.trim();
                if vt.is_empty() {
                    None
                } else if k.is_empty() {
                    Some(vt.to_string())
                } else {
                    Some(format!("{k}{vt}"))
                }
            })
            .collect::<Vec<_>>()
            .join("；")
    };

    for axis in [
        TheaterMindAxis::Field,
        TheaterMindAxis::Ontology,
        TheaterMindAxis::Epistemology,
        TheaterMindAxis::Teleology,
    ] {
        let dynamic_line = match axis {
            TheaterMindAxis::Field => view.ideology.fieldology.as_ref().and_then(|field| {
                let s = join_parts(&[
                    ("", &field.foundation),
                    ("忌讳与边界：", &field.anchor_or_boundary),
                    ("当下松动：", &field.fissure_or_tension),
                ]);
                (!s.is_empty()).then(|| format!("- 规则与忌讳：{s}"))
            }),
            TheaterMindAxis::Ontology => view.ideology.ontology.as_ref().and_then(|onto| {
                let s = join_parts(&[
                    ("", &onto.foundation),
                    ("自我锚点：", &onto.anchor_or_boundary),
                    ("内在撕扯：", &onto.fissure_or_tension),
                ]);
                (!s.is_empty()).then(|| format!("- 在意与执念：{s}"))
            }),
            TheaterMindAxis::Epistemology => {
                view.ideology.epistemology.as_ref().and_then(|epis| {
                    let s = join_parts(&[
                        ("", &epis.foundation),
                        ("自圆其说：", &epis.anchor_or_boundary),
                        ("容易忽略：", &epis.fissure_or_tension),
                    ]);
                    (!s.is_empty()).then(|| format!("- 判断与自欺：{s}"))
                })
            }
            TheaterMindAxis::Teleology => view.ideology.teleology.as_ref().and_then(|tele| {
                let s = join_parts(&[
                    ("", &tele.foundation),
                    ("代价与红线：", &tele.anchor_or_boundary),
                    ("嘴上与心底拉扯：", &tele.fissure_or_tension),
                ]);
                (!s.is_empty()).then(|| format!("- 取舍与暗流：{s}"))
            }),
        };

        if let Some(line) = dynamic_line {
            priority_2.push(line);
        } else {
            let unscoped_axis_texts: Vec<String> = surviving_legacy
                .iter()
                .filter(|c| {
                    c.axis == axis
                        && c.target_id
                            .as_deref()
                            .map(str::trim)
                            .unwrap_or("")
                            .is_empty()
                        && c.conditions
                            .as_deref()
                            .map(str::trim)
                            .unwrap_or("")
                            .is_empty()
                })
                .map(|c| c.text.trim().to_string())
                .collect();
            if !unscoped_axis_texts.is_empty() {
                priority_2.push(format!(
                    "- {}：{}",
                    axis.cue_label_zh(),
                    unscoped_axis_texts.join("；")
                ));
            }
        }
    }

    // Priority 3: Dedicated Eros (strictly zero-jargon) and avowed/recognized interpretations.
    if let Some(ref eros) = view.ideology.eros {
        let s = join_parts(&[
            ("", &eros.love_vs_lust_split),
            ("渴望与沉溺：", &eros.desire_vs_jouissance),
            ("敏感开关：", &eros.intimacy_taboo_and_trigger),
        ]);
        if !s.is_empty() {
            priority_3.push(format!("- 亲密与爱欲：{s}"));
        }
    }
    let avowed_interps: Vec<&str> = view
        .interpretations
        .iter()
        .filter(|i| {
            !i.director_only
                && i.awareness != TheaterMindAwarenessKind::ImplicitHypothesis
                && !i.hypothesis.trim().is_empty()
        })
        .map(|i| i.hypothesis.trim())
        .collect();
    if !avowed_interps.is_empty() {
        priority_3.push(format!("- 自述理解：{}", avowed_interps.join("；")));
    }

    let mut out = Vec::with_capacity(priority_1.len() + priority_2.len() + priority_3.len());
    out.extend(priority_1);
    out.extend(priority_2);
    out.extend(priority_3);
    out
}

/// Project bounded acting cues (`<= max_chars` Unicode characters total) for `@D2` injection.
///
/// - NEVER includes `ImplicitHypothesis` / `director_only` analyses, confidence scores,
///   unknown-unknown secrets, or unconfirmed `MindEvent` proposals as facts.
/// - Under `restricted == true`, projects ONLY actors in `present_actor_keys` (and returns
///   empty if `!presence_known`).
/// - Omits empty headers (returns empty `Vec` if nothing grounded).
pub fn project_living_mind_prompt_cues(
    journal: &TheaterMindJournal,
    ancestor_node_ids: &[String],
    restricted: bool,
    present_actor_keys: &[String],
    presence_known: bool,
    max_chars: usize,
) -> Vec<(String, String)> {
    project_living_mind_prompt_cues_with_budgets(
        journal,
        ancestor_node_ids,
        restricted,
        present_actor_keys,
        presence_known,
        max_chars,
        max_chars.max(DEFAULT_LIVING_MIND_CUE_MAX_TOKENS),
    )
}

/// Dual-budget round-robin whole-sentence negation-safe `@D2` cue projection (M12).
///
/// Enforces BOTH `max_chars` and `max_tokens` (`estimate_domain_tokens`), distributes cues
/// round-robin across visible actors so actor #1 cannot starve later onstage actors, merges
/// dynamic domains with surviving legacy claims per axis, and drops whole clauses whenever
/// clipping would truncate negation or condition markers.
pub fn project_living_mind_prompt_cues_with_budgets(
    journal: &TheaterMindJournal,
    ancestor_node_ids: &[String],
    restricted: bool,
    present_actor_keys: &[String],
    presence_known: bool,
    max_chars: usize,
    max_tokens: usize,
) -> Vec<(String, String)> {
    if max_chars == 0 || max_tokens == 0 {
        return Vec::new();
    }
    if restricted && !presence_known {
        return Vec::new();
    }

    let present_set: HashSet<String> = present_actor_keys
        .iter()
        .map(|k| normalize_ontology_npc_key(k))
        .filter(|k| !k.is_empty())
        .collect();
    if restricted && present_set.is_empty() {
        return Vec::new();
    }

    // Player-visible replay: automatically strips `ImplicitHypothesis`, `director_only`, and unconfirmed Events.
    let views = replay_mind_journal_for_path(journal, ancestor_node_ids, None, false);

    struct ActorSlot {
        header: String,
        header_chars: usize,
        header_tokens: usize,
        pending: VecDeque<String>,
        emitted: Vec<String>,
    }

    let mut slots: Vec<ActorSlot> = Vec::new();
    for view in views {
        if restricted {
            let is_present = [view.actor.canonical_name.as_str(), view.actor.actor_id.as_str()]
                .into_iter()
                .chain(view.actor.aliases.iter().map(String::as_str))
                .any(|name| {
                    let key = normalize_ontology_npc_key(name);
                    !key.is_empty() && present_set.contains(&key)
                });
            if !is_present {
                continue;
            }
        }
        let clauses = build_actor_priority_cue_clauses(&view);
        if clauses.is_empty() {
            continue;
        }
        let header = format!("[角色意识 · {}]", view.actor.canonical_name.trim());
        let header_chars = header.chars().count();
        let header_tokens = estimate_domain_tokens(&header);
        slots.push(ActorSlot {
            header,
            header_chars,
            header_tokens,
            pending: VecDeque::from(clauses),
            emitted: Vec::new(),
        });
    }

    if slots.is_empty() {
        return Vec::new();
    }

    let total_used_chars = |slots: &[ActorSlot]| -> usize {
        slots
            .iter()
            .filter(|s| !s.emitted.is_empty())
            .map(|s| {
                let body_chars: usize = s.emitted.iter().map(|l| l.chars().count()).sum::<usize>()
                    + s.emitted.len().saturating_sub(1);
                s.header_chars + 1 + body_chars
            })
            .sum()
    };

    let total_used_tokens = |slots: &[ActorSlot]| -> usize {
        slots
            .iter()
            .filter(|s| !s.emitted.is_empty())
            .map(|s| {
                let body = s.emitted.join("\n");
                estimate_domain_tokens(&format!("{}\n{body}", s.header))
            })
            .sum()
    };

    // Round-robin pass: give every visible actor cue #1 before any actor gets cue #2, etc.
    loop {
        let mut made_progress = false;
        for idx in 0..slots.len() {
            let cur_chars = total_used_chars(&slots);
            let cur_tokens = total_used_tokens(&slots);
            if cur_chars >= max_chars || cur_tokens >= max_tokens {
                break;
            }
            let is_first = slots[idx].emitted.is_empty();
            let overhead_chars = if is_first {
                slots[idx].header_chars + 1
            } else {
                1 // newline separator
            };
            let overhead_tokens = if is_first {
                slots[idx].header_tokens + 1
            } else {
                1
            };
            let Some(rem_chars) = max_chars.checked_sub(cur_chars + overhead_chars) else {
                continue;
            };
            let Some(rem_tokens) = max_tokens.checked_sub(cur_tokens + overhead_tokens) else {
                continue;
            };
            if rem_chars < 4 || rem_tokens == 0 {
                continue;
            }

            while let Some(candidate) = slots[idx].pending.pop_front() {
                if let Some(fitted) = fit_cue_clause_negation_safe(
                    &candidate,
                    rem_chars,
                    rem_tokens,
                    is_first,
                ) {
                    slots[idx].emitted.push(fitted);
                    // Double-check exact combined char & token ceilings after adding.
                    if total_used_chars(&slots) <= max_chars
                        && total_used_tokens(&slots) <= max_tokens
                    {
                        made_progress = true;
                        break;
                    } else {
                        slots[idx].emitted.pop();
                    }
                }
            }
        }
        if !made_progress {
            break;
        }
    }

    slots
        .into_iter()
        .filter(|s| !s.emitted.is_empty())
        .map(|s| (s.header, s.emitted.join("\n")))
        .collect()
}

fn find_ascii_ci(haystack: &str, needle: &str) -> Option<usize> {
    let nlen = needle.len();
    if nlen == 0 {
        return Some(0);
    }
    if haystack.len() < nlen {
        return None;
    }
    for (idx, _) in haystack.char_indices() {
        if idx + nlen > haystack.len() {
            break;
        }
        if haystack.is_char_boundary(idx + nlen)
            && haystack[idx..idx + nlen].eq_ignore_ascii_case(needle)
        {
            return Some(idx);
        }
    }
    None
}

fn rfind_ascii_ci(haystack: &str, needle: &str) -> Option<usize> {
    let nlen = needle.len();
    if nlen == 0 {
        return Some(haystack.len());
    }
    if haystack.len() < nlen {
        return None;
    }
    let mut last = None;
    for (idx, _) in haystack.char_indices() {
        if idx + nlen > haystack.len() {
            break;
        }
        if haystack.is_char_boundary(idx + nlen)
            && haystack[idx..idx + nlen].eq_ignore_ascii_case(needle)
        {
            last = Some(idx);
        }
    }
    last
}

/// Strip leading and trailing reasoning XML blocks (`<think>`, `<thinking>`, `<think_nya>`,
/// `<thought>`, `<reasoning>`, case-insensitive, including repeated blocks) without touching
/// JSON payloads or accepting arbitrary freeform prose.
fn strip_outer_reasoning_xml_blocks(input: &str) -> &str {
    const REASONING_TAGS: &[&str] = &["thinking", "think_nya", "think", "thought", "reasoning"];
    let mut s = input.trim().trim_start_matches('\u{feff}').trim();

    loop {
        let mut stripped_any = false;

        // 1. Strip repeated leading `<tag ...>...</tag>` blocks.
        if s.starts_with('<') {
            for &tag in REASONING_TAGS {
                let prefix_len = 1 + tag.len();
                if s.len() > prefix_len
                    && s.is_char_boundary(prefix_len)
                    && s[1..prefix_len].eq_ignore_ascii_case(tag)
                {
                    let next_byte = s.as_bytes()[prefix_len];
                    if next_byte == b'>' || next_byte.is_ascii_whitespace() {
                        if let Some(open_end_rel) = s[prefix_len..].find('>') {
                            let body_start = prefix_len + open_end_rel + 1;
                            let close_tag = format!("</{tag}>");
                            if let Some(close_rel) = find_ascii_ci(&s[body_start..], &close_tag) {
                                let after_close = body_start + close_rel + close_tag.len();
                                s = s[after_close..].trim().trim_start_matches('\u{feff}').trim();
                                stripped_any = true;
                                break;
                            }
                        }
                    }
                }
            }
        }

        // 2. Strip repeated trailing `<tag ...>...</tag>` blocks.
        if !stripped_any && s.ends_with('>') {
            for &tag in REASONING_TAGS {
                let close_tag = format!("</{tag}>");
                if s.len() >= close_tag.len()
                    && s.is_char_boundary(s.len() - close_tag.len())
                    && s[s.len() - close_tag.len()..].eq_ignore_ascii_case(&close_tag)
                {
                    let before_close = &s[..s.len() - close_tag.len()];
                    let open_prefix = format!("<{tag}");
                    if let Some(open_idx) = rfind_ascii_ci(before_close, &open_prefix) {
                        let after_name = open_idx + open_prefix.len();
                        if after_name < before_close.len() {
                            let nb = before_close.as_bytes()[after_name];
                            if (nb == b'>' || nb.is_ascii_whitespace())
                                && before_close[after_name..].contains('>')
                            {
                                s = before_close[..open_idx]
                                    .trim()
                                    .trim_start_matches('\u{feff}')
                                    .trim();
                                stripped_any = true;
                                break;
                            }
                        }
                    }
                }
            }
        }

        if !stripped_any {
            break;
        }
    }

    s
}

fn extract_fenced_json_object(input: &str) -> Option<&str> {
    // Prefer an explicit ```json fence (case-insensitive), even after a brief preamble.
    let mut search_from = 0usize;
    while let Some(rel) = find_ascii_ci(&input[search_from..], "```json") {
        let fence_start = search_from + rel;
        let after_marker = &input[fence_start + 7..];
        let body_start_rel = after_marker
            .find('\n')
            .map(|idx| idx + 1)
            .unwrap_or(0);
        let rest = &after_marker[body_start_rel..];
        if let Some(close_rel) = rest.find("```") {
            let body = rest[..close_rel]
                .trim()
                .trim_start_matches('\u{feff}')
                .trim();
            if body.starts_with('{') && body.ends_with('}') {
                return Some(body);
            }
            search_from = fence_start + 7 + body_start_rel + close_rel + 3;
        } else {
            break;
        }
    }
    None
}

fn extract_strict_json_slice(raw: &str) -> Result<&str, String> {
    let trimmed = strip_outer_reasoning_xml_blocks(raw);
    if trimmed.is_empty() {
        return Err("empty analyzer response".into());
    }
    if let Some(stripped) = trimmed.strip_prefix("```") {
        let after_lang = stripped
            .find('\n')
            .map(|idx| &stripped[idx + 1..])
            .unwrap_or(stripped);
        let body = after_lang
            .rsplit_once("```")
            .map(|(head, _)| head)
            .unwrap_or(after_lang)
            .trim()
            .trim_start_matches('\u{feff}')
            .trim();
        if body.starts_with('{') && body.ends_with('}') {
            return Ok(body);
        }
        return Err("fenced analyzer response does not contain a JSON object".into());
    }
    if trimmed.starts_with('{') && trimmed.ends_with('}') {
        return Ok(trimmed);
    }
    if let Some(fenced_body) = extract_fenced_json_object(trimmed) {
        return Ok(fenced_body);
    }
    Err("analyzer response is not a strict JSON object".into())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum JsonContainer {
    Object,
    Array,
}

fn skip_ws_and_line_comments(chars: &[char], mut idx: usize) -> usize {
    let len = chars.len();
    while idx < len {
        if chars[idx].is_whitespace() {
            idx += 1;
        } else if idx + 1 < len && chars[idx] == '/' && chars[idx + 1] == '/' {
            idx += 2;
            while idx < len && chars[idx] != '\n' {
                idx += 1;
            }
        } else {
            break;
        }
    }
    idx
}

fn is_bare_ascii_key_at(chars: &[char], start: usize) -> bool {
    let len = chars.len();
    if start >= len || !(chars[start].is_ascii_alphabetic() || chars[start] == '_') {
        return false;
    }
    let mut end = start + 1;
    while end < len && (chars[end].is_ascii_alphanumeric() || chars[end] == '_') {
        end += 1;
    }
    // Accept both `bareKey:` and missing-opening-quote `bareKey":` / `bareKey':`.
    if end < len && matches!(chars[end], '"' | '\'') {
        end += 1;
    }
    let after_ws = skip_ws_and_line_comments(chars, end);
    after_ws < len && chars[after_ws] == ':'
}

fn is_valid_json_value_start(chars: &[char], start: usize) -> bool {
    let len = chars.len();
    if start >= len {
        return false;
    }
    match chars[start] {
        '"' | '\'' | '{' | '[' | ']' | '}' | '-' | '0'..='9' => true,
        't' => chars.get(start..start + 4) == Some(&['t', 'r', 'u', 'e']),
        'f' => chars.get(start..start + 5) == Some(&['f', 'a', 'l', 's', 'e']),
        'n' => chars.get(start..start + 4) == Some(&['n', 'u', 'l', 'l']),
        _ => false,
    }
}

/// Deterministic, syntax-only repair for common LLM JSON formatting slips on an
/// already-extracted `{...}` object slice. Invoked ONLY when strict `serde_json::from_str`
/// fails, and never invents values or coerces free text into JSON:
/// - Inside `"..."` strings (honoring `\` escapes): escapes raw unescaped control chars
///   (`\n`, `\r`, `\t`, and other `< 0x20`) and lookahead-verified unescaped inner ASCII `"`.
/// - Outside strings: strips `// ...` line comments (never touching URLs inside strings),
///   drops trailing and duplicate/stray commas (`,}` / `,]` / `,,` / `{,` / `[,`), and
///   quotes bare or single-quoted ASCII identifier keys in `Object` key position when
///   immediately followed (after optional whitespace/comments) by `:`.
fn repair_living_mind_json_syntax(raw: &str) -> String {
    let chars: Vec<char> = raw.chars().collect();
    let len = chars.len();
    let mut out = String::with_capacity(raw.len() + 64);
    let mut stack: Vec<JsonContainer> = Vec::new();
    let mut in_string = false;
    let mut string_is_key = false;
    let mut escaped = false;
    let mut expecting_key = false;
    let mut after_open_or_comma = false;
    let mut i = 0;

    while i < len {
        let ch = chars[i];
        if in_string {
            if escaped {
                match ch {
                    '\n' => out.push('n'),
                    '\r' => out.push('r'),
                    '\t' => out.push('t'),
                    c if (c as u32) < 0x20 => {
                        out.push_str(&format!("u{:04x}", c as u32));
                    }
                    c => out.push(c),
                }
                escaped = false;
            } else {
                match ch {
                    '\\' => {
                        out.push('\\');
                        escaped = true;
                    }
                    '"' => {
                        let next = skip_ws_and_line_comments(&chars, i + 1);
                        let is_closing = if next >= len {
                            true
                        } else {
                            match chars[next] {
                                ':' => string_is_key,
                                '}' | ']' => !string_is_key,
                                ',' => {
                                    if string_is_key {
                                        false
                                    } else {
                                        // Peek past `,` (and any duplicate commas/ws/comments) to
                                        // distinguish a real field/element separator from an
                                        // unescaped inner quote like `"她说了"好的", 然后才坐下"`.
                                        let mut after_comma =
                                            skip_ws_and_line_comments(&chars, next + 1);
                                        while after_comma < len && chars[after_comma] == ',' {
                                            after_comma =
                                                skip_ws_and_line_comments(&chars, after_comma + 1);
                                        }
                                        match stack.last() {
                                            Some(JsonContainer::Object) => {
                                                after_comma < len
                                                    && (matches!(
                                                        chars[after_comma],
                                                        '"' | '\'' | '}' | ']'
                                                    ) || is_bare_ascii_key_at(&chars, after_comma))
                                            }
                                            Some(JsonContainer::Array) => {
                                                is_valid_json_value_start(&chars, after_comma)
                                            }
                                            None => true,
                                        }
                                    }
                                }
                                _ => false,
                            }
                        };
                        if is_closing {
                            out.push('"');
                            in_string = false;
                            string_is_key = false;
                        } else {
                            out.push_str("\\\"");
                        }
                    }
                    '\n' => out.push_str("\\n"),
                    '\r' => out.push_str("\\r"),
                    '\t' => out.push_str("\\t"),
                    c if (c as u32) < 0x20 => {
                        out.push_str(&format!("\\u{:04x}", c as u32));
                    }
                    c => out.push(c),
                }
            }
            i += 1;
            continue;
        }

        if ch.is_whitespace() {
            out.push(ch);
            i += 1;
            continue;
        }

        // Strip outside-string `// ...` line comments up to `\n` (preserve `\n` for line counts).
        if ch == '/' && i + 1 < len && chars[i + 1] == '/' {
            i += 2;
            while i < len && chars[i] != '\n' {
                i += 1;
            }
            continue;
        }

        match ch {
            '\\' if i + 1 < len && chars[i + 1] == '"' => {
                // Drop a stray backslash immediately before an opening string quote outside strings
                // (e.g. `intent":\"守住…"` emitted by LLMs).
                i += 1;
            }
            '"' => {
                out.push('"');
                in_string = true;
                string_is_key =
                    expecting_key && matches!(stack.last(), Some(JsonContainer::Object));
                escaped = false;
                expecting_key = false;
                after_open_or_comma = false;
                i += 1;
            }
            '{' => {
                out.push('{');
                stack.push(JsonContainer::Object);
                expecting_key = true;
                after_open_or_comma = true;
                i += 1;
            }
            '[' => {
                out.push('[');
                stack.push(JsonContainer::Array);
                expecting_key = false;
                after_open_or_comma = true;
                i += 1;
            }
            '}' | ']' => {
                out.push(ch);
                stack.pop();
                expecting_key = false;
                after_open_or_comma = false;
                i += 1;
            }
            ':' => {
                out.push(':');
                expecting_key = false;
                after_open_or_comma = false;
                i += 1;
            }
            ',' => {
                if after_open_or_comma {
                    // Drop duplicate or stray leading comma (`,,`, `{,`, `[,`).
                    i += 1;
                    continue;
                }
                let mut peek = skip_ws_and_line_comments(&chars, i + 1);
                while peek < len && chars[peek] == ',' {
                    peek = skip_ws_and_line_comments(&chars, peek + 1);
                }
                if peek >= len || matches!(chars[peek], '}' | ']') {
                    // Drop trailing comma before closing delimiter.
                    expecting_key = false;
                } else {
                    out.push(',');
                    expecting_key = matches!(stack.last(), Some(JsonContainer::Object));
                    after_open_or_comma = true;
                }
                i += 1;
            }
            '\'' if expecting_key && matches!(stack.last(), Some(JsonContainer::Object)) => {
                if i + 1 < len && (chars[i + 1].is_ascii_alphabetic() || chars[i + 1] == '_') {
                    let mut end = i + 2;
                    while end < len
                        && (chars[end].is_ascii_alphanumeric() || chars[end] == '_')
                    {
                        end += 1;
                    }
                    if end < len && chars[end] == '\'' {
                        let after_ws = skip_ws_and_line_comments(&chars, end + 1);
                        if after_ws < len && chars[after_ws] == ':' {
                            out.push('"');
                            for &id_ch in &chars[i + 1..end] {
                                out.push(id_ch);
                            }
                            out.push('"');
                            expecting_key = false;
                            after_open_or_comma = false;
                            i = end + 1;
                            continue;
                        }
                    }
                }
                out.push(ch);
                expecting_key = false;
                after_open_or_comma = false;
                i += 1;
            }
            _ => {
                if expecting_key
                    && matches!(stack.last(), Some(JsonContainer::Object))
                    && (ch.is_ascii_alphabetic() || ch == '_')
                {
                    let mut end = i + 1;
                    while end < len
                        && (chars[end].is_ascii_alphanumeric() || chars[end] == '_')
                    {
                        end += 1;
                    }
                    let mut scan_end = end;
                    if scan_end < len && matches!(chars[scan_end], '"' | '\'') {
                        scan_end += 1;
                    }
                    let after_ws = skip_ws_and_line_comments(&chars, scan_end);
                    if after_ws < len && chars[after_ws] == ':' {
                        out.push('"');
                        for &id_ch in &chars[i..end] {
                            out.push(id_ch);
                        }
                        out.push('"');
                        expecting_key = false;
                        after_open_or_comma = false;
                        i = scan_end;
                        continue;
                    }
                }
                out.push(ch);
                expecting_key = false;
                after_open_or_comma = false;
                i += 1;
            }
        }
    }

    out
}

fn format_json_error_near_snippet(source: &str, line: usize, column: usize) -> String {
    if source.is_empty() {
        return "<empty>".to_string();
    }
    let target_line = line.max(1);
    let mut cur_line = 1usize;
    let mut line_start_byte = 0usize;
    if target_line > 1 {
        for (byte_idx, ch) in source.char_indices() {
            if ch == '\n' {
                cur_line += 1;
                if cur_line == target_line {
                    line_start_byte = byte_idx + 1;
                    break;
                }
            }
        }
        if cur_line < target_line {
            line_start_byte = source.len();
        }
    }
    let mut center_byte = line_start_byte
        .saturating_add(column.saturating_sub(1))
        .min(source.len());
    while center_byte > 0 && !source.is_char_boundary(center_byte) {
        center_byte -= 1;
    }
    let before: Vec<char> = source[..center_byte].chars().collect();
    let after: Vec<char> = source[center_byte..].chars().collect();
    let before_start = before.len().saturating_sub(40);
    let after_end = after.len().min(40);
    let mut snippet = String::with_capacity(96);
    if before_start > 0 {
        snippet.push('…');
    }
    for &ch in &before[before_start..] {
        match ch {
            '\r' | '\n' => snippet.push_str("\\n"),
            c => snippet.push(c),
        }
    }
    snippet.push_str("<<<");
    for &ch in &after[..after_end] {
        match ch {
            '\r' | '\n' => snippet.push_str("\\n"),
            c => snippet.push(c),
        }
    }
    if after_end < after.len() {
        snippet.push('…');
    }
    snippet
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawAnalyzerPayload {
    schema_version: u32,
    #[serde(default, alias = "deltas")]
    actors: Vec<RawAnalyzerActorDelta>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawAnalyzerActorDelta {
    actor_id: String,
    #[serde(default)]
    base_revision: u64,
    #[serde(default)]
    ops: Vec<TheaterMindDeltaOp>,
}

fn clamp_mind_prose(raw: &str, max_chars: usize) -> String {
    let trimmed = raw.trim();
    if max_chars == 0 || trimmed.is_empty() {
        return String::new();
    }
    let chars: Vec<char> = trimmed.chars().collect();
    if chars.len() <= max_chars {
        return trimmed.to_string();
    }
    if max_chars == 1 {
        return "…".to_string();
    }
    let keep = max_chars - 1;
    let window_floor = keep.saturating_sub(keep / 4).max(1);
    let mut cut = keep;
    for idx in (window_floor..keep).rev() {
        if matches!(
            chars[idx],
            '。' | '！' | '？' | '；' | '，' | '、' | '.' | '!' | '?' | ';' | ',' | ' '
        ) {
            cut = idx;
            break;
        }
    }
    while cut > 1
        && matches!(
            chars[cut - 1],
            ' ' | '\t' | '\n' | '\r' | '，' | '、' | '；' | ',' | ';' | ':' | '：'
        )
    {
        cut -= 1;
    }
    let mut out: String = chars[..cut].iter().collect();
    out.push('…');
    out
}

fn clamp_mind_prose_list(list: &mut Vec<String>, max_item_chars: usize) {
    if list.len() > MAX_MIND_LIST_ITEMS {
        list.truncate(MAX_MIND_LIST_ITEMS);
    }
    for item in list.iter_mut() {
        *item = clamp_mind_prose(item, max_item_chars);
    }
}

fn clamp_analyzer_ops_in_place(ops: &mut Vec<TheaterMindDeltaOp>) {
    if ops.len() > MAX_MIND_OPS_PER_DELTA {
        ops.truncate(MAX_MIND_OPS_PER_DELTA);
    }
    for op in ops.iter_mut() {
        match op {
            TheaterMindDeltaOp::RecordObservation {
                conditions,
                text,
                basis,
                evidence_ids,
                resistance_factors,
                ..
            } => {
                *text = clamp_mind_prose(text, MAX_MIND_TEXT_CHARS);
                *basis = clamp_mind_prose(basis, MAX_MIND_TEXT_CHARS);
                if let Some(cond) = conditions.as_mut() {
                    *cond = clamp_mind_prose(cond, MAX_MIND_TEXT_CHARS);
                }
                clamp_mind_prose_list(resistance_factors, MAX_MIND_TEXT_CHARS);
                if evidence_ids.len() > MAX_MIND_LIST_ITEMS {
                    evidence_ids.truncate(MAX_MIND_LIST_ITEMS);
                }
            }
            TheaterMindDeltaOp::RecordTension {
                counterexample,
                evidence_ids,
                resistance_factor,
                ..
            } => {
                *counterexample = clamp_mind_prose(counterexample, MAX_MIND_TEXT_CHARS);
                if let Some(rf) = resistance_factor.as_mut() {
                    *rf = clamp_mind_prose(rf, MAX_MIND_TEXT_CHARS);
                }
                if evidence_ids.len() > MAX_MIND_LIST_ITEMS {
                    evidence_ids.truncate(MAX_MIND_LIST_ITEMS);
                }
            }
            TheaterMindDeltaOp::ProposeInterpretation {
                hypothesis,
                alternatives,
                support_evidence_ids,
                counter_evidence_ids,
                ..
            } => {
                *hypothesis = clamp_mind_prose(hypothesis, MAX_MIND_TEXT_CHARS);
                clamp_mind_prose_list(alternatives, MAX_MIND_TEXT_CHARS);
                if support_evidence_ids.len() > MAX_MIND_LIST_ITEMS {
                    support_evidence_ids.truncate(MAX_MIND_LIST_ITEMS);
                }
                if counter_evidence_ids.len() > MAX_MIND_LIST_ITEMS {
                    counter_evidence_ids.truncate(MAX_MIND_LIST_ITEMS);
                }
            }
            TheaterMindDeltaOp::RecordBelief {
                believed_detail,
                open_question,
                source,
                evidence_ids,
                ..
            } => {
                *believed_detail = clamp_mind_prose(believed_detail, MAX_MIND_TEXT_CHARS);
                if let Some(q) = open_question.as_mut() {
                    *q = clamp_mind_prose(q, MAX_MIND_TEXT_CHARS);
                }
                *source = clamp_mind_prose(source, MAX_MIND_TEXT_CHARS);
                if evidence_ids.len() > MAX_MIND_LIST_ITEMS {
                    evidence_ids.truncate(MAX_MIND_LIST_ITEMS);
                }
            }
            TheaterMindDeltaOp::SuggestAction {
                intent,
                preconditions,
                authority,
                time_window,
                story_deadline,
                evidence_ids,
                disclosed_to,
                target_ids,
                ..
            } => {
                *intent = clamp_mind_prose(intent, MAX_MIND_TEXT_CHARS);
                *authority = clamp_mind_prose(authority, MAX_MIND_SHORT_TEXT_CHARS);
                if let Some(tw) = time_window.as_mut() {
                    *tw = clamp_mind_prose(tw, MAX_MIND_SHORT_TEXT_CHARS);
                }
                if let Some(sd) = story_deadline.as_mut() {
                    *sd = clamp_mind_prose(sd, MAX_MIND_SHORT_TEXT_CHARS);
                }
                clamp_mind_prose_list(preconditions, MAX_MIND_TEXT_CHARS);
                if target_ids.len() > MAX_MIND_LIST_ITEMS {
                    target_ids.truncate(MAX_MIND_LIST_ITEMS);
                }
                if disclosed_to.len() > MAX_MIND_LIST_ITEMS {
                    disclosed_to.truncate(MAX_MIND_LIST_ITEMS);
                }
                if evidence_ids.len() > MAX_MIND_LIST_ITEMS {
                    evidence_ids.truncate(MAX_MIND_LIST_ITEMS);
                }
            }
            TheaterMindDeltaOp::ProposeEvent {
                origin_node_ids,
                before_claims,
                after_claims,
                retained_claims,
                reinterprets_evidence_ids,
                failing_assumption,
                distinguishing_choice,
                ..
            } => {
                *failing_assumption = clamp_mind_prose(failing_assumption, MAX_MIND_TEXT_CHARS);
                *distinguishing_choice =
                    clamp_mind_prose(distinguishing_choice, MAX_MIND_TEXT_CHARS);
                clamp_mind_prose_list(before_claims, MAX_MIND_TEXT_CHARS);
                clamp_mind_prose_list(after_claims, MAX_MIND_TEXT_CHARS);
                clamp_mind_prose_list(retained_claims, MAX_MIND_TEXT_CHARS);
                if origin_node_ids.len() > MAX_MIND_LIST_ITEMS {
                    origin_node_ids.truncate(MAX_MIND_LIST_ITEMS);
                }
                if reinterprets_evidence_ids.len() > MAX_MIND_LIST_ITEMS {
                    reinterprets_evidence_ids.truncate(MAX_MIND_LIST_ITEMS);
                }
            }
            TheaterMindDeltaOp::UpdateIdeologyDomain {
                tension,
                foundation,
                anchor_or_boundary,
                fissure_or_tension,
                causal_loop,
                failing_premise,
                shift_summary,
                evidence_ids,
                ..
            } => {
                *tension = tension.normalized();
                *foundation = clamp_mind_prose(foundation, MAX_MIND_TEXT_CHARS);
                *anchor_or_boundary = clamp_mind_prose(anchor_or_boundary, MAX_MIND_TEXT_CHARS);
                *fissure_or_tension = clamp_mind_prose(fissure_or_tension, MAX_MIND_TEXT_CHARS);
                if let Some(cl) = causal_loop.as_mut() {
                    *cl = clamp_mind_prose(cl, MAX_MIND_TEXT_CHARS);
                }
                if let Some(fp) = failing_premise.as_mut() {
                    *fp = clamp_mind_prose(fp, MAX_MIND_TEXT_CHARS);
                }
                if let Some(ss) = shift_summary.as_mut() {
                    *ss = clamp_mind_prose(ss, MAX_MIND_TEXT_CHARS);
                }
                if evidence_ids.len() > MAX_MIND_LIST_ITEMS {
                    evidence_ids.truncate(MAX_MIND_LIST_ITEMS);
                }
            }
            TheaterMindDeltaOp::UpdateErosAxis {
                tension,
                love_vs_lust_split,
                desire_vs_jouissance,
                intimacy_taboo_and_trigger,
                failing_premise,
                shift_summary,
                evidence_ids,
                ..
            } => {
                *tension = tension.normalized();
                *love_vs_lust_split = clamp_mind_prose(love_vs_lust_split, MAX_MIND_TEXT_CHARS);
                *desire_vs_jouissance =
                    clamp_mind_prose(desire_vs_jouissance, MAX_MIND_TEXT_CHARS);
                *intimacy_taboo_and_trigger =
                    clamp_mind_prose(intimacy_taboo_and_trigger, MAX_MIND_TEXT_CHARS);
                if let Some(fp) = failing_premise.as_mut() {
                    *fp = clamp_mind_prose(fp, MAX_MIND_TEXT_CHARS);
                }
                if let Some(ss) = shift_summary.as_mut() {
                    *ss = clamp_mind_prose(ss, MAX_MIND_TEXT_CHARS);
                }
                if evidence_ids.len() > MAX_MIND_LIST_ITEMS {
                    evidence_ids.truncate(MAX_MIND_LIST_ITEMS);
                }
            }
            TheaterMindDeltaOp::NoOp { reason } => {
                if let Some(r) = reason.as_mut() {
                    *r = clamp_mind_prose(r, MAX_MIND_TEXT_CHARS);
                }
            }
            TheaterMindDeltaOp::ManualEditClaim { .. }
            | TheaterMindDeltaOp::DirectorConfirmEvent { .. }
            | TheaterMindDeltaOp::DirectorRejectEvent { .. }
            | TheaterMindDeltaOp::DirectorWithdrawEvent { .. }
            | TheaterMindDeltaOp::DirectorSetClaimLock { .. }
            | TheaterMindDeltaOp::DirectorSetIdeologyLock { .. }
            | TheaterMindDeltaOp::DirectorEditIdeologyDomain { .. }
            | TheaterMindDeltaOp::DirectorRevertIdeologyShift { .. }
            | TheaterMindDeltaOp::SettleAgenda { .. }
            | TheaterMindDeltaOp::InvalidateEvidence { .. } => {}
        }
    }
}

/// Deterministically normalize minor LLM JSON type-shape slips inside an already-parsed
/// `living_mind_four` JSON object (never inventing semantic values):
/// - List-of-string fields receiving a single string `"foo"` wrap into `["foo"]` (or `[]` if blank/null).
/// - String fields receiving an array of strings join with `"；"`; required string fields receiving `null` become `""`.
/// - `tension.pulling` receiving `""` / `"none"` / `"null"` / `"无"` is cleared to `None`, and enum
///   tokens in `tension` are trimmed/lowercased.
fn normalize_living_mind_payload_shapes(root: &mut Value) {
    const LIST_FIELDS: &[&str] = &[
        "evidenceIds",
        "targetIds",
        "preconditions",
        "disclosedTo",
        "resistanceFactors",
        "alternatives",
        "supportEvidenceIds",
        "counterEvidenceIds",
        "originNodeIds",
        "beforeClaims",
        "afterClaims",
        "retainedClaims",
        "reinterpretsEvidenceIds",
    ];
    const REQUIRED_STRING_FIELDS: &[&str] = &[
        "foundation",
        "worldHorizon",
        "realVsFacade",
        "truthAndLens",
        "ultimateTelos",
        "anchorOrBoundary",
        "boundaryAndTaboo",
        "selfAnchor",
        "disavowalDefense",
        "sacrificeAndRedline",
        "fissureOrTension",
        "fieldFissure",
        "ontologicalFissure",
        "blindSpot",
        "avowedVsDrive",
        "loveVsLustSplit",
        "desireVsJouissance",
        "intimacyTabooAndTrigger",
        "text",
        "basis",
        "believedDetail",
        "source",
        "intent",
        "authority",
        "hypothesis",
        "counterexample",
        "failingAssumption",
        "distinguishingChoice",
    ];
    const OPTIONAL_STRING_FIELDS: &[&str] = &[
        "causalLoop",
        "failingPremise",
        "shiftSummary",
        "reason",
        "openQuestion",
        "conditions",
        "timeWindow",
        "storyDeadline",
        "resistanceFactor",
    ];

    let Some(root_obj) = root.as_object_mut() else {
        return;
    };
    let actors_key = if root_obj.contains_key("actors") {
        "actors"
    } else if root_obj.contains_key("deltas") {
        "deltas"
    } else {
        return;
    };
    let Some(actors_arr) = root_obj.get_mut(actors_key).and_then(Value::as_array_mut) else {
        return;
    };
    for actor in actors_arr.iter_mut() {
        let Some(actor_obj) = actor.as_object_mut() else {
            continue;
        };
        if let Some(ops_val) = actor_obj.get_mut("ops") {
            match ops_val {
                Value::Null => *ops_val = Value::Array(Vec::new()),
                Value::Object(_) => {
                    let single = ops_val.take();
                    *ops_val = Value::Array(vec![single]);
                }
                _ => {}
            }
        }
        let Some(ops_arr) = actor_obj.get_mut("ops").and_then(Value::as_array_mut) else {
            continue;
        };
        for op in ops_arr.iter_mut() {
            let Some(op_obj) = op.as_object_mut() else {
                continue;
            };
            for &key in LIST_FIELDS {
                if let Some(val) = op_obj.get_mut(key) {
                    match val {
                        Value::Null => *val = Value::Array(Vec::new()),
                        Value::String(s) => {
                            let trimmed = s.trim();
                            if trimmed.is_empty() {
                                *val = Value::Array(Vec::new());
                            } else {
                                *val = Value::Array(vec![Value::String(trimmed.to_string())]);
                            }
                        }
                        Value::Array(items) => {
                            let cleaned: Vec<Value> = items
                                .iter()
                                .filter_map(|el| match el {
                                    Value::String(s) => {
                                        let t = s.trim();
                                        (!t.is_empty()).then(|| Value::String(t.to_string()))
                                    }
                                    Value::Number(n) => Some(Value::String(n.to_string())),
                                    Value::Bool(b) => Some(Value::String(b.to_string())),
                                    _ => None,
                                })
                                .collect();
                            *items = cleaned;
                        }
                        _ => {}
                    }
                }
            }
            for &key in REQUIRED_STRING_FIELDS {
                if let Some(val) = op_obj.get_mut(key) {
                    match val {
                        Value::Null => *val = Value::String(String::new()),
                        Value::Array(items) => {
                            let joined: String = items
                                .iter()
                                .filter_map(|el| el.as_str().map(str::trim).filter(|s| !s.is_empty()))
                                .collect::<Vec<_>>()
                                .join("；");
                            *val = Value::String(joined);
                        }
                        _ => {}
                    }
                }
            }
            for &key in OPTIONAL_STRING_FIELDS {
                if let Some(val) = op_obj.get_mut(key) {
                    if let Value::Array(items) = val {
                        let joined: String = items
                            .iter()
                            .filter_map(|el| el.as_str().map(str::trim).filter(|s| !s.is_empty()))
                            .collect::<Vec<_>>()
                            .join("；");
                        if joined.is_empty() {
                            *val = Value::Null;
                        } else {
                            *val = Value::String(joined);
                        }
                    }
                }
            }
            if matches!(op_obj.get("tension"), Some(Value::Null)) {
                op_obj.remove("tension");
            }
            if let Some(tension_obj) = op_obj.get_mut("tension").and_then(Value::as_object_mut) {
                for enum_key in ["primary", "motion"] {
                    match tension_obj.get_mut(enum_key) {
                        Some(Value::Null) => {
                            tension_obj.remove(enum_key);
                        }
                        Some(Value::String(s)) => {
                            let lc = s.trim().to_ascii_lowercase();
                            if lc.is_empty() || lc == "null" {
                                tension_obj.remove(enum_key);
                            } else {
                                *s = lc;
                            }
                        }
                        _ => {}
                    }
                }
                // Preserve key presence for `"pulling"`: absent means "unchanged (preserve)",
                // whereas explicit `null` / `""` / `"none"` / `"无"` normalizes to `Value::Null`
                // so patch decoding distinguishes explicit clear from omission.
                let explicit_clear_pulling = match tension_obj.get("pulling") {
                    Some(Value::Null) => true,
                    Some(Value::String(s)) => {
                        let lc = s.trim().to_ascii_lowercase();
                        lc.is_empty() || lc == "none" || lc == "null" || lc == "无"
                    }
                    _ => false,
                };
                if explicit_clear_pulling {
                    tension_obj.insert("pulling".into(), Value::Null);
                } else if let Some(Value::String(s)) = tension_obj.get_mut("pulling") {
                    *s = s.trim().to_ascii_lowercase();
                }
            }
        }
    }
}

/// Extract partial `TheaterIdeologyTensionPatch` overlays from normalized raw analyzer JSON
/// BEFORE `serde(default)` runs on `TheaterIdeologyTension`, so omitted or null fields never
/// silently overwrite existing ideology/eros tension vectors with `Order + Anchored`.
fn extract_analyzer_tension_patches(
    root: &Value,
) -> Result<Vec<Vec<Option<TheaterIdeologyTensionPatch>>>, String> {
    let actors_arr = root
        .get("actors")
        .or_else(|| root.get("deltas"))
        .and_then(Value::as_array)
        .map(Vec::as_slice)
        .unwrap_or(&[]);
    let mut per_actor = Vec::with_capacity(actors_arr.len());
    for actor in actors_arr {
        let ops_arr = actor
            .get("ops")
            .and_then(Value::as_array)
            .map(Vec::as_slice)
            .unwrap_or(&[]);
        let mut op_patches = Vec::with_capacity(ops_arr.len());
        for op in ops_arr {
            let op_name = op.get("op").and_then(Value::as_str).unwrap_or("");
            if matches!(op_name, "updateIdeologyDomain" | "updateErosAxis") {
                let patch = match op.get("tension") {
                    None | Some(Value::Null) => TheaterIdeologyTensionPatch::default(),
                    Some(t_val) => {
                        let raw_patch: RawTensionPatch = serde_json::from_value(t_val.clone())
                            .map_err(|e| format!("invalid living_mind_four tension patch: {e}"))?;
                        raw_patch.into()
                    }
                };
                op_patches.push(Some(patch));
            } else {
                op_patches.push(None);
            }
        }
        per_actor.push(op_patches);
    }
    Ok(per_actor)
}

/// Strictly parse `living_mind_four` analyzer JSON into per-actor `TheaterMindDelta`s.
///
/// On parse or schema failure, returns `Err` and NEVER falls back to overwriting cards
/// with free text. Empty `ops` arrays are permitted when evidence is insufficient.
pub fn parse_living_mind_analyzer_json(
    raw: &str,
    node_id: &str,
    request_id: &str,
    source_fingerprint: Option<String>,
) -> Result<Vec<TheaterMindDelta>, String> {
    let json_slice = extract_strict_json_slice(raw)?;
    let mut root_val: Value = match serde_json::from_str(json_slice) {
        Ok(val) => val,
        Err(_) => {
            let repaired = repair_living_mind_json_syntax(json_slice);
            serde_json::from_str(&repaired).map_err(|e| {
                let snippet = format_json_error_near_snippet(&repaired, e.line(), e.column());
                format!("invalid living_mind_four JSON: {e} | near: {snippet}")
            })?
        }
    };
    let Some(obj) = root_val.as_object() else {
        return Err("living_mind_four JSON root must be an object".into());
    };
    if !obj.contains_key("schemaVersion") {
        return Err("missing required schemaVersion field".into());
    }
    if !obj.contains_key("actors") && !obj.contains_key("deltas") {
        return Err("missing required actors array".into());
    }

    normalize_living_mind_payload_shapes(&mut root_val);
    let actor_tension_patches = extract_analyzer_tension_patches(&root_val)?;

    let parsed: RawAnalyzerPayload = serde_json::from_value(root_val)
        .map_err(|e| format!("invalid living_mind_four payload schema: {e}"))?;
    if parsed.schema_version != THEATER_MIND_JOURNAL_SCHEMA_VERSION {
        return Err(format!(
            "unsupported schemaVersion {} (expected {THEATER_MIND_JOURNAL_SCHEMA_VERSION})",
            parsed.schema_version
        ));
    }

    let total_actors = parsed.actors.len();
    let created_at = now_unix_secs();
    let mut deltas = Vec::with_capacity(total_actors);
    for (idx, mut item) in parsed.actors.into_iter().enumerate() {
        let actor_id = item.actor_id.trim().to_string();
        if actor_id.is_empty() {
            return Err(format!("actors[{idx}] has empty actorId"));
        }
        if let Some(patches) = actor_tension_patches.get(idx) {
            for (op, patch_opt) in item.ops.iter_mut().zip(patches.iter()) {
                match op {
                    TheaterMindDeltaOp::UpdateIdeologyDomain { tension_patch, .. }
                    | TheaterMindDeltaOp::UpdateErosAxis { tension_patch, .. } => {
                        *tension_patch = *patch_opt;
                    }
                    _ => {}
                }
            }
        }
        clamp_analyzer_ops_in_place(&mut item.ops);
        let per_actor_req_id = if total_actors <= 1 {
            request_id.to_string()
        } else {
            format!("{request_id}:{actor_id}")
        };
        deltas.push(TheaterMindDelta {
            id: format!("delta:{node_id}:{actor_id}:{idx}"),
            node_id: node_id.to_string(),
            actor_id,
            base_revision: item.base_revision,
            revision: 0,
            ops: item.ops,
            request_id: per_actor_req_id,
            origin: "analyzer".into(),
            source_fingerprint: source_fingerprint.clone(),
            created_at,
        });
    }
    Ok(deltas)
}

/// Conflict-preserving non-destructive merge of two `TheaterMindJournal` instances.
///
/// - Unions actors (merging aliases), evidence (**invalidated tombstone wins**),
///   deltas by unique `id`, `applied_request_ids`, `settled_agenda_keys`, and `conflicts`.
/// - When `local` and `remote` contain divergent deltas with different `id`s targeting the
///   same `(actor_id, base_revision)`, preserves BOTH deltas and records an unresolved
///   `TheaterMindConflictRecord` at `common_confirmed_revision = base_revision` so neither
///   side silently clobbers the other.
pub fn merge_mind_journals(
    local: Option<&TheaterMindJournal>,
    remote: Option<&TheaterMindJournal>,
) -> Option<TheaterMindJournal> {
    match (local, remote) {
        (None, None) => None,
        (Some(l), None) => Some(l.clone()),
        (None, Some(r)) => Some(r.clone()),
        (Some(l), Some(r)) => {
            let mut merged = TheaterMindJournal {
                schema_version: l
                    .schema_version
                    .max(r.schema_version)
                    .max(THEATER_MIND_JOURNAL_SCHEMA_VERSION),
                actors: l.actors.clone(),
                evidence: l.evidence.clone(),
                deltas: Vec::new(),
                conflicts: l.conflicts.clone(),
                applied_request_ids: l.applied_request_ids.clone(),
                settled_agenda_keys: l.settled_agenda_keys.clone(),
                revision: l.revision.max(r.revision),
                last_error: l.last_error.clone().or_else(|| r.last_error.clone()),
            };

            // 1. Merge actors by actor_id.
            for r_actor in &r.actors {
                if let Some(existing) = merged
                    .actors
                    .iter_mut()
                    .find(|a| a.actor_id == r_actor.actor_id)
                {
                    if existing.author_entity_id.is_none() {
                        existing.author_entity_id = r_actor.author_entity_id.clone();
                    }
                    if existing.first_seen_node_id.is_none() {
                        existing.first_seen_node_id = r_actor.first_seen_node_id.clone();
                    }
                    if existing.source.trim().is_empty() {
                        existing.source = r_actor.source.clone();
                    }
                    merge_unique_strings(&mut existing.aliases, &r_actor.aliases);
                } else {
                    merged.actors.push(r_actor.clone());
                }
            }

            // 2. Merge evidence by id — invalidated tombstone ALWAYS wins!
            for r_ev in &r.evidence {
                if let Some(existing) = merged.evidence.iter_mut().find(|e| e.id == r_ev.id) {
                    existing.invalidated = existing.invalidated || r_ev.invalidated;
                    if existing.excerpt.trim().is_empty() && !r_ev.excerpt.trim().is_empty() {
                        existing.excerpt = r_ev.excerpt.clone();
                    }
                    if existing.node_id.is_none() {
                        existing.node_id = r_ev.node_id.clone();
                    }
                } else {
                    merged.evidence.push(r_ev.clone());
                }
            }

            // 3. Merge existing conflicts (resolved tombstone wins).
            for r_conf in &r.conflicts {
                if let Some(existing) = merged.conflicts.iter_mut().find(|c| c.id == r_conf.id) {
                    existing.resolved = existing.resolved || r_conf.resolved;
                } else {
                    merged.conflicts.push(r_conf.clone());
                }
            }

            // 4. Detect divergent concurrent deltas targeting the same (actor_id, base_revision).
            let local_delta_ids: HashSet<&str> = l.deltas.iter().map(|d| d.id.as_str()).collect();
            let remote_delta_ids: HashSet<&str> = r.deltas.iter().map(|d| d.id.as_str()).collect();

            for ld in &l.deltas {
                if remote_delta_ids.contains(ld.id.as_str()) {
                    continue;
                }
                for rd in &r.deltas {
                    if local_delta_ids.contains(rd.id.as_str()) {
                        continue;
                    }
                    if ld.actor_id == rd.actor_id
                        && ld.base_revision == rd.base_revision
                        && ld.id != rd.id
                    {
                        let (a, b) = if ld.id <= rd.id {
                            (ld.id.as_str(), rd.id.as_str())
                        } else {
                            (rd.id.as_str(), ld.id.as_str())
                        };
                        let conflict_id =
                            format!("conflict:{}:{}:{a}:{b}", ld.actor_id, ld.base_revision);
                        if !merged.conflicts.iter().any(|c| c.id == conflict_id) {
                            merged.conflicts.push(TheaterMindConflictRecord {
                                id: conflict_id,
                                actor_id: ld.actor_id.clone(),
                                base_revision: ld.base_revision,
                                local_delta_id: ld.id.clone(),
                                remote_delta_id: rd.id.clone(),
                                common_confirmed_revision: ld.base_revision,
                                reason: format!(
                                    "Concurrent divergent revisions for '{}' from common revision {}",
                                    ld.actor_id, ld.base_revision
                                ),
                                resolved: false,
                            });
                        }
                    }
                }
            }

            // 5. Union all deltas by unique id (preserving both sides).
            let mut seen_delta_ids: HashSet<String> = HashSet::new();
            for d in l.deltas.iter().chain(r.deltas.iter()) {
                if seen_delta_ids.insert(d.id.clone()) {
                    merged.revision = merged.revision.max(d.revision);
                    merged.deltas.push(d.clone());
                }
            }

            // 6. Union applied_request_ids & settled_agenda_keys.
            merge_unique_strings(&mut merged.applied_request_ids, &r.applied_request_ids);
            merge_unique_strings(&mut merged.settled_agenda_keys, &r.settled_agenda_keys);

            Some(merged)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_journal_with_actor(actor_id: &str, name: &str) -> TheaterMindJournal {
        TheaterMindJournal {
            schema_version: THEATER_MIND_JOURNAL_SCHEMA_VERSION,
            actors: vec![TheaterMindActorRef {
                actor_id: actor_id.into(),
                author_entity_id: None,
                canonical_name: name.into(),
                aliases: vec![],
                source: "card".into(),
                first_seen_node_id: Some("n1".into()),
            }],
            evidence: vec![
                TheaterMindEvidenceRef {
                    id: "ev_1".into(),
                    kind: "scene".into(),
                    source_id: "node:n1".into(),
                    source_revision: "1".into(),
                    node_id: Some("n1".into()),
                    scope: "scene".into(),
                    owner: actor_id.into(),
                    excerpt: "在餐桌上习惯性先拆开来信。".into(),
                    invalidated: false,
                },
                TheaterMindEvidenceRef {
                    id: "ev_7".into(),
                    kind: "scene".into(),
                    source_id: "node:n7".into(),
                    source_revision: "1".into(),
                    node_id: Some("n7".into()),
                    scope: "scene".into(),
                    owner: actor_id.into(),
                    excerpt: "雨夜递出旧账簿却没有解释缺页。".into(),
                    invalidated: false,
                },
                TheaterMindEvidenceRef {
                    id: "ev_51".into(),
                    kind: "scene".into(),
                    source_id: "node:n51".into(),
                    source_revision: "1".into(),
                    node_id: Some("n51".into()),
                    scope: "scene".into(),
                    owner: actor_id.into(),
                    excerpt: "发现缺页的印章属于旧管家而非外敌。".into(),
                    invalidated: false,
                },
            ],
            ..Default::default()
        }
    }

    #[test]
    fn t04_beliefs_track_known_known_known_unknown_misled_and_provenance_correction() {
        let mut journal = sample_journal_with_actor("actor_steward", "林管家");
        let path_n1 = vec!["n1".to_string()];
        let path_n2 = vec!["n1".to_string(), "n2".to_string()];
        let path_n5 = vec!["n1".to_string(), "n2".to_string(), "n5".to_string()];

        // n1: known-known + known-unknown (clue + open question without leaking answer)
        let d1 = TheaterMindDelta {
            id: "d1".into(),
            node_id: "n1".into(),
            actor_id: "actor_steward".into(),
            base_revision: 0,
            revision: 0,
            ops: vec![
                TheaterMindDeltaOp::RecordBelief {
                    belief_id: "b_known".into(),
                    fact_ref: "fact:accounts_handed_over".into(),
                    level: TheaterAwarenessLevel::Known,
                    believed_detail: "账权已于昨日移交主人".into(),
                    open_question: None,
                    source: "direct_witness".into(),
                    evidence_ids: vec!["ev_1".into()],
                    supersedes_belief_id: None,
                },
                TheaterMindDeltaOp::RecordBelief {
                    belief_id: "b_unknown_q".into(),
                    fact_ref: "fact:missing_seal".into(),
                    level: TheaterAwarenessLevel::PartiallyInformed,
                    believed_detail: "封蜡边缘有陌生的锯齿刻痕".into(),
                    open_question: Some("是谁提前动过东厢信匣？".into()),
                    source: "clue:wax_mark".into(),
                    evidence_ids: vec!["ev_1".into()],
                    supersedes_belief_id: None,
                },
                TheaterMindDeltaOp::RecordBelief {
                    belief_id: "b_secret_unaware".into(),
                    fact_ref: "fact:watch_in_drawer".into(),
                    level: TheaterAwarenessLevel::Unaware,
                    believed_detail: "绝对不能提到银怀表藏在书桌夹层".into(),
                    open_question: None,
                    source: "none".into(),
                    evidence_ids: vec![],
                    supersedes_belief_id: None,
                },
            ],
            request_id: "req_t04_1".into(),
            origin: "analyzer".into(),
            source_fingerprint: Some("fp1".into()),
            created_at: 100,
        };
        assert_eq!(
            validate_and_apply_analyzer_delta(&mut journal, &path_n1, "n1", Some("fp1"), &["玩家"], d1),
            Ok(true)
        );

        // n2: misled testimony from B
        let d2 = TheaterMindDelta {
            id: "d2".into(),
            node_id: "n2".into(),
            actor_id: "actor_steward".into(),
            base_revision: 1,
            revision: 0,
            ops: vec![TheaterMindDeltaOp::RecordBelief {
                belief_id: "b_misled_v1".into(),
                fact_ref: "fact:messenger_arrival".into(),
                level: TheaterAwarenessLevel::Misled,
                believed_detail: "信使因暴雨改道明日才到".into(),
                open_question: None,
                source: "testimony:B".into(),
                evidence_ids: vec!["ev_1".into()],
                supersedes_belief_id: None,
            }],
            request_id: "req_t04_2".into(),
            origin: "analyzer".into(),
            source_fingerprint: Some("fp2".into()),
            created_at: 200,
        };
        assert_eq!(
            validate_and_apply_analyzer_delta(&mut journal, &path_n2, "n2", Some("fp2"), &["玩家"], d2),
            Ok(true)
        );

        // n5: correction with provenance supersedes misled belief
        let d5 = TheaterMindDelta {
            id: "d5".into(),
            node_id: "n5".into(),
            actor_id: "actor_steward".into(),
            base_revision: 2,
            revision: 0,
            ops: vec![TheaterMindDeltaOp::RecordBelief {
                belief_id: "b_corrected_v2".into(),
                fact_ref: "fact:messenger_arrival".into(),
                level: TheaterAwarenessLevel::Known,
                believed_detail: "门房登记显示信使已于寅时抵达".into(),
                open_question: None,
                source: "ledger:gatehouse".into(),
                evidence_ids: vec!["ev_1".into()],
                supersedes_belief_id: Some("b_misled_v1".into()),
            }],
            request_id: "req_t04_5".into(),
            origin: "analyzer".into(),
            source_fingerprint: Some("fp5".into()),
            created_at: 500,
        };
        assert_eq!(
            validate_and_apply_analyzer_delta(&mut journal, &path_n5, "n5", Some("fp5"), &["玩家"], d5),
            Ok(true)
        );

        // Replay at n2 keeps the earlier misled belief active!
        let view_n2 = &replay_mind_journal_for_path(&journal, &path_n2, Some("actor_steward"), true)[0];
        let b_at_n2 = view_n2
            .beliefs
            .iter()
            .find(|b| b.id == "b_misled_v1")
            .expect("misled belief at n2");
        assert_eq!(b_at_n2.level, TheaterAwarenessLevel::Misled);
        assert_eq!(b_at_n2.source, "testimony:B");
        assert!(b_at_n2.superseded_by.is_none());

        // Replay at n5 shows correction with provenance and superseded chain!
        let view_n5 = &replay_mind_journal_for_path(&journal, &path_n5, Some("actor_steward"), true)[0];
        let old_at_n5 = view_n5.beliefs.iter().find(|b| b.id == "b_misled_v1").unwrap();
        let new_at_n5 = view_n5.beliefs.iter().find(|b| b.id == "b_corrected_v2").unwrap();
        assert_eq!(old_at_n5.superseded_by.as_deref(), Some("b_corrected_v2"));
        assert_eq!(new_at_n5.level, TheaterAwarenessLevel::Known);
        assert_eq!(new_at_n5.source, "ledger:gatehouse");
        assert_eq!(new_at_n5.as_of_node_id, "n5");

        // Prose cues omit `Unaware` unknown-unknown secret completely!
        let cues = project_living_mind_prompt_cues(
            &journal,
            &path_n5,
            false,
            &[],
            true,
            DEFAULT_LIVING_MIND_CUE_MAX_CHARS,
        );
        let joined: String = cues.iter().map(|(h, b)| format!("{h}\n{b}")).collect();
        assert!(joined.contains("账权已于昨日移交主人"));
        assert!(joined.contains("是谁提前动过东厢信匣"));
        assert!(joined.contains("门房登记显示信使已于寅时抵达"));
        assert!(!joined.contains("银怀表"), "Unaware proposition must never leak into cues");
    }

    #[test]
    fn t05_implicit_hypothesis_excluded_from_prose_cues_and_player_view_but_visible_in_director_mode() {
        let mut journal = sample_journal_with_actor("actor_steward", "林管家");
        let path = vec!["n1".to_string()];
        let delta = TheaterMindDelta {
            id: "d_t05".into(),
            node_id: "n1".into(),
            actor_id: "actor_steward".into(),
            base_revision: 0,
            revision: 0,
            ops: vec![
                TheaterMindDeltaOp::RecordObservation {
                    claim_id: "c_habit".into(),
                    axis: TheaterMindAxis::Field,
                    target_id: None,
                    conditions: Some("早餐送达信件时".into()),
                    text: "习惯性先拆阅府中往来函件".into(),
                    basis: "scene_observation".into(),
                    evidence_ids: vec!["ev_1".into()],
                    stability: TheaterMindStabilityKind::Habitual,
                    resistance_factors: vec!["十年管家职责惯性".into()],
                },
                TheaterMindDeltaOp::ProposeInterpretation {
                    interpretation_id: "int_unconscious".into(),
                    hypothesis: "暗中恐惧失去被需要的位置，借拆信维持控制感".into(),
                    alternatives: vec!["纯粹肌肉记忆的职业惯性".into()],
                    support_evidence_ids: vec!["ev_1".into()],
                    counter_evidence_ids: vec![],
                    awareness: TheaterMindAwarenessKind::ImplicitHypothesis,
                    // Even if model tries to set director_only = false, domain forces true!
                    director_only: false,
                },
            ],
            request_id: "req_t05".into(),
            origin: "analyzer".into(),
            source_fingerprint: None,
            created_at: 100,
        };
        assert_eq!(
            validate_and_apply_analyzer_delta(&mut journal, &path, "n1", None, &[], delta),
            Ok(true)
        );

        // Director mode sees the ImplicitHypothesis and its alternatives.
        let dir_view = &replay_mind_journal_for_path(&journal, &path, Some("actor_steward"), true)[0];
        assert_eq!(dir_view.interpretations.len(), 1);
        assert!(dir_view.interpretations[0].director_only);
        assert_eq!(
            dir_view.interpretations[0].awareness,
            TheaterMindAwarenessKind::ImplicitHypothesis
        );

        // Player view strips ImplicitHypothesis completely.
        let player_view =
            &replay_mind_journal_for_path(&journal, &path, Some("actor_steward"), false)[0];
        assert!(player_view.interpretations.is_empty());

        // Prompt cues include grounded observable behavior but NEVER unconscious hypothesis.
        let cues = project_living_mind_prompt_cues(
            &journal,
            &path,
            false,
            &[],
            true,
            DEFAULT_LIVING_MIND_CUE_MAX_CHARS,
        );
        let joined: String = cues.iter().map(|(h, b)| format!("{h}\n{b}")).collect();
        assert!(joined.contains("习惯性先拆阅府中往来函件"));
        assert!(!joined.contains("暗中恐惧失去被需要的位置"));
        assert!(!joined.contains("控制感"));

        // Restricted mode with unknown presence or absent actor yields empty cues.
        assert!(project_living_mind_prompt_cues(
            &journal,
            &path,
            true,
            &["林管家".into()],
            false,
            DEFAULT_LIVING_MIND_CUE_MAX_CHARS,
        )
        .is_empty());
        assert!(project_living_mind_prompt_cues(
            &journal,
            &path,
            true,
            &["路人乙".into()],
            true,
            DEFAULT_LIVING_MIND_CUE_MAX_CHARS,
        )
        .is_empty());
        assert!(!project_living_mind_prompt_cues(
            &journal,
            &path,
            true,
            &["林管家".into()],
            true,
            DEFAULT_LIVING_MIND_CUE_MAX_CHARS,
        )
        .is_empty());
    }

    #[test]
    fn t07_three_timestamp_event_branch_isolation_negative_control_and_withdrawal() {
        let mut journal = sample_journal_with_actor("actor_lin", "林清");
        let p7 = vec!["n7".to_string()];
        let p51 = vec!["n7".to_string(), "n51".to_string()];
        let p88_fork = vec![
            "n7".to_string(),
            "n51".to_string(),
            "n88".to_string(),
            "n88_fork".to_string(),
        ];
        let p89 = vec![
            "n7".to_string(),
            "n51".to_string(),
            "n88".to_string(),
            "n89".to_string(),
        ];
        let p92 = vec![
            "n7".to_string(),
            "n51".to_string(),
            "n88".to_string(),
            "n89".to_string(),
            "n92".to_string(),
        ];
        let p95 = vec![
            "n7".to_string(),
            "n51".to_string(),
            "n88".to_string(),
            "n89".to_string(),
            "n92".to_string(),
            "n95".to_string(),
        ];

        // n7: initial claims (one will change, one will be retained).
        assert_eq!(
            validate_and_apply_analyzer_delta(
                &mut journal,
                &p7,
                "n7",
                None,
                &[],
                TheaterMindDelta {
                    id: "d7".into(),
                    node_id: "n7".into(),
                    actor_id: "actor_lin".into(),
                    base_revision: 0,
                    revision: 0,
                    ops: vec![
                        TheaterMindDeltaOp::RecordObservation {
                            claim_id: "c_trust_elder".into(),
                            axis: TheaterMindAxis::Ontology,
                            target_id: None,
                            conditions: None,
                            text: "坚信旧管家绝不会背叛宗族".into(),
                            basis: "card_baseline".into(),
                            evidence_ids: vec!["ev_7".into()],
                            stability: TheaterMindStabilityKind::IdentityBound,
                            resistance_factors: vec!["幼年抚育之恩".into()],
                        },
                        TheaterMindDeltaOp::RecordObservation {
                            claim_id: "c_protect_house".into(),
                            axis: TheaterMindAxis::Teleology,
                            target_id: None,
                            conditions: None,
                            text: "无论代价如何都要守住旧宅".into(),
                            basis: "card_baseline".into(),
                            evidence_ids: vec!["ev_7".into()],
                            stability: TheaterMindStabilityKind::IdentityBound,
                            resistance_factors: vec![],
                        },
                    ],
                    request_id: "req_7".into(),
                    origin: "analyzer".into(),
                    source_fingerprint: None,
                    created_at: 7,
                }
            ),
            Ok(true)
        );

        // n51: tension recorded.
        assert_eq!(
            validate_and_apply_analyzer_delta(
                &mut journal,
                &p51,
                "n51",
                None,
                &[],
                TheaterMindDelta {
                    id: "d51".into(),
                    node_id: "n51".into(),
                    actor_id: "actor_lin".into(),
                    base_revision: 1,
                    revision: 0,
                    ops: vec![TheaterMindDeltaOp::RecordTension {
                        claim_id: "c_trust_elder".into(),
                        counterexample: "缺页印章与旧管家私印一致".into(),
                        evidence_ids: vec!["ev_51".into()],
                        resistance_factor: Some("仍试图解释为遭人伪造".into()),
                    }],
                    request_id: "req_51".into(),
                    origin: "analyzer".into(),
                    source_fingerprint: None,
                    created_at: 51,
                }
            ),
            Ok(true)
        );

        // Negative control: tactical compliance proposal missing distinguishingChoice is rejected,
        // and analyzer cannot emit DirectorConfirmEvent!
        let bad_proposal = TheaterMindDelta {
            id: "d_bad_prop".into(),
            node_id: "n89".into(),
            actor_id: "actor_lin".into(),
            base_revision: 2,
            revision: 0,
            ops: vec![TheaterMindDeltaOp::ProposeEvent {
                event_id: "evt_tactical".into(),
                origin_node_ids: vec!["n89".into()],
                recognized_at_node_id: Some("n89".into()),
                before_claims: vec!["c_trust_elder".into()],
                after_claims: vec!["彻底服从对方".into()],
                retained_claims: vec![],
                reinterprets_evidence_ids: vec!["ev_51".into()],
                failing_assumption: "暂且低头以换取时间".into(),
                distinguishing_choice: "   ".into(),
            }],
            request_id: "req_bad_prop".into(),
            origin: "analyzer".into(),
            source_fingerprint: None,
            created_at: 89,
        };
        assert!(validate_and_apply_analyzer_delta(&mut journal, &p89, "n89", None, &[], bad_proposal).is_err());

        let illegal_confirm = TheaterMindDelta {
            id: "d_illegal_confirm".into(),
            node_id: "n89".into(),
            actor_id: "actor_lin".into(),
            base_revision: 2,
            revision: 0,
            ops: vec![TheaterMindDeltaOp::DirectorConfirmEvent {
                event_id: "evt_tactical".into(),
                effective_from_node_id: "n89".into(),
                reason: None,
            }],
            request_id: "req_illegal_confirm".into(),
            origin: "analyzer".into(),
            source_fingerprint: None,
            created_at: 89,
        };
        assert!(validate_and_apply_analyzer_delta(&mut journal, &p89, "n89", None, &[], illegal_confirm).is_err());

        // n89: valid transformative MindEvent proposed (still Proposed, NOT active yet!).
        assert_eq!(
            validate_and_apply_analyzer_delta(
                &mut journal,
                &p89,
                "n89",
                None,
                &[],
                TheaterMindDelta {
                    id: "d89".into(),
                    node_id: "n89".into(),
                    actor_id: "actor_lin".into(),
                    base_revision: 2,
                    revision: 0,
                    ops: vec![TheaterMindDeltaOp::ProposeEvent {
                        event_id: "evt_betrayal_realized".into(),
                        origin_node_ids: vec!["n7".into(), "n51".into()],
                        recognized_at_node_id: Some("n89".into()),
                        before_claims: vec!["c_trust_elder".into()],
                        after_claims: vec!["承认旧管家才是内鬼，不再托付关键账簿".into()],
                        retained_claims: vec!["c_protect_house".into()],
                        reinterprets_evidence_ids: vec!["ev_7".into(), "ev_51".into()],
                        failing_assumption: "以为旧管家会永远替宗族保密".into(),
                        distinguishing_choice: "在无人旁观时独自更换库房暗锁并扣下真账".into(),
                    }],
                    request_id: "req_89".into(),
                    origin: "analyzer".into(),
                    source_fingerprint: None,
                    created_at: 89,
                }
            ),
            Ok(true)
        );

        // Before confirmation (at n89): c_trust_elder is STILL active, proposal is NOT projected into cues.
        let v89 = &replay_mind_journal_for_path(&journal, &p89, Some("actor_lin"), true)[0];
        assert!(v89.claims.iter().find(|c| c.id == "c_trust_elder").unwrap().active);
        assert_eq!(v89.events[0].status, TheaterMindEventStatus::Proposed);
        let cues_89: String = project_living_mind_prompt_cues(
            &journal,
            &p89,
            false,
            &[],
            true,
            DEFAULT_LIVING_MIND_CUE_MAX_CHARS,
        )
            .into_iter()
            .map(|(h, b)| format!("{h}\n{b}"))
            .collect();
        assert!(!cues_89.contains("承认旧管家才是内鬼"));

        // n92: Director confirms the Event -> effective_from_node_id = "n92" (never back-dated!).
        let res = apply_director_review_action(
            &mut journal,
            &p92,
            "n92",
            "actor_lin",
            3,
            "evt_betrayal_realized",
            TheaterMindReviewAction::ConfirmEvent,
            None,
            Some("已由库房换锁行动印证".into()),
            true,
            "living_mind_four",
        );
        assert!(res.applied);

        // At n92: before_claim deactivated, after_claim active, retained_claim still active!
        let v92 = res.actor_view.expect("actor view at n92");
        assert!(!v92.claims.iter().find(|c| c.id == "c_trust_elder").unwrap().active);
        assert!(v92.claims.iter().find(|c| c.id == "c_protect_house").unwrap().active);
        assert!(v92
            .claims
            .iter()
            .any(|c| c.active && c.text.contains("承认旧管家才是内鬼")));
        assert_eq!(v92.events[0].effective_from_node_id.as_deref(), Some("n92"));

        // Reading node 7 retains original pre-Event view!
        let v7 = &replay_mind_journal_for_path(&journal, &p7, Some("actor_lin"), true)[0];
        assert!(v7.claims.iter().find(|c| c.id == "c_trust_elder").unwrap().active);
        assert!(v7.events.is_empty());

        // Fork at node 88 never sees node 89 or node 92!
        let v88_fork = &replay_mind_journal_for_path(&journal, &p88_fork, Some("actor_lin"), true)[0];
        assert!(v88_fork.claims.iter().find(|c| c.id == "c_trust_elder").unwrap().active);
        assert!(v88_fork.events.is_empty());

        // n95: Director withdraws Event -> appends revision, does NOT delete history,
        // restores pre-Event claim at n95 while keeping n92 history untouched!
        let delta_count_before_withdraw = journal.deltas.len();
        let withdraw_res = apply_director_review_action(
            &mut journal,
            &p95,
            "n95",
            "actor_lin",
            v92.revision,
            "evt_betrayal_realized",
            TheaterMindReviewAction::WithdrawEvent,
            None,
            Some("误判，实为他人嫁祸".into()),
            true,
            "living_mind_four",
        );
        assert!(withdraw_res.applied);
        assert_eq!(journal.deltas.len(), delta_count_before_withdraw + 1);
        let v95 = withdraw_res.actor_view.unwrap();
        assert_eq!(v95.events[0].status, TheaterMindEventStatus::Withdrawn);
        assert!(v95.claims.iter().find(|c| c.id == "c_trust_elder").unwrap().active);
        assert!(!v95
            .claims
            .iter()
            .any(|c| c.active && c.text.contains("承认旧管家才是内鬼")));
        // Historical view at n92 still preserves what was confirmed at n92!
        let v92_after = &replay_mind_journal_for_path(&journal, &p92, Some("actor_lin"), true)[0];
        assert_eq!(v92_after.events[0].status, TheaterMindEventStatus::Confirmed);
    }

    #[test]
    fn t08_idempotency_stale_fingerprint_manual_lock_and_sync_conflict_hold() {
        let mut journal = sample_journal_with_actor("actor_a", "沈昭");
        let path = vec!["n1".to_string(), "n2".to_string()];

        // 1. Stale source_fingerprint rejected without mutating journal.
        let stale_fp_delta = TheaterMindDelta {
            id: "d_stale".into(),
            node_id: "n1".into(),
            actor_id: "actor_a".into(),
            base_revision: 0,
            revision: 0,
            ops: vec![TheaterMindDeltaOp::RecordObservation {
                claim_id: "c1".into(),
                axis: TheaterMindAxis::Ontology,
                target_id: None,
                conditions: None,
                text: "初版核心主张".into(),
                basis: "card".into(),
                evidence_ids: vec!["ev_1".into()],
                stability: TheaterMindStabilityKind::Habitual,
                resistance_factors: vec![],
            }],
            request_id: "req_fp_1".into(),
            origin: "analyzer".into(),
            source_fingerprint: Some("old_fp".into()),
            created_at: 10,
        };
        assert!(validate_and_apply_analyzer_delta(
            &mut journal,
            &path,
            "n1",
            Some("new_fp"),
            &["旅行者"],
            stale_fp_delta.clone()
        )
        .is_err());
        assert!(journal.deltas.is_empty());

        // 2. Valid commit + idempotent duplicate request_id returns Ok(false).
        let mut good = stale_fp_delta;
        good.source_fingerprint = Some("new_fp".into());
        assert_eq!(
            validate_and_apply_analyzer_delta(
                &mut journal,
                &path,
                "n1",
                Some("new_fp"),
                &["旅行者"],
                good.clone()
            ),
            Ok(true)
        );
        assert_eq!(
            validate_and_apply_analyzer_delta(
                &mut journal,
                &path,
                "n1",
                Some("new_fp"),
                &["旅行者"],
                good
            ),
            Ok(false)
        );
        assert_eq!(journal.deltas.len(), 1);

        // 3. Director edits & locks c1 -> subsequent analyzer overwrite is ignored on replay!
        let edit_res = apply_director_review_action(
            &mut journal,
            &path,
            "n1",
            "actor_a",
            1,
            "c1",
            TheaterMindReviewAction::EditClaim,
            Some("作者锁定：偏执守护誓言".into()),
            None,
            true,
            "living_mind_four",
        );
        assert!(edit_res.applied);
        assert_eq!(edit_res.actor_revision, 2);

        let overwrite_attempt = TheaterMindDelta {
            id: "d_overwrite".into(),
            node_id: "n2".into(),
            actor_id: "actor_a".into(),
            base_revision: 2,
            revision: 0,
            ops: vec![TheaterMindDeltaOp::RecordObservation {
                claim_id: "c1".into(),
                axis: TheaterMindAxis::Ontology,
                target_id: None,
                conditions: None,
                text: "模型试图覆盖成冷淡疏离".into(),
                basis: "analyzer".into(),
                evidence_ids: vec!["ev_1".into()],
                stability: TheaterMindStabilityKind::Tentative,
                resistance_factors: vec![],
            }],
            request_id: "req_overwrite".into(),
            origin: "analyzer".into(),
            source_fingerprint: None,
            created_at: 20,
        };
        assert_eq!(
            validate_and_apply_analyzer_delta(&mut journal, &path, "n2", None, &[], overwrite_attempt),
            Ok(true)
        );
        let view_after = &replay_mind_journal_for_path(&journal, &path, Some("actor_a"), true)[0];
        let c1 = view_after.claims.iter().find(|c| c.id == "c1").unwrap();
        assert!(c1.manual_lock);
        assert_eq!(c1.text, "作者锁定：偏执守护誓言");

        // 4. Sync conflict: divergent local & remote deltas from same base_revision (2)
        // hold BOTH candidates at common_confirmed_revision = 2 and pause auto-updates!
        let mut local_j = sample_journal_with_actor("actor_a", "沈昭");
        assert_eq!(
            validate_and_apply_analyzer_delta(
                &mut local_j,
                &path,
                "n1",
                None,
                &[],
                TheaterMindDelta {
                    id: "d_base".into(),
                    node_id: "n1".into(),
                    actor_id: "actor_a".into(),
                    base_revision: 0,
                    revision: 0,
                    ops: vec![TheaterMindDeltaOp::RecordObservation {
                        claim_id: "c_shared".into(),
                        axis: TheaterMindAxis::Ontology,
                        target_id: None,
                        conditions: None,
                        text: "共同确认的起点主张".into(),
                        basis: "base".into(),
                        evidence_ids: vec!["ev_1".into()],
                        stability: TheaterMindStabilityKind::Habitual,
                        resistance_factors: vec![],
                    }],
                    request_id: "req_base".into(),
                    origin: "analyzer".into(),
                    source_fingerprint: None,
                    created_at: 1,
                }
            ),
            Ok(true)
        );
        let mut remote_j = local_j.clone();

        // Local edits at n2 from base_revision=1
        assert_eq!(
            validate_and_apply_analyzer_delta(
                &mut local_j,
                &path,
                "n2",
                None,
                &[],
                TheaterMindDelta {
                    id: "d_local_div".into(),
                    node_id: "n2".into(),
                    actor_id: "actor_a".into(),
                    base_revision: 1,
                    revision: 0,
                    ops: vec![TheaterMindDeltaOp::RecordObservation {
                        claim_id: "c_shared".into(),
                        axis: TheaterMindAxis::Ontology,
                        target_id: None,
                        conditions: None,
                        text: "本地分支改写".into(),
                        basis: "local".into(),
                        evidence_ids: vec!["ev_1".into()],
                        stability: TheaterMindStabilityKind::Habitual,
                        resistance_factors: vec![],
                    }],
                    request_id: "req_local_div".into(),
                    origin: "analyzer".into(),
                    source_fingerprint: None,
                    created_at: 2,
                }
            ),
            Ok(true)
        );
        // Remote edits at n2 from base_revision=1 with different delta ID
        assert_eq!(
            validate_and_apply_analyzer_delta(
                &mut remote_j,
                &path,
                "n2",
                None,
                &[],
                TheaterMindDelta {
                    id: "d_remote_div".into(),
                    node_id: "n2".into(),
                    actor_id: "actor_a".into(),
                    base_revision: 1,
                    revision: 0,
                    ops: vec![TheaterMindDeltaOp::RecordObservation {
                        claim_id: "c_shared".into(),
                        axis: TheaterMindAxis::Ontology,
                        target_id: None,
                        conditions: None,
                        text: "远端分支改写".into(),
                        basis: "remote".into(),
                        evidence_ids: vec!["ev_1".into()],
                        stability: TheaterMindStabilityKind::Habitual,
                        resistance_factors: vec![],
                    }],
                    request_id: "req_remote_div".into(),
                    origin: "analyzer".into(),
                    source_fingerprint: None,
                    created_at: 3,
                }
            ),
            Ok(true)
        );

        let mut merged = merge_mind_journals(Some(&local_j), Some(&remote_j)).expect("merged");
        assert_eq!(merged.conflicts.len(), 1);
        assert_eq!(merged.conflicts[0].common_confirmed_revision, 1);
        assert!(merged.deltas.iter().any(|d| d.id == "d_local_div"));
        assert!(merged.deltas.iter().any(|d| d.id == "d_remote_div"));

        // Replay holds active view at common confirmed revision (1)!
        let held_view = &replay_mind_journal_for_path(&merged, &path, Some("actor_a"), true)[0];
        assert_eq!(held_view.revision, 1);
        assert_eq!(
            held_view.claims.iter().find(|c| c.id == "c_shared").unwrap().text,
            "共同确认的起点主张"
        );
        assert_eq!(held_view.conflicts.len(), 1);

        // Auto-updates for actor_a are paused while conflict is unresolved!
        let auto_while_conflict = validate_and_apply_analyzer_delta(
            &mut merged,
            &path,
            "n2",
            None,
            &[],
            TheaterMindDelta {
                id: "d_auto_blocked".into(),
                node_id: "n2".into(),
                actor_id: "actor_a".into(),
                base_revision: 1,
                revision: 0,
                ops: vec![TheaterMindDeltaOp::NoOp { reason: None }],
                request_id: "req_blocked".into(),
                origin: "analyzer".into(),
                source_fingerprint: None,
                created_at: 4,
            },
        );
        assert!(auto_while_conflict.is_err());

        // Director resolves conflict picking "remote" -> remote candidate takes effect!
        let cid = merged.conflicts[0].id.clone();
        let resolve_res = apply_director_review_action(
            &mut merged,
            &path,
            "n2",
            "actor_a",
            1,
            &cid,
            TheaterMindReviewAction::ResolveConflict,
            Some("remote".into()),
            Some("采纳远端修订".into()),
            true,
            "living_mind_four",
        );
        assert!(resolve_res.applied);
        let resolved_view = resolve_res.actor_view.unwrap();
        assert!(resolved_view.conflicts.is_empty());
        assert_eq!(
            resolved_view.claims.iter().find(|c| c.id == "c_shared").unwrap().text,
            "远端分支改写"
        );
    }

    #[test]
    fn strict_json_parser_accepts_valid_and_empty_ops_and_rejects_free_text() {
        let valid = r#"```json
{
  "schemaVersion": 1,
  "actors": [
    {
      "actorId": "actor_elaina",
      "baseRevision": 2,
      "ops": [
        {
          "op": "recordObservation",
          "claimId": "c_travel",
          "axis": "field",
          "text": "把各地传闻都视作需要亲眼核实的旅途记录",
          "basis": "scene",
          "evidenceIds": ["ev_1"],
          "stability": "habitual"
        }
      ]
    },
    {
      "actorId": "actor_b",
      "baseRevision": 0,
      "ops": []
    }
  ]
}
```"#;
        let deltas = parse_living_mind_analyzer_json(valid, "n3", "req_99", Some("fp99".into()))
            .expect("valid json");
        assert_eq!(deltas.len(), 2);
        assert_eq!(deltas[0].actor_id, "actor_elaina");
        assert_eq!(deltas[0].ops.len(), 1);
        assert_eq!(deltas[1].actor_id, "actor_b");
        assert!(deltas[1].ops.is_empty());
        assert_ne!(deltas[0].request_id, deltas[1].request_id);

        // Free text must return Err (never overwrite card with free text).
        assert!(parse_living_mind_analyzer_json("这是普通自然语言输出，不是JSON", "n3", "req_bad", None).is_err());
        // Unsupported schemaVersion must return Err.
        assert!(parse_living_mind_analyzer_json(r#"{"schemaVersion": 99, "actors": []}"#, "n3", "req_v99", None).is_err());
    }

    #[test]
    fn json_syntax_repair_recovers_safe_slips_and_still_rejects_invalid_or_free_text() {
        // 1. Nested trailing commas before `}` and `]` while preserving `,}` / `,]` inside strings.
        let trailing_commas = r#"{
  "schemaVersion": 1,
  "actors": [
    {
      "actorId": "actor_a",
      "baseRevision": 1,
      "ops": [
        {
          "op": "recordObservation",
          "claimId": "c_tc",
          "axis": "field",
          "text": "字符串内的符号 ,} 和 ,] 与 foo: 必须保持原样",
          "basis": "scene",
          "evidenceIds": ["ev_1", ],
          "stability": "habitual",
        },
      ],
    },
  ],
}"#;
        let tc_deltas = parse_living_mind_analyzer_json(trailing_commas, "n4", "req_tc", None)
            .expect("trailing commas should be safely repaired");
        assert_eq!(tc_deltas.len(), 1);
        match &tc_deltas[0].ops[0] {
            TheaterMindDeltaOp::RecordObservation {
                text, evidence_ids, ..
            } => {
                assert_eq!(text, "字符串内的符号 ,} 和 ,] 与 foo: 必须保持原样");
                assert_eq!(evidence_ids, &vec!["ev_1".to_string()]);
            }
            other => panic!("expected RecordObservation, got {other:?}"),
        }

        // 2. Raw unescaped `\n`, `\r`, `\t` inside string literals (with leading UTF-8 BOM).
        let raw_controls = "\u{feff}{\"schemaVersion\": 1, \"actors\": [{\"actorId\": \"actor_ctrl\", \"baseRevision\": 0, \"ops\": [{\"op\": \"recordObservation\", \"claimId\": \"c_ctrl\", \"axis\": \"field\", \"text\": \"第一行\n第二行\r\n\t缩进\", \"basis\": \"scene\", \"evidenceIds\": [\"ev_1\"], \"stability\": \"tentative\"}]}]}";
        let ctrl_deltas = parse_living_mind_analyzer_json(raw_controls, "n4", "req_ctrl", None)
            .expect("raw control chars inside strings + BOM should be safely repaired");
        match &ctrl_deltas[0].ops[0] {
            TheaterMindDeltaOp::RecordObservation { text, .. } => {
                assert_eq!(text, "第一行\n第二行\r\n\t缩进");
            }
            other => panic!("expected RecordObservation, got {other:?}"),
        }

        // 3. Bare ASCII object keys while keeping booleans/null/arrays intact.
        let bare_keys = r#"{
  schemaVersion: 1,
  actors: [
    {
      actorId: "actor_bare",
      baseRevision: 0,
      ops: [
        {
          op: "recordObservation",
          claimId: "c_bare",
          axis: "field",
          targetId: null,
          conditions: null,
          text: "保留 JSON 关键字",
          basis: "scene",
          evidenceIds: ["ev_1"],
          stability: "habitual"
        }
      ]
    }
  ]
}"#;
        let bare_deltas = parse_living_mind_analyzer_json(bare_keys, "n4", "req_bare", None)
            .expect("bare ASCII keys should be safely quoted");
        assert_eq!(bare_deltas.len(), 1);
        assert_eq!(bare_deltas[0].actor_id, "actor_bare");
        assert_eq!(bare_deltas[0].ops.len(), 1);

        // Verify repair helper itself never quotes true/false/null values or array elements.
        let repaired_primitives =
            repair_living_mind_json_syntax(r#"{ flag: true, off: false, none: null, arr: [true, false, null,], }"#);
        let parsed_primitives: Value =
            serde_json::from_str(&repaired_primitives).expect("primitives remain valid JSON");
        assert_eq!(parsed_primitives["flag"], Value::Bool(true));
        assert_eq!(parsed_primitives["off"], Value::Bool(false));
        assert_eq!(parsed_primitives["none"], Value::Null);
        assert_eq!(
            parsed_primitives["arr"],
            serde_json::json!([true, false, null])
        );

        // 4. Combined slips inside a markdown fence (unquoted key + raw newline + trailing comma).
        let combined = "```json\n{\n  schemaVersion: 1,\n  actors: [\n    {\n      actorId: \"actor_combo\",\n      baseRevision: 3,\n      ops: [\n        {\n          op: \"noOp\",\n          reason: \"第一句\n第二句\",\n        },\n      ],\n    },\n  ],\n}\n```";
        let combo_deltas = parse_living_mind_analyzer_json(combined, "n4", "req_combo", None)
            .expect("combined syntax slips inside fenced JSON should recover cleanly");
        assert_eq!(combo_deltas.len(), 1);
        assert_eq!(combo_deltas[0].base_revision, 3);
        match &combo_deltas[0].ops[0] {
            TheaterMindDeltaOp::NoOp { reason } => {
                assert_eq!(reason.as_deref(), Some("第一句\n第二句"));
            }
            other => panic!("expected NoOp, got {other:?}"),
        }

        // 5. Strict negative cases MUST still return Err (zero hallucination).
        assert!(
            parse_living_mind_analyzer_json("这是纯自然语言分析，没有 JSON 对象", "n4", "req_neg1", None)
                .is_err()
        );
        assert!(
            parse_living_mind_analyzer_json("{ 这里不是合法 JSON 对象 }", "n4", "req_neg2", None)
                .is_err()
        );
        assert!(
            parse_living_mind_analyzer_json(
                r#"{ schemaVersion: 1, actors: [{ actorId: unquoted_value, ops: [] }] }"#,
                "n4",
                "req_neg3",
                None
            )
            .is_err()
        );
        assert!(
            parse_living_mind_analyzer_json(
                r#"{"schemaVersion": 1, "actors": [{"actorId": "a", "ops": [{"op": "noOp""#,
                "n4",
                "req_neg4",
                None
            )
            .is_err()
        );
        assert!(
            parse_living_mind_analyzer_json(r#"{"schemaVersion": 1}"#, "n4", "req_neg5", None)
                .is_err()
        );
    }

    #[test]
    fn json_syntax_repair_handles_inner_quotes_duplicate_commas_single_keys_comments_and_near_snippet() {
        // 1. Unescaped ASCII double quotes inside Chinese dialogue (both punctuation-followed and comma-followed).
        let inner_quotes = r#"{
  "schemaVersion": 1,
  "actors": [
    {
      "actorId": "actor_q",
      "baseRevision": 2,
      "ops": [
        {
          "op": "recordObservation",
          "claimId": "c_q1",
          "axis": "field",
          "text": "她警告说"不许伸手碰"，随后转身",
          "basis": "她说了"好的", 然后才坐下",
          "evidenceIds": ["ev_1"],
          "stability": "habitual"
        }
      ]
    }
  ]
}"#;
        let q_deltas = parse_living_mind_analyzer_json(inner_quotes, "n5", "req_q", None)
            .expect("unescaped inner ASCII quotes in Chinese dialogue should be safely escaped");
        assert_eq!(q_deltas.len(), 1);
        match &q_deltas[0].ops[0] {
            TheaterMindDeltaOp::RecordObservation { text, basis, .. } => {
                assert_eq!(text, "她警告说\"不许伸手碰\"，随后转身");
                assert_eq!(basis, "她说了\"好的\", 然后才坐下");
            }
            other => panic!("expected RecordObservation, got {other:?}"),
        }

        // 2. Duplicate/stray commas (`,,`, `{,`, `[,`), single-quoted ASCII keys, and outside-string `//` comments
        //    while preserving `https://example.com` inside string values.
        let mixed_slips = r#"{,
  // analyzer metadata comment
  'schemaVersion': 1,,
  'actors': [,
    {
      'actorId': "actor_mix",
      'baseRevision': 0,,
      'ops': [
        {
          'op': "recordObservation",
          'claimId': "c_mix",
          'axis': "field",
          'text': "来源链接 https://example.com/a//b 不应被当成注释", // trailing comment
          'basis': "scene",,
          'evidenceIds': ["ev_1",, ],
          'stability': "tentative",
        },,
      ],
    },
  ],
}"#;
        let mix_deltas = parse_living_mind_analyzer_json(mixed_slips, "n5", "req_mix", None)
            .expect("duplicate commas, single-quoted keys, and // comments should recover cleanly");
        assert_eq!(mix_deltas.len(), 1);
        assert_eq!(mix_deltas[0].actor_id, "actor_mix");
        match &mix_deltas[0].ops[0] {
            TheaterMindDeltaOp::RecordObservation {
                text, evidence_ids, ..
            } => {
                assert_eq!(text, "来源链接 https://example.com/a//b 不应被当成注释");
                assert_eq!(evidence_ids, &vec!["ev_1".to_string()]);
            }
            other => panic!("expected RecordObservation, got {other:?}"),
        }

        // 3. Persistent unrecoverable JSON syntax error includes UTF-8-safe `| near:` diagnostic snippet,
        //    while non-JSON free text is still strictly rejected.
        let unrecoverable = r#"{"schemaVersion": 1, "actors": [{"actorId": "actor_bad", "ops": [invalid_bare_token]}]}"#;
        let err = parse_living_mind_analyzer_json(unrecoverable, "n5", "req_unrec", None)
            .expect_err("unrecoverable invalid JSON must return Err");
        assert!(
            err.contains("invalid living_mind_four JSON:") && err.contains("| near:"),
            "expected near-column diagnostic snippet, got: {err}"
        );
        assert!(
            err.contains("invalid_bare_token"),
            "diagnostic snippet should surface offending context, got: {err}"
        );
        assert!(
            parse_living_mind_analyzer_json("纯自然语言总结，不包含任何合法 JSON", "n5", "req_free", None)
                .is_err()
        );
    }

    #[test]
    fn cue_projection_enforces_strict_unicode_char_cap_and_omits_empty_headers() {
        let mut journal = sample_journal_with_actor("actor_a", "长名角色甲");
        journal.actors.push(TheaterMindActorRef {
            actor_id: "actor_empty".into(),
            author_entity_id: None,
            canonical_name: "无记录角色".into(),
            aliases: vec![],
            source: "card".into(),
            first_seen_node_id: Some("n1".into()),
        });
        let path = vec!["n1".to_string()];
        assert_eq!(
            validate_and_apply_analyzer_delta(
                &mut journal,
                &path,
                "n1",
                None,
                &[],
                TheaterMindDelta {
                    id: "d_long".into(),
                    node_id: "n1".into(),
                    actor_id: "actor_a".into(),
                    base_revision: 0,
                    revision: 0,
                    ops: vec![
                        TheaterMindDeltaOp::RecordObservation {
                            claim_id: "c_long_1".into(),
                            axis: TheaterMindAxis::Field,
                            target_id: None,
                            conditions: None,
                            text: "甲".repeat(200),
                            basis: "scene".into(),
                            evidence_ids: vec!["ev_1".into()],
                            stability: TheaterMindStabilityKind::Habitual,
                            resistance_factors: vec![],
                        },
                        TheaterMindDeltaOp::RecordObservation {
                            claim_id: "c_long_2".into(),
                            axis: TheaterMindAxis::Ontology,
                            target_id: None,
                            conditions: None,
                            text: "乙".repeat(200),
                            basis: "scene".into(),
                            evidence_ids: vec!["ev_1".into()],
                            stability: TheaterMindStabilityKind::IdentityBound,
                            resistance_factors: vec![],
                        },
                    ],
                    request_id: "req_long".into(),
                    origin: "analyzer".into(),
                    source_fingerprint: None,
                    created_at: 1,
                }
            ),
            Ok(true)
        );

        // 1. Strict custom `max_chars` enforcement (120 chars).
        let cues = project_living_mind_prompt_cues(&journal, &path, false, &[], true, 120);
        assert_eq!(cues.len(), 1, "empty actor must be omitted");
        let total_chars: usize = cues
            .iter()
            .map(|(h, b)| h.chars().count() + 1 + b.chars().count())
            .sum();
        assert!(total_chars <= 120, "total cue chars {total_chars} exceeded 120");

        // 2. `DEFAULT_LIVING_MIND_CUE_MAX_CHARS` (1_400) supports 4-actor ensemble cues without
        //    starving at the old 900-char limit while strictly enforcing `<= 1_400` on overflow.
        assert_eq!(DEFAULT_LIVING_MIND_CUE_MAX_CHARS, 1_400);
        let mut ensemble = TheaterMindJournal::default();
        ensemble.evidence.push(TheaterMindEvidenceRef {
            id: "ev_ens".into(),
            kind: "turn".into(),
            source_id: "n1".into(),
            source_revision: "1".into(),
            node_id: Some("n1".into()),
            scope: "scene".into(),
            owner: "scene".into(),
            excerpt: "四人同在议事厅".into(),
            invalidated: false,
        });
        for (idx, (aid, name, ch)) in [
            ("actor_1", "林晚", "甲"),
            ("actor_2", "沈清", "乙"),
            ("actor_3", "苏棠", "丙"),
            ("actor_4", "许栀", "丁"),
        ]
        .into_iter()
        .enumerate()
        {
            ensemble.actors.push(TheaterMindActorRef {
                actor_id: aid.into(),
                author_entity_id: None,
                canonical_name: name.into(),
                aliases: vec![],
                source: "card".into(),
                first_seen_node_id: Some("n1".into()),
            });
            assert_eq!(
                validate_and_apply_analyzer_delta(
                    &mut ensemble,
                    &path,
                    "n1",
                    None,
                    &[],
                    TheaterMindDelta {
                        id: format!("d_ens_{idx}"),
                        node_id: "n1".into(),
                        actor_id: aid.into(),
                        base_revision: 0,
                        revision: 0,
                        ops: vec![
                            TheaterMindDeltaOp::RecordObservation {
                                claim_id: format!("c_f_{idx}"),
                                axis: TheaterMindAxis::Field,
                                target_id: None,
                                conditions: None,
                                text: ch.repeat(140),
                                basis: "scene".into(),
                                evidence_ids: vec!["ev_ens".into()],
                                stability: TheaterMindStabilityKind::Habitual,
                                resistance_factors: vec![],
                            },
                            TheaterMindDeltaOp::RecordObservation {
                                claim_id: format!("c_o_{idx}"),
                                axis: TheaterMindAxis::Ontology,
                                target_id: None,
                                conditions: None,
                                text: ch.repeat(140),
                                basis: "scene".into(),
                                evidence_ids: vec!["ev_ens".into()],
                                stability: TheaterMindStabilityKind::IdentityBound,
                                resistance_factors: vec![],
                            },
                        ],
                        request_id: format!("req_ens_{idx}"),
                        origin: "analyzer".into(),
                        source_fingerprint: None,
                        created_at: 1,
                    },
                ),
                Ok(true)
            );
        }

        let default_cues = project_living_mind_prompt_cues(
            &ensemble,
            &path,
            false,
            &[],
            true,
            DEFAULT_LIVING_MIND_CUE_MAX_CHARS,
        );
        assert_eq!(
            default_cues.len(),
            4,
            "all 4 onstage actors should fit under DEFAULT_LIVING_MIND_CUE_MAX_CHARS (1_400)"
        );
        let default_total: usize = default_cues
            .iter()
            .map(|(h, b)| h.chars().count() + 1 + b.chars().count())
            .sum();
        assert!(
            default_total > 900 && default_total <= DEFAULT_LIVING_MIND_CUE_MAX_CHARS,
            "ensemble cue total {default_total} should utilize > 900 and stay <= {DEFAULT_LIVING_MIND_CUE_MAX_CHARS}"
        );

        // Overflow under DEFAULT_LIVING_MIND_CUE_MAX_CHARS must still strictly cap at <= 1_400.
        ensemble.actors.push(TheaterMindActorRef {
            actor_id: "actor_5".into(),
            author_entity_id: None,
            canonical_name: "陆遥".into(),
            aliases: vec![],
            source: "card".into(),
            first_seen_node_id: Some("n1".into()),
        });
        assert_eq!(
            validate_and_apply_analyzer_delta(
                &mut ensemble,
                &path,
                "n1",
                None,
                &[],
                TheaterMindDelta {
                    id: "d_ens_overflow".into(),
                    node_id: "n1".into(),
                    actor_id: "actor_5".into(),
                    base_revision: 0,
                    revision: 0,
                    ops: vec![TheaterMindDeltaOp::RecordObservation {
                        claim_id: "c_f_overflow".into(),
                        axis: TheaterMindAxis::Field,
                        target_id: None,
                        conditions: None,
                        text: "戊".repeat(300),
                        basis: "scene".into(),
                        evidence_ids: vec!["ev_ens".into()],
                        stability: TheaterMindStabilityKind::Habitual,
                        resistance_factors: vec![],
                    }],
                    request_id: "req_ens_overflow".into(),
                    origin: "analyzer".into(),
                    source_fingerprint: None,
                    created_at: 2,
                },
            ),
            Ok(true)
        );
        let capped_default_cues = project_living_mind_prompt_cues(
            &ensemble,
            &path,
            false,
            &[],
            true,
            DEFAULT_LIVING_MIND_CUE_MAX_CHARS,
        );
        let capped_default_total: usize = capped_default_cues
            .iter()
            .map(|(h, b)| h.chars().count() + 1 + b.chars().count())
            .sum();
        assert!(
            capped_default_total <= DEFAULT_LIVING_MIND_CUE_MAX_CHARS,
            "overflow cue total {capped_default_total} exceeded DEFAULT_LIVING_MIND_CUE_MAX_CHARS ({DEFAULT_LIVING_MIND_CUE_MAX_CHARS})"
        );
    }

    #[test]
    fn merge_mind_journals_invalidated_tombstone_wins_and_excludes_support() {
        let mut local = sample_journal_with_actor("actor_a", "甲");
        let mut remote = local.clone();
        remote.evidence[0].invalidated = true;

        let merged = merge_mind_journals(Some(&local), Some(&remote)).unwrap();
        assert!(merged.evidence[0].invalidated, "invalidated tombstone must win");

        let path = vec!["n1".to_string()];
        // Reject new analyzer delta referencing invalidated evidence.
        let mut merged_mut = merged;
        let res = validate_and_apply_analyzer_delta(
            &mut merged_mut,
            &path,
            "n1",
            None,
            &[],
            TheaterMindDelta {
                id: "d_inv".into(),
                node_id: "n1".into(),
                actor_id: "actor_a".into(),
                base_revision: 0,
                revision: 0,
                ops: vec![TheaterMindDeltaOp::RecordObservation {
                    claim_id: "c_bad_ev".into(),
                    axis: TheaterMindAxis::Field,
                    target_id: None,
                    conditions: None,
                    text: "引用已失效证据".into(),
                    basis: "scene".into(),
                    evidence_ids: vec!["ev_1".into()],
                    stability: TheaterMindStabilityKind::Tentative,
                    resistance_factors: vec![],
                }],
                request_id: "req_inv".into(),
                origin: "analyzer".into(),
                source_fingerprint: None,
                created_at: 1,
            },
        );
        assert!(res.is_err());

        // Player exclusion check.
        local.actors.push(TheaterMindActorRef {
            actor_id: "actor_player".into(),
            author_entity_id: None,
            canonical_name: "旅行者".into(),
            aliases: vec![],
            source: "user".into(),
            first_seen_node_id: Some("n1".into()),
        });
        let player_res = validate_and_apply_analyzer_delta(
            &mut local,
            &path,
            "n1",
            None,
            &["旅行者"],
            TheaterMindDelta {
                id: "d_player".into(),
                node_id: "n1".into(),
                actor_id: "actor_player".into(),
                base_revision: 0,
                revision: 0,
                ops: vec![TheaterMindDeltaOp::NoOp { reason: None }],
                request_id: "req_player".into(),
                origin: "analyzer".into(),
                source_fingerprint: None,
                created_at: 1,
            },
        );
        assert!(player_res.is_err());
    }

    #[test]
    fn analyzer_json_clamps_overlong_llm_prose_and_caps_lists_while_validator_stays_strict() {
        let mut journal = sample_journal_with_actor("actor_haitang", "顾海棠");
        let path = vec!["n1".to_string()];

        // 188-char Chinese claim basis (the exact failure case from live testing) must stay untouched (<= 360).
        let basis_188: String = "她在客厅面对质询时先以平静的语调否认私自藏匿钥匙，随后在视线移向浴室门缝时指尖微不可察地收紧，显露出既想维持体面又担忧秘密曝光的矛盾心理；"
            .repeat(3)
            .chars()
            .take(188)
            .collect();
        assert_eq!(basis_188.chars().count(), 188);

        // 500-char Chinese prose (exceeds 360) must be gracefully clamped with `…` to <= 360.
        let prose_500: String = "在经历深夜对峙后，她表面顺从地答应配合后续安排，内心却仍在反复权衡是否要提前转移重要证物。"
            .repeat(12)
            .chars()
            .take(500)
            .collect();
        assert_eq!(prose_500.chars().count(), 500);

        // 200-char short field (`authority` / `timeWindow`, validator cap 160) must clamp to <= 160.
        let short_200: String = "仅在客厅无人且房门反锁的短暂空档内，她才拥有独自整理随身物件并确认暗格状态的权限，期间仍需留意走廊脚步声。"
            .repeat(5)
            .chars()
            .take(200)
            .collect();
        assert_eq!(short_200.chars().count(), 200);

        // Build > 16 ops and > 12 list items to verify both op-count and list-item caps.
        let mut raw_ops: Vec<Value> = vec![
            serde_json::json!({
                "op": "recordObservation",
                "claimId": "claim_1",
                "axis": "field",
                "conditions": prose_500,
                "text": prose_500,
                "basis": basis_188,
                "evidenceIds": vec!["ev_1"; 15],
                "stability": "tentative",
                "resistanceFactors": vec![prose_500.clone(); 15],
            }),
            serde_json::json!({
                "op": "suggestAction",
                "agendaId": "ag_1",
                "intent": prose_500,
                "preconditions": vec![prose_500.clone(); 14],
                "authority": short_200,
                "timeWindow": short_200,
                "storyDeadline": short_200,
                "status": "intent",
                "evidenceIds": ["ev_1"],
                "disclosedTo": vec!["actor_haitang"; 15],
                "targetIds": vec!["actor_haitang"; 15],
            }),
        ];
        for i in 0..18 {
            raw_ops.push(serde_json::json!({
                "op": "noOp",
                "reason": format!("第{i}条补充说明：{}", prose_500),
            }));
        }
        assert!(raw_ops.len() > MAX_MIND_OPS_PER_DELTA);

        let raw_payload = serde_json::json!({
            "schemaVersion": THEATER_MIND_JOURNAL_SCHEMA_VERSION,
            "actors": [{
                "actorId": "actor_haitang",
                "baseRevision": 0,
                "ops": raw_ops,
            }]
        })
        .to_string();

        let deltas = parse_living_mind_analyzer_json(&raw_payload, "n1", "req_clamp", None)
            .expect("overlong LLM prose JSON must parse cleanly after clamping");
        assert_eq!(deltas.len(), 1);
        let delta = &deltas[0];
        assert_eq!(delta.ops.len(), MAX_MIND_OPS_PER_DELTA);

        match &delta.ops[0] {
            TheaterMindDeltaOp::RecordObservation {
                text,
                basis,
                conditions,
                evidence_ids,
                resistance_factors,
                ..
            } => {
                assert_eq!(basis, &basis_188, "188-char claim basis must remain untouched");
                assert!(text.ends_with('…') && text.chars().count() <= MAX_MIND_TEXT_CHARS);
                let cond = conditions.as_deref().unwrap_or("");
                assert!(cond.ends_with('…') && cond.chars().count() <= MAX_MIND_TEXT_CHARS);
                assert_eq!(evidence_ids.len(), MAX_MIND_LIST_ITEMS);
                assert_eq!(resistance_factors.len(), MAX_MIND_LIST_ITEMS);
                assert!(resistance_factors
                    .iter()
                    .all(|rf| rf.ends_with('…') && rf.chars().count() <= MAX_MIND_TEXT_CHARS));
            }
            other => panic!("expected RecordObservation, got {other:?}"),
        }

        match &delta.ops[1] {
            TheaterMindDeltaOp::SuggestAction {
                intent,
                authority,
                time_window,
                story_deadline,
                preconditions,
                disclosed_to,
                target_ids,
                ..
            } => {
                assert!(intent.ends_with('…') && intent.chars().count() <= MAX_MIND_TEXT_CHARS);
                assert!(
                    authority.ends_with('…')
                        && authority.chars().count() <= MAX_MIND_SHORT_TEXT_CHARS
                );
                assert!(time_window
                    .as_deref()
                    .is_some_and(|s| s.ends_with('…') && s.chars().count() <= MAX_MIND_SHORT_TEXT_CHARS));
                assert!(story_deadline
                    .as_deref()
                    .is_some_and(|s| s.ends_with('…') && s.chars().count() <= MAX_MIND_SHORT_TEXT_CHARS));
                assert_eq!(preconditions.len(), MAX_MIND_LIST_ITEMS);
                assert_eq!(disclosed_to.len(), MAX_MIND_LIST_ITEMS);
                assert_eq!(target_ids.len(), MAX_MIND_LIST_ITEMS);
            }
            other => panic!("expected SuggestAction, got {other:?}"),
        }

        // Clamped delta commits cleanly through strict validator.
        let applied = validate_and_apply_analyzer_delta(
            &mut journal,
            &path,
            "n1",
            None,
            &[],
            deltas.into_iter().next().unwrap(),
        )
        .expect("clamped LLM analyzer delta must pass strict validation and commit");
        assert!(applied);

        // Direct validator MUST STILL strictly reject unclamped >360-char prose and >160-char IDs.
        let runaway_prose_err = validate_and_apply_analyzer_delta(
            &mut journal,
            &path,
            "n1",
            None,
            &[],
            TheaterMindDelta {
                id: "d_runaway_prose".into(),
                node_id: "n1".into(),
                actor_id: "actor_haitang".into(),
                base_revision: 1,
                revision: 0,
                ops: vec![TheaterMindDeltaOp::RecordObservation {
                    claim_id: "claim_2".into(),
                    axis: TheaterMindAxis::Field,
                    target_id: None,
                    conditions: None,
                    text: "合法摘要".into(),
                    basis: "超".repeat(MAX_MIND_TEXT_CHARS + 10),
                    evidence_ids: vec!["ev_1".into()],
                    stability: TheaterMindStabilityKind::Tentative,
                    resistance_factors: vec![],
                }],
                request_id: "req_runaway_prose".into(),
                origin: "analyzer".into(),
                source_fingerprint: None,
                created_at: 2,
            },
        )
        .unwrap_err();
        assert!(
            runaway_prose_err.contains("claim basis exceeds maximum length"),
            "direct validator must reject >360-char claim basis, got: {runaway_prose_err}"
        );

        let overlong_id_err = validate_and_apply_analyzer_delta(
            &mut journal,
            &path,
            "n1",
            None,
            &[],
            TheaterMindDelta {
                id: "d_overlong_id".into(),
                node_id: "n1".into(),
                actor_id: "actor_haitang".into(),
                base_revision: 1,
                revision: 0,
                ops: vec![TheaterMindDeltaOp::RecordObservation {
                    claim_id: "c".repeat(MAX_MIND_SHORT_TEXT_CHARS + 5),
                    axis: TheaterMindAxis::Field,
                    target_id: None,
                    conditions: None,
                    text: "合法摘要".into(),
                    basis: "合法依据".into(),
                    evidence_ids: vec!["ev_1".into()],
                    stability: TheaterMindStabilityKind::Tentative,
                    resistance_factors: vec![],
                }],
                request_id: "req_overlong_id".into(),
                origin: "analyzer".into(),
                source_fingerprint: None,
                created_at: 3,
            },
        )
        .unwrap_err();
        assert!(
            overlong_id_err.contains("claimId exceeds maximum length"),
            "direct validator must reject >160-char structural ID, got: {overlong_id_err}"
        );
    }

    #[test]
    fn t12_dynamic_ideology_tension_sliding_eros_revert_and_zero_jargon_projection() {
        let mut journal = sample_journal_with_actor("actor_haitang", "顾海棠");
        let path = vec!["n1".to_string(), "n2".to_string()];

        // 1. Parse dynamic ideology + eros ops using domain-specific semantic aliases.
        let raw_v1 = r#"{
            "schemaVersion": 1,
            "actors": [{
                "actorId": "actor_haitang",
                "baseRevision": 0,
                "ops": [
                    {
                        "op": "updateIdeologyDomain",
                        "axis": "fieldology",
                        "tension": { "primary": "order", "motion": "anchored" },
                        "worldHorizon": "默认夫妻私密关上门就能消化一切矛盾",
                        "boundaryAndTaboo": "绝不允许外人介入两人的婚姻秩序",
                        "fieldFissure": "外部诱惑与隐秘渴望开始撕扯体面边界",
                        "causalLoop": "先守住二人封闭秩序，再把一切越界想象压在可控范围内。",
                        "evidenceIds": ["ev_1"]
                    },
                    {
                        "op": "updateIdeologyDomain",
                        "axis": "ontology",
                        "tension": { "primary": "center", "pulling": "void", "motion": "oscillating" },
                        "realVsFacade": "合法婚姻与唯一偏爱是硬现实，表面规矩与身体姿态只是可折冲的媒介",
                        "selfAnchor": "始终把自我锚定在唯一妻子的位置上",
                        "ontologicalFissure": "嘴上坚持核心归属未变，身体却在反复让渡中感到自我被掏空",
                        "evidenceIds": ["ev_1"]
                    },
                    {
                        "op": "updateErosAxis",
                        "tension": { "primary": "center", "pulling": "conflict", "motion": "sliding" },
                        "loveVsLustSplit": "试图把身体退让与真心切割，拿迎合当留住对方的筹码",
                        "desireVsJouissance": "渴望被唯一偏爱，同时在被打破矜持的羞耻中产生隐秘快感",
                        "intimacyTabooAndTrigger": "最怕被当成随时可丢弃的玩物或遭遇公开冷落",
                        "evidenceIds": ["ev_1"]
                    }
                ]
            }]
        }"#;
        let deltas_v1 = parse_living_mind_analyzer_json(raw_v1, "n1", "req_ideology_1", None)
            .expect("dynamic ideology JSON should parse cleanly");
        assert_eq!(deltas_v1.len(), 1);
        assert!(validate_and_apply_analyzer_delta(
            &mut journal,
            &path,
            "n1",
            None,
            &[],
            deltas_v1[0].clone(),
        )
        .expect("v1 ideology delta should commit"));

        // 2. Slide field from Order(Anchored) -> Order->Conflict(Sliding) on n2.
        let raw_v2 = r#"{
            "schemaVersion": 1,
            "actors": [{
                "actorId": "actor_haitang",
                "baseRevision": 1,
                "ops": [{
                    "op": "updateIdeologyDomain",
                    "axis": "fieldology",
                    "tension": { "primary": "order", "pulling": "conflict", "motion": "sliding" },
                    "foundation": "生活已被切分为体面表界与私下越界规训两套并存规则",
                    "anchorOrBoundary": "可以在夹缝中遮蔽周旋，但绝不允许公开摧毁名分",
                    "fissureOrTension": "日常遮蔽越来越难以隔断两套规则的正面碰撞",
                    "failingPremise": "原本以为关上门二人内部调适就能彻底消化一切",
                    "shiftSummary": "外部契约落地，封闭二人秩序滑向表里冲突",
                    "evidenceIds": ["ev_1"]
                }]
            }]
        }"#;
        let deltas_v2 = parse_living_mind_analyzer_json(raw_v2, "n2", "req_ideology_2", None)
            .expect("v2 sliding JSON should parse cleanly");
        assert!(validate_and_apply_analyzer_delta(
            &mut journal,
            &path,
            "n2",
            None,
            &[],
            deltas_v2[0].clone(),
        )
        .expect("v2 ideology delta should commit"));

        let view = replay_mind_journal_for_path(&journal, &path, Some("actor_haitang"), true)
            .into_iter()
            .next()
            .expect("actor view");
        let field = view.ideology.fieldology.as_ref().expect("fieldology state");
        assert_eq!(field.tension.primary, TheaterIdeologyPole::Order);
        assert_eq!(field.tension.pulling, Some(TheaterIdeologyPole::Conflict));
        assert_eq!(field.tension.motion, TheaterIdeologyMotion::Sliding);
        // Batch A (M06) non-core guard: ordinary analyzer update preserves established core `foundation`
        // while updating local boundary/fissure/tension and recording the sliding shift.
        assert!(
            field.foundation.contains("关上门就能消化一切矛盾"),
            "ordinary analyzer update must preserve established foundation, got: {}",
            field.foundation
        );
        assert!(
            field.anchor_or_boundary.contains("公开摧毁名分"),
            "local boundary must still update cleanly"
        );
        assert_eq!(view.ideology.shifts.len(), 1);
        assert_eq!(view.ideology.shifts[0].target_domain, "fieldology");
        let shift_id = view.ideology.shifts[0].id.clone();
        assert!(!view.ideology.shifts[0].reverted);
        assert!(view.ideology.eros.is_some());

        // 3. Zero-jargon prompt projection check.
        let cues = project_living_mind_prompt_cues(
            &journal,
            &path,
            true,
            &["顾海棠".to_string()],
            true,
            DEFAULT_LIVING_MIND_CUE_MAX_CHARS,
        );
        assert_eq!(cues.len(), 1);
        let cue_body = &cues[0].1;
        assert!(cue_body.contains("规则与忌讳"));
        assert!(cue_body.contains("在意与执念"));
        assert!(cue_body.contains("亲密与爱欲"));
        for banned in ["场域论", "本体论", "认识论", "目的论", "Fieldology", "fieldology", "固守", "滑移", "拉康"] {
            assert!(
                !cue_body.contains(banned),
                "main-turn prompt projection must stay zero-jargon, leaked '{banned}' in:\n{cue_body}"
            );
        }

        // 4. Director one-click revert restores prior fieldology state.
        let revert_res = apply_director_review_action(
            &mut journal,
            &path,
            "n2",
            "actor_haitang",
            view.revision,
            &shift_id,
            TheaterMindReviewAction::RevertIdeologyShift,
            None,
            Some("回滚本次滑动".into()),
            true,
            "living_mind_four",
        );
        assert!(revert_res.applied);
        let reverted_view = revert_res.actor_view.expect("reverted view");
        let restored_field = reverted_view
            .ideology
            .fieldology
            .as_ref()
            .expect("restored fieldology");
        assert_eq!(restored_field.tension.motion, TheaterIdeologyMotion::Anchored);
        assert_eq!(restored_field.tension.pulling, None);
        assert!(reverted_view.ideology.shifts[0].reverted);

        // 5. Director domain lock blocks subsequent analyzer overwrite on locked domain.
        let lock_res = apply_director_review_action(
            &mut journal,
            &path,
            "n2",
            "actor_haitang",
            reverted_view.revision,
            "fieldology",
            TheaterMindReviewAction::LockIdeologyDomain,
            None,
            None,
            true,
            "living_mind_four",
        );
        assert!(lock_res.applied);
        let locked_rev = lock_res.actor_revision;
        assert!(validate_and_apply_analyzer_delta(
            &mut journal,
            &path,
            "n2",
            None,
            &[],
            TheaterMindDelta {
                id: "d_blocked_by_lock".into(),
                node_id: "n2".into(),
                actor_id: "actor_haitang".into(),
                base_revision: locked_rev,
                revision: 0,
                ops: vec![TheaterMindDeltaOp::UpdateIdeologyDomain {
                    axis: TheaterMindAxis::Field,
                    tension: TheaterIdeologyTension {
                        primary: TheaterIdeologyPole::Void,
                        pulling: None,
                        motion: TheaterIdeologyMotion::Rupturing,
                    },
                    tension_patch: None,
                    foundation: "试图覆盖锁定域".into(),
                    anchor_or_boundary: String::new(),
                    fissure_or_tension: String::new(),
                    causal_loop: None,
                    failing_premise: None,
                    shift_summary: None,
                    evidence_ids: vec!["ev_1".into()],
                }],
                request_id: "req_blocked_by_lock".into(),
                origin: "analyzer".into(),
                source_fingerprint: None,
                created_at: 99,
            },
        )
        .expect("commit succeeds but locked domain skips overwrite"));
        let post_lock_view = replay_mind_journal_for_path(&journal, &path, Some("actor_haitang"), true)
            .into_iter()
            .next()
            .expect("post lock view");
        assert_eq!(
            post_lock_view
                .ideology
                .fieldology
                .as_ref()
                .unwrap()
                .tension
                .primary,
            TheaterIdeologyPole::Order,
            "locked domain must remain untouched by analyzer delta"
        );

        // 6. Real gemini-4-hydrogen typo: missing opening quote on key + stray `\"` before value.
        let missing_open_key_raw = r#"{"schemaVersion":1,"actors":[{"actorId":"actor_yukari","baseRevision":0,"ops":[{"op":"suggestAction","agendaId":"agenda_yukari_hold_line","targetIds":["龙傲天"],intent":\"守住「只去一次」底线","preconditions":[],"authority":"self","status":"intent","evidenceIds":["ev_1"],"disclosedTo":[]}]}]}"#;
        let parsed_missing_open =
            parse_living_mind_analyzer_json(missing_open_key_raw, "n3", "req_missing_open", None)
                .expect("missing-opening-quote key and stray value backslash should auto-repair");
        assert_eq!(parsed_missing_open.len(), 1);
        assert_eq!(parsed_missing_open[0].ops.len(), 1);

        // 7. Real gemini-4-hydrogen schema slip: string passed for `preconditions` sequence +
        //    empty-string `tension.pulling` + string array passed for prose slot.
        let scalar_for_seq_raw = r#"{"schemaVersion":1,"actors":[{"actorId":"actor_yukari","baseRevision":0,"ops":[
            {"op":"suggestAction","agendaId":"ag1","targetIds":"龙傲天","intent":"守住底线","preconditions":"丈夫先开口提俱乐部或协议，且态度仍温柔不逼迫。","authority":"self","status":"intent","evidenceIds":"ev_1","disclosedTo":null},
            {"op":"updateIdeologyDomain","axis":"fieldology","tension":{"primary":"Order","pulling":"none","motion":"Anchored"},"foundation":["规则A","规则B"],"anchorOrBoundary":null,"fissureOrTension":"裂缝","evidenceIds":["ev_1"]}
        ]}]}"#;
        let parsed_norm =
            parse_living_mind_analyzer_json(scalar_for_seq_raw, "n4", "req_norm_shape", None)
                .expect("scalar-for-sequence and empty/none pulling should auto-normalize");
        assert_eq!(parsed_norm.len(), 1);
        assert_eq!(parsed_norm[0].ops.len(), 2);
        match &parsed_norm[0].ops[0] {
            TheaterMindDeltaOp::SuggestAction {
                target_ids,
                preconditions,
                evidence_ids,
                disclosed_to,
                ..
            } => {
                assert_eq!(target_ids, &vec!["龙傲天".to_string()]);
                assert_eq!(
                    preconditions,
                    &vec!["丈夫先开口提俱乐部或协议，且态度仍温柔不逼迫。".to_string()]
                );
                assert_eq!(evidence_ids, &vec!["ev_1".to_string()]);
                assert!(disclosed_to.is_empty());
            }
            other => panic!("expected SuggestAction, got {other:?}"),
        }
        match &parsed_norm[0].ops[1] {
            TheaterMindDeltaOp::UpdateIdeologyDomain {
                tension,
                foundation,
                anchor_or_boundary,
                ..
            } => {
                assert_eq!(tension.primary, TheaterIdeologyPole::Order);
                assert_eq!(tension.pulling, None);
                assert_eq!(foundation, "规则A；规则B");
                assert_eq!(anchor_or_boundary, "");
            }
            other => panic!("expected UpdateIdeologyDomain, got {other:?}"),
        }

        // 8. Director explicit EditIdeologyDomain CAN still revise core foundation & primary pole.
        let edit_res = apply_director_review_action(
            &mut journal,
            &path,
            "n2",
            "actor_haitang",
            post_lock_view.revision,
            "fieldology",
            TheaterMindReviewAction::EditIdeologyDomain,
            Some(
                r#"{"tension":{"primary":"conflict","pulling":"order","motion":"sliding"},"field1":"导演确认后的双轨表界基底","field2":"新边界","field3":"新裂隙"}"#
                    .into(),
            ),
            None,
            true,
            "living_mind_four",
        );
        assert!(edit_res.applied);
        let edited_field = edit_res
            .actor_view
            .unwrap()
            .ideology
            .fieldology
            .unwrap();
        assert_eq!(edited_field.tension.primary, TheaterIdeologyPole::Conflict);
        assert_eq!(edited_field.foundation, "导演确认后的双轨表界基底");
    }

    #[test]
    fn batch_a_m01_m02_m03_m04_m06_m12_regression_suite() {
        // --- M01: Patch-before-default preserves omitted/null/blank slots & tension + merges core evidence ---
        let mut journal = sample_journal_with_actor("actor_lin", "林晚");
        journal.evidence.push(TheaterMindEvidenceRef {
            id: "ev_2".into(),
            kind: "turn".into(),
            source_id: "n2".into(),
            source_revision: "1".into(),
            node_id: Some("n2".into()),
            scope: "scene".into(),
            owner: "scene".into(),
            excerpt: "第二幕雨夜对话".into(),
            invalidated: false,
        });
        journal.evidence.push(TheaterMindEvidenceRef {
            id: "ev_sibling".into(),
            kind: "turn".into(),
            source_id: "n_sib".into(),
            source_revision: "1".into(),
            node_id: Some("n_sib".into()),
            scope: "scene".into(),
            owner: "scene".into(),
            excerpt: "平行分支证据".into(),
            invalidated: false,
        });
        let path = vec!["n1".to_string(), "n2".to_string()];

        // Establish ontology (Center -> Void, Oscillating) and eros (Center -> Conflict, Sliding).
        let seed_raw = r#"{
            "schemaVersion": 1,
            "actors": [{
                "actorId": "actor_lin",
                "baseRevision": 0,
                "ops": [
                    {
                        "op": "updateIdeologyDomain",
                        "axis": "ontology",
                        "tension": { "primary": "center", "pulling": "void", "motion": "oscillating" },
                        "foundation": "唯一承诺不可置换",
                        "anchorOrBoundary": "自尊与契约支点",
                        "fissureOrTension": "旧裂隙",
                        "causalLoop": "先稳住自身中心，再试探对方真意",
                        "evidenceIds": ["ev_1"]
                    },
                    {
                        "op": "updateErosAxis",
                        "tension": { "primary": "center", "pulling": "conflict", "motion": "sliding" },
                        "loveVsLustSplit": "把真心与身体切开",
                        "desireVsJouissance": "既要偏爱又怕沉溺",
                        "intimacyTabooAndTrigger": "最忌被当成替代品",
                        "evidenceIds": ["ev_1"]
                    }
                ]
            }]
        }"#;
        let seed_deltas = parse_living_mind_analyzer_json(seed_raw, "n1", "req_m01_seed", None)
            .expect("seed json");
        assert_eq!(
            validate_and_apply_analyzer_delta(&mut journal, &path, "n1", None, &[], seed_deltas[0].clone()),
            Ok(true)
        );

        // Partial patch omitting `tension`, `foundation`, `anchorOrBoundary`, and sending `null`/`"  "` for Eros.
        let patch_raw = r#"{
            "schemaVersion": 1,
            "actors": [{
                "actorId": "actor_lin",
                "baseRevision": 1,
                "ops": [
                    {
                        "op": "updateIdeologyDomain",
                        "axis": "ontology",
                        "foundation": null,
                        "anchorOrBoundary": "   ",
                        "fissureOrTension": "雨夜失约让裂隙加深",
                        "evidenceIds": ["ev_2"]
                    },
                    {
                        "op": "updateErosAxis",
                        "tension": { "motion": "rupturing" },
                        "loveVsLustSplit": null,
                        "desireVsJouissance": "",
                        "intimacyTabooAndTrigger": "听到替代品一词当场僵住",
                        "evidenceIds": ["ev_2"]
                    }
                ]
            }]
        }"#;
        let patch_deltas = parse_living_mind_analyzer_json(patch_raw, "n2", "req_m01_patch", None)
            .expect("partial patch json");
        assert_eq!(
            validate_and_apply_analyzer_delta(&mut journal, &path, "n2", None, &[], patch_deltas[0].clone()),
            Ok(true)
        );
        let v_m01 = replay_mind_journal_for_path(&journal, &path, Some("actor_lin"), true)
            .into_iter()
            .next()
            .unwrap();
        let onto = v_m01.ideology.ontology.as_ref().unwrap();
        assert_eq!(onto.tension.primary, TheaterIdeologyPole::Center);
        assert_eq!(onto.tension.pulling, Some(TheaterIdeologyPole::Void));
        assert_eq!(onto.tension.motion, TheaterIdeologyMotion::Oscillating);
        assert_eq!(onto.foundation, "唯一承诺不可置换");
        assert_eq!(onto.anchor_or_boundary, "自尊与契约支点");
        assert_eq!(onto.fissure_or_tension, "雨夜失约让裂隙加深");
        assert_eq!(onto.evidence_ids, vec!["ev_1".to_string(), "ev_2".to_string()]);
        let eros = v_m01.ideology.eros.as_ref().unwrap();
        assert_eq!(eros.tension.primary, TheaterIdeologyPole::Center);
        assert_eq!(eros.tension.pulling, Some(TheaterIdeologyPole::Conflict));
        assert_eq!(eros.tension.motion, TheaterIdeologyMotion::Rupturing);
        assert_eq!(eros.love_vs_lust_split, "把真心与身体切开");
        assert_eq!(eros.desire_vs_jouissance, "既要偏爱又怕沉溺");
        assert_eq!(eros.intimacy_taboo_and_trigger, "听到替代品一词当场僵住");
        assert_eq!(eros.evidence_ids, vec!["ev_1".to_string(), "ev_2".to_string()]);

        // --- M06: Non-core guard rejects pure core rewrite / primary flip with no valid local delta ---
        let pure_core_flip_raw = r#"{
            "schemaVersion": 1,
            "actors": [{
                "actorId": "actor_lin",
                "baseRevision": 2,
                "ops": [{
                    "op": "updateIdeologyDomain",
                    "axis": "ontology",
                    "tension": { "primary": "void" },
                    "foundation": "试图直接推翻本体基底",
                    "evidenceIds": ["ev_2"]
                }]
            }]
        }"#;
        let flip_deltas =
            parse_living_mind_analyzer_json(pure_core_flip_raw, "n2", "req_m06_flip", None)
                .expect("flip json");
        let flip_err = validate_and_apply_analyzer_delta(
            &mut journal,
            &path,
            "n2",
            None,
            &[],
            flip_deltas[0].clone(),
        )
        .expect_err("ordinary analyzer update must reject pure core foundation/primary rewrite");
        assert!(flip_err.contains("director/Event confirmation"));

        // --- M02: Lock check runs BEFORE causal_loop mutation ---
        let lock_res = apply_director_review_action(
            &mut journal,
            &path,
            "n2",
            "actor_lin",
            v_m01.revision,
            "ontology",
            TheaterMindReviewAction::LockIdeologyDomain,
            None,
            None,
            true,
            "living_mind_four",
        );
        assert!(lock_res.applied);
        let locked_rev = lock_res.actor_revision;
        let bypass_loop_raw = format!(
            r#"{{"schemaVersion":1,"actors":[{{"actorId":"actor_lin","baseRevision":{locked_rev},"ops":[{{"op":"updateIdeologyDomain","axis":"ontology","fissureOrTension":"试图改写","causalLoop":"恶意覆写锁定的因果环","evidenceIds":["ev_2"]}}]}}]}}"#
        );
        let bypass_deltas =
            parse_living_mind_analyzer_json(&bypass_loop_raw, "n2", "req_m02_bypass", None)
                .expect("bypass json");
        let bypass_err = validate_and_apply_analyzer_delta(
            &mut journal,
            &path,
            "n2",
            None,
            &[],
            bypass_deltas[0].clone(),
        )
        .expect_err("locked domain must reject causalLoop overwrite");
        assert!(bypass_err.contains("manually locked"));
        let v_after_lock = replay_mind_journal_for_path(&journal, &path, Some("actor_lin"), true)
            .into_iter()
            .next()
            .unwrap();
        assert_eq!(
            v_after_lock.ideology.causal_loop,
            "先稳住自身中心，再试探对方真意"
        );

        // --- M04: Reject empty evidenceIds, off-branch sibling evidence, and post-trim omitted evidence ---
        let empty_ev_raw = format!(
            r#"{{"schemaVersion":1,"actors":[{{"actorId":"actor_lin","baseRevision":{locked_rev},"ops":[{{"op":"updateIdeologyDomain","axis":"fieldology","foundation":"现实规则","evidenceIds":[]}}]}}]}}"#
        );
        let empty_ev_deltas =
            parse_living_mind_analyzer_json(&empty_ev_raw, "n2", "req_m04_empty", None).unwrap();
        assert!(validate_and_apply_analyzer_delta(
            &mut journal,
            &path,
            "n2",
            None,
            &[],
            empty_ev_deltas[0].clone(),
        )
        .unwrap_err()
        .contains("at least one valid evidenceId"));

        let sib_ev_raw = format!(
            r#"{{"schemaVersion":1,"actors":[{{"actorId":"actor_lin","baseRevision":{locked_rev},"ops":[{{"op":"updateIdeologyDomain","axis":"fieldology","foundation":"现实规则","evidenceIds":["ev_sibling"]}}]}}]}}"#
        );
        let sib_ev_deltas =
            parse_living_mind_analyzer_json(&sib_ev_raw, "n2", "req_m04_sib", None).unwrap();
        assert!(validate_and_apply_analyzer_delta(
            &mut journal,
            &path,
            "n2",
            None,
            &[],
            sib_ev_deltas[0].clone(),
        )
        .unwrap_err()
        .contains("off-branch"));

        let trimmed_raw = format!(
            r#"{{"schemaVersion":1,"actors":[{{"actorId":"actor_lin","baseRevision":{locked_rev},"ops":[{{"op":"updateIdeologyDomain","axis":"fieldology","foundation":"现实规则","evidenceIds":["ev_2"]}}]}}]}}"#
        );
        let trimmed_deltas =
            parse_living_mind_analyzer_json(&trimmed_raw, "n2", "req_m04_trim", None).unwrap();
        let allowed_only_ev1: HashSet<String> = ["ev_1".to_string()].into_iter().collect();
        assert!(validate_and_apply_analyzer_delta_with_citable_evidence(
            &mut journal,
            &path,
            "n2",
            None,
            &[],
            Some(&allowed_only_ev1),
            trimmed_deltas[0].clone(),
        )
        .unwrap_err()
        .contains("post-trim citable"));

        // --- M03: Single Eros entry must NEVER suppress surviving legacy claims ---
        let mut mixed_j = sample_journal_with_actor("actor_mix", "沈清");
        let mix_path = vec!["n1".to_string()];
        assert_eq!(
            validate_and_apply_analyzer_delta(
                &mut mixed_j,
                &mix_path,
                "n1",
                None,
                &[],
                TheaterMindDelta {
                    id: "d_mix_legacy".into(),
                    node_id: "n1".into(),
                    actor_id: "actor_mix".into(),
                    base_revision: 0,
                    revision: 0,
                    ops: vec![
                        TheaterMindDeltaOp::RecordObservation {
                            claim_id: "c_legacy_field".into(),
                            axis: TheaterMindAxis::Field,
                            target_id: None,
                            conditions: None,
                            text: "账房规矩由契约决定".into(),
                            basis: "card".into(),
                            evidence_ids: vec!["ev_1".into()],
                            stability: TheaterMindStabilityKind::Habitual,
                            resistance_factors: vec![],
                        },
                        TheaterMindDeltaOp::UpdateErosAxis {
                            tension: TheaterIdeologyTension {
                                primary: TheaterIdeologyPole::Center,
                                pulling: None,
                                motion: TheaterIdeologyMotion::Anchored,
                            },
                            tension_patch: None,
                            love_vs_lust_split: "只对特定一人破例".into(),
                            desire_vs_jouissance: String::new(),
                            intimacy_taboo_and_trigger: String::new(),
                            failing_premise: None,
                            shift_summary: None,
                            evidence_ids: vec!["ev_1".into()],
                        },
                    ],
                    request_id: "req_mix_1".into(),
                    origin: "analyzer".into(),
                    source_fingerprint: None,
                    created_at: 1,
                },
            ),
            Ok(true)
        );
        let mix_view = replay_mind_journal_for_path(&mixed_j, &mix_path, Some("actor_mix"), true)
            .into_iter()
            .next()
            .unwrap();
        let surviving = surviving_legacy_claims_for_view(&mix_view);
        assert_eq!(surviving.len(), 1);
        assert_eq!(surviving[0].id, "c_legacy_field");
        let mix_cues = project_living_mind_prompt_cues_with_budgets(
            &mixed_j,
            &mix_path,
            false,
            &[],
            true,
            1_400,
            2_048,
        );
        assert_eq!(mix_cues.len(), 1);
        assert!(mix_cues[0].1.contains("账房规矩由契约决定"));
        assert!(mix_cues[0].1.contains("只对特定一人破例"));

        // --- M12: Round-robin across actors + whole-sentence negation/condition drop + token cap ---
        let mut rr_j = TheaterMindJournal::default();
        rr_j.evidence.push(TheaterMindEvidenceRef {
            id: "ev_rr".into(),
            kind: "turn".into(),
            source_id: "n1".into(),
            source_revision: "1".into(),
            node_id: Some("n1".into()),
            scope: "scene".into(),
            owner: "scene".into(),
            excerpt: "双人对峙".into(),
            invalidated: false,
        });
        for (aid, name, claim1, claim2) in [
            (
                "actor_1",
                "甲角",
                "绝对不会交出账本钥匙，除非长老亲自到场签押确认并当面解除旧契约。".to_string(),
                "平日习惯先核对印章再开口".to_string(),
            ),
            (
                "actor_2",
                "乙角",
                "正在暗中核对库房回执".to_string(),
                "担心账目外泄牵连家眷".to_string(),
            ),
        ] {
            rr_j.actors.push(TheaterMindActorRef {
                actor_id: aid.into(),
                author_entity_id: None,
                canonical_name: name.into(),
                aliases: vec![],
                source: "card".into(),
                first_seen_node_id: Some("n1".into()),
            });
            assert_eq!(
                validate_and_apply_analyzer_delta(
                    &mut rr_j,
                    &mix_path,
                    "n1",
                    None,
                    &[],
                    TheaterMindDelta {
                        id: format!("d_rr_{aid}"),
                        node_id: "n1".into(),
                        actor_id: aid.into(),
                        base_revision: 0,
                        revision: 0,
                        ops: vec![
                            TheaterMindDeltaOp::RecordObservation {
                                claim_id: format!("c1_{aid}"),
                                axis: TheaterMindAxis::Field,
                                target_id: None,
                                conditions: None,
                                text: claim1,
                                basis: "scene".into(),
                                evidence_ids: vec!["ev_rr".into()],
                                stability: TheaterMindStabilityKind::Habitual,
                                resistance_factors: vec![],
                            },
                            TheaterMindDeltaOp::RecordObservation {
                                claim_id: format!("c2_{aid}"),
                                axis: TheaterMindAxis::Ontology,
                                target_id: None,
                                conditions: None,
                                text: claim2,
                                basis: "scene".into(),
                                evidence_ids: vec!["ev_rr".into()],
                                stability: TheaterMindStabilityKind::Habitual,
                                resistance_factors: vec![],
                            },
                        ],
                        request_id: format!("req_rr_{aid}"),
                        origin: "analyzer".into(),
                        source_fingerprint: None,
                        created_at: 1,
                    },
                ),
                Ok(true)
            );
        }

        // Tight token cap (55 tokens): must give BOTH actors cue #1 round-robin, strictly respect
        // token ceiling, and NEVER clip the `绝对不会...除非...` clause mid-sentence!
        let rr_cues = project_living_mind_prompt_cues_with_budgets(
            &rr_j,
            &mix_path,
            false,
            &[],
            true,
            1_400,
            55,
        );
        let rr_tokens: usize = rr_cues
            .iter()
            .map(|(h, b)| estimate_domain_tokens(&format!("{h}\n{b}")))
            .sum();
        assert!(rr_tokens <= 55, "projected tokens {rr_tokens} exceeded cap 55");
        assert_eq!(rr_cues.len(), 2, "round-robin must include both actors before second cues");
        for (_, body) in &rr_cues {
            if body.contains("绝对不会交出账本钥匙") {
                assert!(
                    body.contains("除非长老亲自到场签押确认"),
                    "negation/condition clause must never be clipped mid-sentence: {body}"
                );
            }
        }
    }

    #[test]
    fn extract_strict_json_strips_reasoning_xml_blocks_and_fences_while_rejecting_free_prose() {
        let payload = r#"{"schemaVersion": 1, "actors": [{"actorId": "actor_elaina", "baseRevision": 0, "ops": []}]}"#;

        // 1. `<think_nya>...</think_nya>\n```json\n{...}\n```` (Meowssiah / SPreset leak)
        let with_think_nya_fence = format!(
            "<think_nya>\n先核对本轮证据，保持严格 JSON 输出。\n</think_nya>\n```json\n{payload}\n```"
        );
        let d1 = parse_living_mind_analyzer_json(&with_think_nya_fence, "n1", "req_tn1", None)
            .expect("<think_nya> + ```json fence must parse cleanly");
        assert_eq!(d1.len(), 1);
        assert_eq!(d1[0].actor_id, "actor_elaina");

        // 2. Repeated mixed-case `<THINK>...</THINK><reasoning>...</reasoning>\n{...}` + trailing `<thought>...</thought>`
        let with_think_bare = format!(
            "<THINK>分析阶段一</THINK>\n<Reasoning>分析阶段二</Reasoning>\n{payload}\n<thought>尾注</thought>"
        );
        let d2 = parse_living_mind_analyzer_json(&with_think_bare, "n1", "req_tn2", None)
            .expect("leading/trailing reasoning XML blocks around bare JSON object must parse cleanly");
        assert_eq!(d2.len(), 1);

        // 3. Short preamble + ```json fence still extracts cleanly.
        let with_preamble_fence = format!("分析结果如下：\n```JSON\n{payload}\n```");
        let d3 = parse_living_mind_analyzer_json(&with_preamble_fence, "n1", "req_tn3", None)
            .expect("short preamble + ```json fence must parse cleanly");
        assert_eq!(d3.len(), 1);

        // 4. Negative controls: pure prose, reasoning-only, and bare prose around unfenced `{...}` MUST still return Err!
        assert!(parse_living_mind_analyzer_json(
            "<think_nya>这是一段自由发挥的小说正文，没有输出任何 JSON。</think_nya>\n她合上账本，轻轻叹了口气。",
            "n1",
            "req_tn_neg1",
            None
        )
        .is_err());
        assert!(parse_living_mind_analyzer_json(
            "<think_nya>只有思考没有结果</think_nya>",
            "n1",
            "req_tn_neg2",
            None
        )
        .is_err());
        assert!(parse_living_mind_analyzer_json(
            &format!("前面夹带自由正文 {payload} 后面夹带自由正文"),
            "n1",
            "req_tn_neg3",
            None
        )
        .is_err());
    }
}
