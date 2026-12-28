//! Pure, deterministic Lean Phase 5B minimal contract/obligation and checked-`i64`
//! quantity state machine for Theater branches.
//!
//! Design invariants:
//! - Zero I/O, zero LLM calls, zero wall-clock time.
//! - `LedgerQuantityState::Unknown` is strictly distinct from `Known { amount: 0, .. }`:
//!   unknown balances can never be debited/adjusted and never trigger `ResourceShortage`.
//! - Single-writer ownership rule: `LedgerOwner::CardMvu` accounts are read-only
//!   observations (`ObserveMvuBalance`) and cannot be debited by `AdjustResource` or
//!   `RecordSettlement`.
//! - Append-only branch replay: filtering by `ancestor_node_ids`, deduplicating by
//!   `receipt_id`, and honoring path-local `ReverseReceipt` keeps forked story branches
//!   completely isolated and deterministic.
//! - Atomic validation: `validate_and_append_ledger_entry` mutates the journal ONLY when
//!   full candidate path replay succeeds.

use std::collections::{HashMap, HashSet};

use serde::{Deserialize, Serialize};

use super::world_inference::{WorldAudienceScope, WorldPremiseKind, WorldPremiseRecord};

pub const THEATER_RESOURCE_LEDGER_SCHEMA_VERSION: u32 = 1;
pub const RESOURCE_LEDGER_MAX_RECENT_RECEIPTS_IPC: usize = 12;

fn default_schema_version() -> u32 {
    THEATER_RESOURCE_LEDGER_SCHEMA_VERSION
}

// ---------------------------------------------------------------------------
// Core Types
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum LedgerQuantityState {
    #[default]
    Unknown,
    Known {
        amount: i64,
        #[serde(default)]
        scale: u8,
    },
}

impl LedgerQuantityState {
    pub fn is_known(&self) -> bool {
        matches!(self, Self::Known { .. })
    }

    pub fn known_amount(&self) -> Option<i64> {
        match self {
            Self::Known { amount, .. } => Some(*amount),
            Self::Unknown => None,
        }
    }

    pub fn format_display(&self, unit: &str) -> String {
        match self {
            Self::Unknown => "未知".to_string(),
            Self::Known { amount, scale } => {
                let formatted_num = format_scaled_i64(*amount, *scale);
                let unit_trimmed = unit.trim();
                if unit_trimmed.is_empty() {
                    formatted_num
                } else {
                    format!("{formatted_num} {unit_trimmed}")
                }
            }
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum LedgerOwner {
    #[default]
    TheaterManaged,
    CardMvu {
        path: String,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LedgerResourceAccount {
    pub id: String,
    pub label: String,
    pub unit: String,
    #[serde(default)]
    pub scale: u8,
    #[serde(default)]
    pub owner: LedgerOwner,
    #[serde(default)]
    pub balance: LedgerQuantityState,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shortage_threshold: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub updated_at_node_id: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LedgerObligationKind {
    Debt,
    Delivery,
    SupplyContract,
    Lease,
    #[default]
    Custom,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LedgerObligationStatus {
    #[default]
    Open,
    PartiallySettled,
    Fulfilled,
    Waived,
    Disputed,
    Cancelled,
}

impl LedgerObligationStatus {
    pub fn is_closed(&self) -> bool {
        matches!(self, Self::Fulfilled | Self::Waived | Self::Cancelled)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LedgerObligation {
    pub id: String,
    pub title: String,
    #[serde(default)]
    pub kind: LedgerObligationKind,
    pub creditor: String,
    pub debtor: String,
    pub unit: String,
    #[serde(default)]
    pub scale: u8,
    #[serde(default)]
    pub remaining: LedgerQuantityState,
    #[serde(default)]
    pub settled_total: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub due_hint: Option<String>,
    #[serde(default)]
    pub status: LedgerObligationStatus,
    #[serde(default)]
    pub extinguishes_rule_ids: Vec<String>,
    #[serde(default)]
    pub extinguishes_agenda_tags: Vec<String>,
    #[serde(default)]
    pub evidence_note: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub created_at_node_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub updated_at_node_id: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum LedgerOp {
    #[serde(rename_all = "camelCase")]
    UpsertResource {
        id: String,
        label: String,
        unit: String,
        #[serde(default)]
        scale: u8,
        #[serde(default)]
        owner: LedgerOwner,
        #[serde(default)]
        balance: LedgerQuantityState,
        #[serde(
            default,
            skip_serializing_if = "Option::is_none",
            alias = "shortage_threshold"
        )]
        shortage_threshold: Option<i64>,
    },
    #[serde(rename_all = "camelCase")]
    AdjustResource {
        #[serde(alias = "resource_id")]
        resource_id: String,
        delta: i64,
    },
    #[serde(rename_all = "camelCase")]
    ObserveMvuBalance {
        #[serde(alias = "resource_id")]
        resource_id: String,
        amount: i64,
    },
    #[serde(rename_all = "camelCase")]
    UpsertObligation {
        id: String,
        title: String,
        #[serde(default)]
        kind: LedgerObligationKind,
        creditor: String,
        debtor: String,
        unit: String,
        #[serde(default)]
        scale: u8,
        #[serde(default)]
        remaining: LedgerQuantityState,
        #[serde(
            default,
            skip_serializing_if = "Option::is_none",
            alias = "due_hint"
        )]
        due_hint: Option<String>,
        #[serde(
            default,
            alias = "extinguishes_rule_ids",
            alias = "linkedWorldLawIds",
            alias = "linked_world_law_ids"
        )]
        extinguishes_rule_ids: Vec<String>,
        #[serde(
            default,
            alias = "extinguishes_agenda_tags",
            alias = "linkedAgendaIds",
            alias = "linked_agenda_ids",
            alias = "linked_agenda_tags"
        )]
        extinguishes_agenda_tags: Vec<String>,
        #[serde(default, alias = "evidence_note")]
        evidence_note: String,
    },
    #[serde(rename_all = "camelCase")]
    RecordSettlement {
        #[serde(alias = "obligation_id")]
        obligation_id: String,
        #[serde(
            default,
            skip_serializing_if = "Option::is_none",
            alias = "resource_id"
        )]
        resource_id: Option<String>,
        amount: i64,
        #[serde(default, alias = "mark_fulfilled")]
        mark_fulfilled: bool,
    },
    #[serde(rename_all = "camelCase")]
    ExtendDue {
        #[serde(alias = "obligation_id")]
        obligation_id: String,
        #[serde(alias = "new_due_hint")]
        new_due_hint: String,
    },
    #[serde(rename_all = "camelCase")]
    TransitionObligation {
        #[serde(alias = "obligation_id")]
        obligation_id: String,
        #[serde(alias = "next_status")]
        next_status: LedgerObligationStatus,
    },
    #[serde(rename_all = "camelCase")]
    ReverseReceipt {
        #[serde(alias = "target_receipt_id")]
        target_receipt_id: String,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LedgerEntry {
    pub receipt_id: String,
    pub node_id: String,
    #[serde(default)]
    pub node_revision: u64,
    #[serde(default)]
    pub created_at: u64,
    pub op: LedgerOp,
    #[serde(default)]
    pub note: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TheaterResourceLedgerJournal {
    #[serde(default = "default_schema_version")]
    pub schema_version: u32,
    #[serde(default)]
    pub entries: Vec<LedgerEntry>,
}

impl Default for TheaterResourceLedgerJournal {
    fn default() -> Self {
        Self {
            schema_version: THEATER_RESOURCE_LEDGER_SCHEMA_VERSION,
            entries: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TheaterResourceLedgerState {
    #[serde(default)]
    pub resources: Vec<LedgerResourceAccount>,
    #[serde(default)]
    pub obligations: Vec<LedgerObligation>,
    #[serde(default)]
    pub applied_receipt_ids: Vec<String>,
    #[serde(default)]
    pub reversed_receipt_ids: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TheaterResourceLedgerSummary {
    #[serde(default = "default_schema_version")]
    pub schema_version: u32,
    #[serde(default)]
    pub resources: Vec<LedgerResourceAccount>,
    #[serde(default)]
    pub open_obligations: Vec<LedgerObligation>,
    #[serde(default)]
    pub closed_obligations: Vec<LedgerObligation>,
    #[serde(default)]
    pub recent_entries: Vec<LedgerEntry>,
    #[serde(default)]
    pub total_entry_count: usize,
}

impl Default for TheaterResourceLedgerSummary {
    fn default() -> Self {
        Self {
            schema_version: THEATER_RESOURCE_LEDGER_SCHEMA_VERSION,
            resources: Vec::new(),
            open_obligations: Vec::new(),
            closed_obligations: Vec::new(),
            recent_entries: Vec::new(),
            total_entry_count: 0,
        }
    }
}

// ---------------------------------------------------------------------------
// Formatting & Normalization Helpers
// ---------------------------------------------------------------------------

fn format_u128_with_commas(n: u128) -> String {
    let digits = n.to_string();
    let len = digits.len();
    if len <= 3 {
        return digits;
    }
    let mut out = String::with_capacity(len + (len - 1) / 3);
    for (idx, ch) in digits.chars().enumerate() {
        if idx > 0 && (len - idx) % 3 == 0 {
            out.push(',');
        }
        out.push(ch);
    }
    out
}

fn format_scaled_i64(amount: i64, scale: u8) -> String {
    let sign = if amount < 0 { "-" } else { "" };
    let abs_val = amount.unsigned_abs() as u128;
    if scale == 0 {
        return format!("{sign}{}", format_u128_with_commas(abs_val));
    }
    if scale <= 18 {
        let divisor = 10u128.pow(scale as u32);
        let whole = abs_val / divisor;
        let frac = abs_val % divisor;
        let width = scale as usize;
        format!("{sign}{}.{frac:0width$}", format_u128_with_commas(whole))
    } else {
        let digits = abs_val.to_string();
        let scale_usize = scale as usize;
        if digits.len() <= scale_usize {
            let zeros = "0".repeat(scale_usize - digits.len());
            format!("{sign}0.{zeros}{digits}")
        } else {
            let split = digits.len() - scale_usize;
            let whole = digits[..split].parse::<u128>().unwrap_or(0);
            format!("{sign}{}.{}", format_u128_with_commas(whole), &digits[split..])
        }
    }
}

fn normalize_quantity_for_scale(
    quantity: LedgerQuantityState,
    expected_scale: u8,
    context: &str,
) -> Result<LedgerQuantityState, String> {
    match quantity {
        LedgerQuantityState::Unknown => Ok(LedgerQuantityState::Unknown),
        LedgerQuantityState::Known { amount, scale } => {
            if amount < 0 {
                return Err(format!("{context}: negative quantity ({amount}) is not allowed"));
            }
            if scale == expected_scale {
                Ok(LedgerQuantityState::Known { amount, scale })
            } else if scale == 0 && expected_scale > 0 {
                Ok(LedgerQuantityState::Known {
                    amount,
                    scale: expected_scale,
                })
            } else {
                Err(format!(
                    "{context}: quantity scale {scale} does not match expected scale {expected_scale}"
                ))
            }
        }
    }
}

fn dedup_trimmed_strings(items: &[String]) -> Vec<String> {
    let mut out = Vec::new();
    let mut seen = HashSet::new();
    for raw in items {
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            continue;
        }
        let key = trimmed.to_ascii_lowercase();
        if seen.insert(key) {
            out.push(trimmed.to_string());
        }
    }
    out
}

fn normalize_optional_hint(raw: Option<&str>) -> Option<String> {
    raw.map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
}

fn obligation_status_label_zh(status: LedgerObligationStatus) -> &'static str {
    match status {
        LedgerObligationStatus::Open => "未结清",
        LedgerObligationStatus::PartiallySettled => "部分履约",
        LedgerObligationStatus::Fulfilled => "已结清",
        LedgerObligationStatus::Waived => "已豁免",
        LedgerObligationStatus::Disputed => "争议中",
        LedgerObligationStatus::Cancelled => "已取消",
    }
}

fn build_ancestor_set(ancestor_node_ids: &[String]) -> HashSet<&str> {
    ancestor_node_ids
        .iter()
        .map(|id| id.trim())
        .filter(|id| !id.is_empty())
        .collect()
}

// ---------------------------------------------------------------------------
// Deterministic Branch Replay & Atomic Append
// ---------------------------------------------------------------------------

fn replay_entries_for_path<'a, I>(
    entries: I,
    ancestor_node_ids: &[String],
) -> Result<TheaterResourceLedgerState, String>
where
    I: IntoIterator<Item = &'a LedgerEntry>,
{
    let ancestor_set = build_ancestor_set(ancestor_node_ids);
    if ancestor_set.is_empty() {
        return Ok(TheaterResourceLedgerState::default());
    }

    // 1. Filter to active ancestor path and deduplicate by receipt_id (first occurrence wins).
    let mut path_entries: Vec<&LedgerEntry> = Vec::new();
    let mut seen_receipt_ids: HashSet<String> = HashSet::new();
    for entry in entries {
        let node_id = entry.node_id.trim();
        if node_id.is_empty() {
            return Err("ledger entry node_id cannot be empty".to_string());
        }
        if !ancestor_set.contains(node_id) {
            continue;
        }
        let receipt_id = entry.receipt_id.trim();
        if receipt_id.is_empty() {
            return Err("ledger entry receipt_id cannot be empty".to_string());
        }
        if seen_receipt_ids.insert(receipt_id.to_string()) {
            path_entries.push(entry);
        }
    }

    // 2. Validate and collect ReverseReceipt targets on this branch path.
    let mut seen_non_reverse_before: HashSet<String> = HashSet::new();
    let mut reversed_set: HashSet<String> = HashSet::new();
    let mut reversed_receipt_ids: Vec<String> = Vec::new();

    for entry in &path_entries {
        let receipt_id = entry.receipt_id.trim();
        match &entry.op {
            LedgerOp::ReverseReceipt { target_receipt_id } => {
                let target = target_receipt_id.trim();
                if target.is_empty() {
                    return Err(format!(
                        "reverse_receipt '{receipt_id}': target_receipt_id cannot be empty"
                    ));
                }
                if target == receipt_id {
                    return Err(format!(
                        "reverse_receipt '{receipt_id}': cannot reverse itself"
                    ));
                }
                if !seen_non_reverse_before.contains(target) {
                    return Err(format!(
                        "reverse_receipt '{receipt_id}': target receipt '{target}' not found earlier on this branch path"
                    ));
                }
                if !reversed_set.insert(target.to_string()) {
                    return Err(format!(
                        "reverse_receipt '{receipt_id}': target receipt '{target}' is already reversed"
                    ));
                }
                reversed_receipt_ids.push(target.to_string());
            }
            _ => {
                seen_non_reverse_before.insert(receipt_id.to_string());
            }
        }
    }

    // 3. Replay non-reversed entries deterministically in order.
    let mut resources: Vec<LedgerResourceAccount> = Vec::new();
    let mut resource_index: HashMap<String, usize> = HashMap::new();
    let mut obligations: Vec<LedgerObligation> = Vec::new();
    let mut obligation_index: HashMap<String, usize> = HashMap::new();
    let mut applied_receipt_ids: Vec<String> = Vec::new();

    for entry in path_entries {
        let receipt_id = entry.receipt_id.trim();
        if reversed_set.contains(receipt_id) {
            continue;
        }
        let node_id = entry.node_id.trim().to_string();

        match &entry.op {
            LedgerOp::ReverseReceipt { .. } => {
                // Validated in pass 2; keep receipt recorded as applied.
                applied_receipt_ids.push(receipt_id.to_string());
            }
            LedgerOp::UpsertResource {
                id,
                label,
                unit,
                scale,
                owner,
                balance,
                shortage_threshold,
            } => {
                let id_t = id.trim();
                let label_t = label.trim();
                let unit_t = unit.trim();
                if id_t.is_empty() {
                    return Err(format!("upsert_resource '{receipt_id}': id cannot be empty"));
                }
                if label_t.is_empty() {
                    return Err(format!(
                        "upsert_resource '{receipt_id}': label cannot be empty"
                    ));
                }
                if unit_t.is_empty() {
                    return Err(format!(
                        "upsert_resource '{receipt_id}': unit cannot be empty"
                    ));
                }
                let normalized_owner = match owner {
                    LedgerOwner::TheaterManaged => LedgerOwner::TheaterManaged,
                    LedgerOwner::CardMvu { path } => {
                        let path_t = path.trim();
                        if path_t.is_empty() {
                            return Err(format!(
                                "upsert_resource '{receipt_id}': CardMvu path cannot be empty"
                            ));
                        }
                        LedgerOwner::CardMvu {
                            path: path_t.to_string(),
                        }
                    }
                };
                if let Some(threshold) = shortage_threshold {
                    if *threshold < 0 {
                        return Err(format!(
                            "upsert_resource '{receipt_id}': shortage_threshold ({threshold}) cannot be negative"
                        ));
                    }
                }
                let normalized_balance = normalize_quantity_for_scale(
                    *balance,
                    *scale,
                    &format!("upsert_resource '{receipt_id}'"),
                )?;

                let account = LedgerResourceAccount {
                    id: id_t.to_string(),
                    label: label_t.to_string(),
                    unit: unit_t.to_string(),
                    scale: *scale,
                    owner: normalized_owner,
                    balance: normalized_balance,
                    shortage_threshold: *shortage_threshold,
                    updated_at_node_id: Some(node_id),
                };

                if let Some(&idx) = resource_index.get(id_t) {
                    resources[idx] = account;
                } else {
                    let idx = resources.len();
                    resources.push(account);
                    resource_index.insert(id_t.to_string(), idx);
                }
                applied_receipt_ids.push(receipt_id.to_string());
            }
            LedgerOp::AdjustResource { resource_id, delta } => {
                let rid = resource_id.trim();
                let Some(&idx) = resource_index.get(rid) else {
                    return Err(format!(
                        "adjust_resource '{receipt_id}': resource '{rid}' not found"
                    ));
                };
                let res = &mut resources[idx];
                if matches!(res.owner, LedgerOwner::CardMvu { .. }) {
                    return Err(format!(
                        "adjust_resource '{receipt_id}': resource '{rid}' is owned by CardMvu and cannot be mutated directly"
                    ));
                }
                match res.balance {
                    LedgerQuantityState::Unknown => {
                        return Err(format!(
                            "adjust_resource '{receipt_id}': resource '{rid}' balance is unknown and cannot be adjusted"
                        ));
                    }
                    LedgerQuantityState::Known { amount, scale } => {
                        let next = amount.checked_add(*delta).ok_or_else(|| {
                            format!(
                                "adjust_resource '{receipt_id}': i64 overflow applying delta {delta} to balance {amount}"
                            )
                        })?;
                        if next < 0 {
                            return Err(format!(
                                "adjust_resource '{receipt_id}': insufficient balance in '{rid}' (balance {amount}, delta {delta})"
                            ));
                        }
                        res.balance = LedgerQuantityState::Known {
                            amount: next,
                            scale,
                        };
                        res.updated_at_node_id = Some(node_id);
                    }
                }
                applied_receipt_ids.push(receipt_id.to_string());
            }
            LedgerOp::ObserveMvuBalance {
                resource_id,
                amount,
            } => {
                let rid = resource_id.trim();
                let Some(&idx) = resource_index.get(rid) else {
                    return Err(format!(
                        "observe_mvu_balance '{receipt_id}': resource '{rid}' not found"
                    ));
                };
                if *amount < 0 {
                    return Err(format!(
                        "observe_mvu_balance '{receipt_id}': observed balance ({amount}) cannot be negative"
                    ));
                }
                let res = &mut resources[idx];
                if !matches!(res.owner, LedgerOwner::CardMvu { .. }) {
                    return Err(format!(
                        "observe_mvu_balance '{receipt_id}': resource '{rid}' is not CardMvu-owned"
                    ));
                }
                res.balance = LedgerQuantityState::Known {
                    amount: *amount,
                    scale: res.scale,
                };
                res.updated_at_node_id = Some(node_id);
                applied_receipt_ids.push(receipt_id.to_string());
            }
            LedgerOp::UpsertObligation {
                id,
                title,
                kind,
                creditor,
                debtor,
                unit,
                scale,
                remaining,
                due_hint,
                extinguishes_rule_ids,
                extinguishes_agenda_tags,
                evidence_note,
            } => {
                let id_t = id.trim();
                let title_t = title.trim();
                let creditor_t = creditor.trim();
                let debtor_t = debtor.trim();
                let unit_t = unit.trim();
                if id_t.is_empty() {
                    return Err(format!(
                        "upsert_obligation '{receipt_id}': id cannot be empty"
                    ));
                }
                if title_t.is_empty() {
                    return Err(format!(
                        "upsert_obligation '{receipt_id}': title cannot be empty"
                    ));
                }
                if creditor_t.is_empty() || debtor_t.is_empty() {
                    return Err(format!(
                        "upsert_obligation '{receipt_id}': creditor and debtor cannot be empty"
                    ));
                }
                if unit_t.is_empty() {
                    return Err(format!(
                        "upsert_obligation '{receipt_id}': unit cannot be empty"
                    ));
                }
                let normalized_remaining = normalize_quantity_for_scale(
                    *remaining,
                    *scale,
                    &format!("upsert_obligation '{receipt_id}'"),
                )?;
                let norm_due = normalize_optional_hint(due_hint.as_deref());
                let norm_rules = dedup_trimmed_strings(extinguishes_rule_ids);
                let norm_tags = dedup_trimmed_strings(extinguishes_agenda_tags);
                let norm_note = evidence_note.trim().to_string();

                if let Some(&idx) = obligation_index.get(id_t) {
                    let ob = &mut obligations[idx];
                    ob.title = title_t.to_string();
                    ob.kind = *kind;
                    ob.creditor = creditor_t.to_string();
                    ob.debtor = debtor_t.to_string();
                    ob.unit = unit_t.to_string();
                    ob.scale = *scale;
                    ob.remaining = normalized_remaining;
                    ob.due_hint = norm_due;
                    ob.extinguishes_rule_ids = norm_rules;
                    ob.extinguishes_agenda_tags = norm_tags;
                    ob.evidence_note = norm_note;
                    ob.updated_at_node_id = Some(node_id);
                } else {
                    let idx = obligations.len();
                    obligations.push(LedgerObligation {
                        id: id_t.to_string(),
                        title: title_t.to_string(),
                        kind: *kind,
                        creditor: creditor_t.to_string(),
                        debtor: debtor_t.to_string(),
                        unit: unit_t.to_string(),
                        scale: *scale,
                        remaining: normalized_remaining,
                        settled_total: 0,
                        due_hint: norm_due,
                        status: LedgerObligationStatus::Open,
                        extinguishes_rule_ids: norm_rules,
                        extinguishes_agenda_tags: norm_tags,
                        evidence_note: norm_note,
                        created_at_node_id: Some(node_id.clone()),
                        updated_at_node_id: Some(node_id),
                    });
                    obligation_index.insert(id_t.to_string(), idx);
                }
                applied_receipt_ids.push(receipt_id.to_string());
            }
            LedgerOp::RecordSettlement {
                obligation_id,
                resource_id,
                amount,
                mark_fulfilled,
            } => {
                let oid = obligation_id.trim();
                let Some(&ob_idx) = obligation_index.get(oid) else {
                    return Err(format!(
                        "record_settlement '{receipt_id}': obligation '{oid}' not found"
                    ));
                };
                if *amount <= 0 {
                    return Err(format!(
                        "record_settlement '{receipt_id}': settlement amount ({amount}) must be > 0"
                    ));
                }
                let ob = &obligations[ob_idx];
                if ob.status.is_closed() {
                    return Err(format!(
                        "record_settlement '{receipt_id}': obligation '{oid}' is already closed ({:?})",
                        ob.status
                    ));
                }

                let next_settled_total = ob.settled_total.checked_add(*amount).ok_or_else(|| {
                    format!(
                        "record_settlement '{receipt_id}': settled_total i64 overflow on '{oid}'"
                    )
                })?;

                let (next_remaining, next_status) = match ob.remaining {
                    LedgerQuantityState::Known {
                        amount: rem,
                        scale: rem_scale,
                    } => {
                        let next_rem = rem.checked_sub(*amount).ok_or_else(|| {
                            format!(
                                "record_settlement '{receipt_id}': i64 underflow on obligation '{oid}'"
                            )
                        })?;
                        if next_rem < 0 {
                            return Err(format!(
                                "record_settlement '{receipt_id}': settlement amount ({amount}) exceeds obligation '{oid}' remaining ({rem})"
                            ));
                        }
                        let status = if next_rem == 0 || *mark_fulfilled {
                            LedgerObligationStatus::Fulfilled
                        } else {
                            LedgerObligationStatus::PartiallySettled
                        };
                        (
                            LedgerQuantityState::Known {
                                amount: if status == LedgerObligationStatus::Fulfilled {
                                    0
                                } else {
                                    next_rem
                                },
                                scale: rem_scale,
                            },
                            status,
                        )
                    }
                    LedgerQuantityState::Unknown => {
                        let status = if *mark_fulfilled {
                            LedgerObligationStatus::Fulfilled
                        } else {
                            LedgerObligationStatus::PartiallySettled
                        };
                        (LedgerQuantityState::Unknown, status)
                    }
                };

                // Validate optional resource deduction atomically BEFORE mutating either record.
                let resource_deduction: Option<(usize, LedgerQuantityState)> =
                    if let Some(raw_rid) = resource_id.as_deref() {
                        let rid = raw_rid.trim();
                        if rid.is_empty() {
                            None
                        } else {
                            let Some(&res_idx) = resource_index.get(rid) else {
                                return Err(format!(
                                    "record_settlement '{receipt_id}': resource '{rid}' not found"
                                ));
                            };
                            let res = &resources[res_idx];
                            if matches!(res.owner, LedgerOwner::CardMvu { .. }) {
                                return Err(format!(
                                    "record_settlement '{receipt_id}': cannot debit CardMvu-owned resource '{rid}'"
                                ));
                            }
                            if !res.unit.eq_ignore_ascii_case(&ob.unit) {
                                return Err(format!(
                                    "record_settlement '{receipt_id}': resource '{rid}' unit '{}' does not match obligation '{oid}' unit '{}'",
                                    res.unit, ob.unit
                                ));
                            }
                            if res.scale != ob.scale {
                                return Err(format!(
                                    "record_settlement '{receipt_id}': resource '{rid}' scale {} does not match obligation '{oid}' scale {}",
                                    res.scale, ob.scale
                                ));
                            }
                            match res.balance {
                                LedgerQuantityState::Unknown => {
                                    return Err(format!(
                                        "record_settlement '{receipt_id}': resource '{rid}' balance is unknown and cannot be debited"
                                    ));
                                }
                                LedgerQuantityState::Known {
                                    amount: bal,
                                    scale: bal_scale,
                                } => {
                                    let next_bal = bal.checked_sub(*amount).ok_or_else(|| {
                                        format!(
                                            "record_settlement '{receipt_id}': resource '{rid}' balance i64 underflow"
                                        )
                                    })?;
                                    if next_bal < 0 {
                                        return Err(format!(
                                            "record_settlement '{receipt_id}': overdraft rejected for resource '{rid}' (need {amount}, have {bal})"
                                        ));
                                    }
                                    Some((
                                        res_idx,
                                        LedgerQuantityState::Known {
                                            amount: next_bal,
                                            scale: bal_scale,
                                        },
                                    ))
                                }
                            }
                        }
                    } else {
                        None
                    };

                // Commit both validated updates atomically.
                if let Some((res_idx, next_balance)) = resource_deduction {
                    resources[res_idx].balance = next_balance;
                    resources[res_idx].updated_at_node_id = Some(node_id.clone());
                }
                let ob_mut = &mut obligations[ob_idx];
                ob_mut.remaining = next_remaining;
                ob_mut.settled_total = next_settled_total;
                ob_mut.status = next_status;
                ob_mut.updated_at_node_id = Some(node_id);

                applied_receipt_ids.push(receipt_id.to_string());
            }
            LedgerOp::ExtendDue {
                obligation_id,
                new_due_hint,
            } => {
                let oid = obligation_id.trim();
                let hint = new_due_hint.trim();
                if hint.is_empty() {
                    return Err(format!(
                        "extend_due '{receipt_id}': new_due_hint cannot be empty"
                    ));
                }
                let Some(&ob_idx) = obligation_index.get(oid) else {
                    return Err(format!(
                        "extend_due '{receipt_id}': obligation '{oid}' not found"
                    ));
                };
                let ob = &mut obligations[ob_idx];
                if ob.status.is_closed() {
                    return Err(format!(
                        "extend_due '{receipt_id}': cannot extend closed obligation '{oid}'"
                    ));
                }
                ob.due_hint = Some(hint.to_string());
                ob.updated_at_node_id = Some(node_id);
                applied_receipt_ids.push(receipt_id.to_string());
            }
            LedgerOp::TransitionObligation {
                obligation_id,
                next_status,
            } => {
                let oid = obligation_id.trim();
                let Some(&ob_idx) = obligation_index.get(oid) else {
                    return Err(format!(
                        "transition_obligation '{receipt_id}': obligation '{oid}' not found"
                    ));
                };
                let ob = &mut obligations[ob_idx];
                ob.status = *next_status;
                if *next_status == LedgerObligationStatus::Fulfilled {
                    if let LedgerQuantityState::Known { scale, .. } = ob.remaining {
                        ob.remaining = LedgerQuantityState::Known { amount: 0, scale };
                    }
                }
                ob.updated_at_node_id = Some(node_id);
                applied_receipt_ids.push(receipt_id.to_string());
            }
        }
    }

    Ok(TheaterResourceLedgerState {
        resources,
        obligations,
        applied_receipt_ids,
        reversed_receipt_ids,
    })
}

/// Deterministically replay the branch-scoped resource & obligation ledger for `ancestor_node_ids`.
pub fn replay_resource_ledger_for_path(
    journal: &TheaterResourceLedgerJournal,
    ancestor_node_ids: &[String],
) -> Result<TheaterResourceLedgerState, String> {
    replay_entries_for_path(journal.entries.iter(), ancestor_node_ids)
}

/// Idempotently and atomically validate & append a single `LedgerEntry` to `journal`.
///
/// - If `entry.receipt_id` already exists on `ancestor_node_ids`, returns
///   `Ok((current_state, false))` without mutating `journal`.
/// - Otherwise validates full candidate replay on `ancestor_node_ids` and appends `entry`
///   to `journal` ONLY if replay succeeds.
pub fn validate_and_append_ledger_entry(
    journal: &mut TheaterResourceLedgerJournal,
    ancestor_node_ids: &[String],
    entry: LedgerEntry,
) -> Result<(TheaterResourceLedgerState, bool /* applied_new */), String> {
    let receipt_id = entry.receipt_id.trim();
    if receipt_id.is_empty() {
        return Err("ledger entry receipt_id cannot be empty".to_string());
    }
    let node_id = entry.node_id.trim();
    if node_id.is_empty() {
        return Err("ledger entry node_id cannot be empty".to_string());
    }

    let ancestor_set = build_ancestor_set(ancestor_node_ids);
    if !ancestor_set.contains(node_id) {
        return Err(format!(
            "ledger entry node_id '{node_id}' is not on the active ancestor path"
        ));
    }

    // Idempotency check on active path (covers both applied and previously reversed receipts).
    let already_on_path = journal.entries.iter().any(|existing| {
        ancestor_set.contains(existing.node_id.trim())
            && existing.receipt_id.trim() == receipt_id
    });
    if already_on_path {
        let current_state = replay_resource_ledger_for_path(journal, ancestor_node_ids)?;
        return Ok((current_state, false));
    }

    // Validate candidate replay before mutating journal.
    let next_state = replay_entries_for_path(
        journal.entries.iter().chain(std::iter::once(&entry)),
        ancestor_node_ids,
    )?;

    if journal.schema_version == 0 {
        journal.schema_version = THEATER_RESOURCE_LEDGER_SCHEMA_VERSION;
    }
    journal.entries.push(entry);
    Ok((next_state, true))
}

/// Build the slim branch-scoped IPC summary payload (caps `recent_entries` to
/// `RESOURCE_LEDGER_MAX_RECENT_RECEIPTS_IPC`).
pub fn build_resource_ledger_summary(
    journal: &TheaterResourceLedgerJournal,
    ancestor_node_ids: &[String],
) -> TheaterResourceLedgerSummary {
    let ancestor_set = build_ancestor_set(ancestor_node_ids);
    let path_entries: Vec<&LedgerEntry> = journal
        .entries
        .iter()
        .filter(|e| ancestor_set.contains(e.node_id.trim()))
        .collect();
    let total_entry_count = path_entries.len();
    let recent_start = total_entry_count.saturating_sub(RESOURCE_LEDGER_MAX_RECENT_RECEIPTS_IPC);
    let recent_entries: Vec<LedgerEntry> = path_entries[recent_start..]
        .iter()
        .map(|e| (*e).clone())
        .collect();

    let state = replay_resource_ledger_for_path(journal, ancestor_node_ids).unwrap_or_default();
    let mut open_obligations = Vec::new();
    let mut closed_obligations = Vec::new();
    for ob in state.obligations {
        if ob.status.is_closed() {
            closed_obligations.push(ob);
        } else {
            open_obligations.push(ob);
        }
    }

    TheaterResourceLedgerSummary {
        schema_version: if journal.schema_version == 0 {
            THEATER_RESOURCE_LEDGER_SCHEMA_VERSION
        } else {
            journal.schema_version
        },
        resources: state.resources,
        open_obligations,
        closed_obligations,
        recent_entries,
        total_entry_count,
    }
}

// ---------------------------------------------------------------------------
// World Inference & Offstage Agenda Projections
// ---------------------------------------------------------------------------

/// Collects curated-rule IDs and offstage-agenda tags extinguished by closed obligations
/// (`Fulfilled | Waived | Cancelled`), excluding any rule/tag still guarded by an open
/// obligation on the same branch.
pub fn collect_extinguished_rule_and_agenda_ids(
    state: &TheaterResourceLedgerState,
) -> (Vec<String> /* rule_ids */, Vec<String> /* agenda_tags */) {
    let mut active_rules: HashSet<String> = HashSet::new();
    let mut active_tags: HashSet<String> = HashSet::new();

    for ob in &state.obligations {
        if !ob.status.is_closed() {
            for r in &ob.extinguishes_rule_ids {
                let key = r.trim().to_ascii_lowercase();
                if !key.is_empty() {
                    active_rules.insert(key);
                }
            }
            for t in &ob.extinguishes_agenda_tags {
                let key = t.trim().to_ascii_lowercase();
                if !key.is_empty() {
                    active_tags.insert(key);
                }
            }
        }
    }

    let mut rule_ids = Vec::new();
    let mut seen_rules: HashSet<String> = HashSet::new();
    let mut agenda_tags = Vec::new();
    let mut seen_tags: HashSet<String> = HashSet::new();

    for ob in &state.obligations {
        if !ob.status.is_closed() {
            continue;
        }
        for r in &ob.extinguishes_rule_ids {
            let trimmed = r.trim();
            let key = trimmed.to_ascii_lowercase();
            if trimmed.is_empty() || active_rules.contains(&key) {
                continue;
            }
            if seen_rules.insert(key) {
                rule_ids.push(trimmed.to_string());
            }
        }
        for t in &ob.extinguishes_agenda_tags {
            let trimmed = t.trim();
            let key = trimmed.to_ascii_lowercase();
            if trimmed.is_empty() || active_tags.contains(&key) {
                continue;
            }
            if seen_tags.insert(key) {
                agenda_tags.push(trimmed.to_string());
            }
        }
    }

    (rule_ids, agenda_tags)
}

/// Projects deterministic ledger state into `WorldPremiseRecord` shortage premises and
/// `resolved_commitment_keys` for `world_inference.rs`.
///
/// - Emits `WorldPremiseKind::ResourceShortage` ONLY for `Known` balances where
///   `balance <= shortage_threshold` OR (`balance == 0` while an `Open`/`PartiallySettled`
///   obligation shares the same unit). `Unknown` balances NEVER emit `ResourceShortage`.
/// - Emits `resolved_commitment_keys` for closed obligations so World Inference stops
///   nagging about settled commitments.
pub fn project_ledger_world_premises(
    state: &TheaterResourceLedgerState,
    current_node_id: &str,
) -> (
    Vec<WorldPremiseRecord>,
    Vec<String>, /* resolved_commitment_keys */
) {
    let source_revision = current_node_id.trim().to_string();
    let mut premises: Vec<WorldPremiseRecord> = Vec::new();

    for res in &state.resources {
        let LedgerQuantityState::Known { amount, .. } = res.balance else {
            continue;
        };

        let matching_open_obligations: Vec<&LedgerObligation> = state
            .obligations
            .iter()
            .filter(|ob| {
                matches!(
                    ob.status,
                    LedgerObligationStatus::Open | LedgerObligationStatus::PartiallySettled
                ) && ob.unit.trim().eq_ignore_ascii_case(res.unit.trim())
            })
            .collect();

        let hit_threshold = res
            .shortage_threshold
            .is_some_and(|threshold| amount <= threshold);
        let depleted_with_open_obligation = amount == 0 && !matching_open_obligations.is_empty();

        if !hit_threshold && !depleted_with_open_obligation {
            continue;
        }

        let mut entity_ids_raw = vec![res.id.clone(), res.label.clone(), res.unit.clone()];
        for ob in &matching_open_obligations {
            entity_ids_raw.push(ob.id.clone());
            entity_ids_raw.push(ob.creditor.clone());
            entity_ids_raw.push(ob.debtor.clone());
        }
        let entity_ids = dedup_trimmed_strings(&entity_ids_raw);

        let balance_text = res.balance.format_display(&res.unit);
        let text = if amount == 0 {
            format!("{}已耗尽（余额 {}）", res.label, balance_text)
        } else {
            format!("{}不足（余额 {}）", res.label, balance_text)
        };

        premises.push(WorldPremiseRecord {
            id: format!("ledger:shortage:{}", res.id),
            source_id: format!("ledger:resource:{}", res.id),
            source_revision: source_revision.clone(),
            subject_id: Some(format!("ledger_resource:{}", res.id)),
            kind: WorldPremiseKind::ResourceShortage,
            audience: WorldAudienceScope::Public,
            disclosed_to: Vec::new(),
            place: None,
            entity_ids,
            year: None,
            month: None,
            day: None,
            end_month: None,
            end_day: None,
            weekday: None,
            resolved: false,
            text,
        });
    }

    let mut resolved_commitment_keys: Vec<String> = Vec::new();
    let mut seen_keys: HashSet<String> = HashSet::new();
    for ob in &state.obligations {
        if !ob.status.is_closed() {
            continue;
        }
        for candidate in [ob.id.trim(), ob.title.trim()] {
            if candidate.is_empty() {
                continue;
            }
            let key = candidate.to_ascii_lowercase();
            if seen_keys.insert(key) {
                resolved_commitment_keys.push(candidate.to_string());
            }
        }
    }

    (premises, resolved_commitment_keys)
}

/// Builds a concise Chinese non-duplication instruction for the Memory Table sidecar
/// so Memory Tables never contradict authoritative Phase 5B balances or obligation states.
pub fn build_ledger_memory_table_non_duplication_note(
    state: &TheaterResourceLedgerState,
) -> Option<String> {
    if state.resources.is_empty() && state.obligations.is_empty() {
        return None;
    }

    let mut lines: Vec<String> = Vec::new();
    lines.push(
        "【确定性账本权威范围（请勿在记忆表格中重复编造或改写以下余额与契约状态）】".to_string(),
    );

    if !state.resources.is_empty() {
        let items: Vec<String> = state
            .resources
            .iter()
            .map(|r| format!("{}（{}）", r.label, r.balance.format_display(&r.unit)))
            .collect();
        lines.push(format!("- 已跟踪资源：{}", items.join("、")));
    }

    if !state.obligations.is_empty() {
        let items: Vec<String> = state
            .obligations
            .iter()
            .map(|ob| {
                let status_zh = obligation_status_label_zh(ob.status);
                if ob.status.is_closed() {
                    format!("{}（{}）", ob.title, status_zh)
                } else {
                    format!(
                        "{}（{}，余量 {}）",
                        ob.title,
                        status_zh,
                        ob.remaining.format_display(&ob.unit)
                    )
                }
            })
            .collect();
        lines.push(format!("- 已跟踪契约/债务：{}", items.join("、")));
    }

    lines.push(
        "- 记忆表格仅补充上述条目之外的剧情线索；若提及上述款项或契约，必须与权威状态一致，不得将「未知」改写为 0，也不得将已结清事项继续记为未结清。".to_string(),
    );

    Some(lines.join("\n"))
}

// ---------------------------------------------------------------------------
// Unit Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    fn mk_entry(receipt_id: &str, node_id: &str, op: LedgerOp) -> LedgerEntry {
        LedgerEntry {
            receipt_id: receipt_id.to_string(),
            node_id: node_id.to_string(),
            node_revision: 1,
            created_at: 1_700_000_000,
            op,
            note: String::new(),
        }
    }

    fn path(ids: &[&str]) -> Vec<String> {
        ids.iter().map(|s| (*s).to_string()).collect()
    }

    fn setup_zhenxin_weini_base_journal() -> TheaterResourceLedgerJournal {
        let mut journal = TheaterResourceLedgerJournal::default();
        let trunk = path(&["n0", "n1"]);

        // Starting cash: 13,500 G (TheaterManaged)
        let (_, applied_res) = validate_and_append_ledger_entry(
            &mut journal,
            &trunk,
            mk_entry(
                "rcpt-init-cash",
                "n0",
                LedgerOp::UpsertResource {
                    id: "player_gold".to_string(),
                    label: "手头资金".to_string(),
                    unit: "G".to_string(),
                    scale: 0,
                    owner: LedgerOwner::TheaterManaged,
                    balance: LedgerQuantityState::Known {
                        amount: 13_500,
                        scale: 0,
                    },
                    shortage_threshold: Some(1_000),
                },
            ),
        )
        .expect("init cash");
        assert!(applied_res);

        // Debt: 15,000 G owed to bank/creditor
        let (_, applied_ob) = validate_and_append_ledger_entry(
            &mut journal,
            &trunk,
            mk_entry(
                "rcpt-init-debt",
                "n1",
                LedgerOp::UpsertObligation {
                    id: "ob_tavern_debt".to_string(),
                    title: "酒馆债务".to_string(),
                    kind: LedgerObligationKind::Debt,
                    creditor: "银行代表".to_string(),
                    debtor: "玩家".to_string(),
                    unit: "G".to_string(),
                    scale: 0,
                    remaining: LedgerQuantityState::Known {
                        amount: 15_000,
                        scale: 0,
                    },
                    due_hint: Some("9月15日前".to_string()),
                    extinguishes_rule_ids: vec!["rule_debt_collection".to_string()],
                    extinguishes_agenda_tags: vec!["collect_tavern_debt".to_string()],
                    evidence_note: "开局契约".to_string(),
                },
            ),
        )
        .expect("init debt");
        assert!(applied_ob);

        journal
    }

    #[test]
    fn quantity_state_unknown_distinct_from_zero_and_formats_display() {
        let unknown = LedgerQuantityState::Unknown;
        let zero = LedgerQuantityState::Known {
            amount: 0,
            scale: 0,
        };
        assert_ne!(unknown, zero);
        assert!(!unknown.is_known());
        assert_eq!(unknown.known_amount(), None);
        assert_eq!(unknown.format_display("G"), "未知");

        assert!(zero.is_known());
        assert_eq!(zero.known_amount(), Some(0));
        assert_eq!(zero.format_display("G"), "0 G");

        let gold = LedgerQuantityState::Known {
            amount: 8_500,
            scale: 0,
        };
        assert_eq!(gold.format_display("G"), "8,500 G");
        assert_eq!(gold.format_display(""), "8,500");

        let decimal = LedgerQuantityState::Known {
            amount: 123_450,
            scale: 2,
        };
        assert_eq!(decimal.format_display("银币"), "1,234.50 银币");

        let tiny = LedgerQuantityState::Known {
            amount: 5,
            scale: 2,
        };
        assert_eq!(tiny.format_display("G"), "0.05 G");

        // Ensure i64::MIN never panics during display formatting.
        let min_val = LedgerQuantityState::Known {
            amount: i64::MIN,
            scale: 0,
        };
        assert!(min_val.format_display("G").starts_with('-'));
    }

    #[test]
    fn serde_json_contract_uses_camel_case_fields_and_snake_case_tags() {
        let op = LedgerOp::RecordSettlement {
            obligation_id: "ob_1".to_string(),
            resource_id: Some("player_gold".to_string()),
            amount: 5_000,
            mark_fulfilled: false,
        };
        let serialized = serde_json::to_value(&op).expect("serialize op");
        assert_eq!(serialized["op"], "record_settlement");
        assert_eq!(serialized["obligationId"], "ob_1");
        assert_eq!(serialized["resourceId"], "player_gold");
        assert_eq!(serialized["amount"], 5_000);
        assert_eq!(serialized["markFulfilled"], false);

        // Snake-case aliases also deserialize cleanly.
        let from_snake: LedgerOp = serde_json::from_value(serde_json::json!({
            "op": "record_settlement",
            "obligation_id": "ob_1",
            "resource_id": "player_gold",
            "amount": 5000,
            "mark_fulfilled": true
        }))
        .expect("deserialize snake_case alias");
        assert_eq!(
            from_snake,
            LedgerOp::RecordSettlement {
                obligation_id: "ob_1".to_string(),
                resource_id: Some("player_gold".to_string()),
                amount: 5_000,
                mark_fulfilled: true,
            }
        );

        let qty_unknown = serde_json::to_value(LedgerQuantityState::Unknown).unwrap();
        assert_eq!(qty_unknown, serde_json::json!({ "kind": "unknown" }));

        let owner_mvu = serde_json::to_value(LedgerOwner::CardMvu {
            path: "玩家.金钱".to_string(),
        })
        .unwrap();
        assert_eq!(
            owner_mvu,
            serde_json::json!({ "kind": "card_mvu", "path": "玩家.金钱" })
        );
    }

    #[test]
    fn five_zhenxin_weini_branches_isolated_and_deterministic() {
        let mut journal = setup_zhenxin_weini_base_journal();

        // Branch 1: 5,000 G partial pay
        let b1 = path(&["n0", "n1", "b1_pay_5k"]);
        let (s1, applied1) = validate_and_append_ledger_entry(
            &mut journal,
            &b1,
            mk_entry(
                "rcpt-b1-5k",
                "b1_pay_5k",
                LedgerOp::RecordSettlement {
                    obligation_id: "ob_tavern_debt".to_string(),
                    resource_id: Some("player_gold".to_string()),
                    amount: 5_000,
                    mark_fulfilled: false,
                },
            ),
        )
        .expect("b1 5k pay");
        assert!(applied1);
        assert_eq!(s1.resources[0].balance.known_amount(), Some(8_500));
        assert_eq!(s1.obligations[0].remaining.known_amount(), Some(10_000));
        assert_eq!(s1.obligations[0].settled_total, 5_000);
        assert_eq!(s1.obligations[0].status, LedgerObligationStatus::PartiallySettled);
        assert_eq!(collect_extinguished_rule_and_agenda_ids(&s1), (vec![], vec![]));

        // Branch 2: Extension without payment
        let b2 = path(&["n0", "n1", "b2_extend"]);
        let (s2, applied2) = validate_and_append_ledger_entry(
            &mut journal,
            &b2,
            mk_entry(
                "rcpt-b2-ext",
                "b2_extend",
                LedgerOp::ExtendDue {
                    obligation_id: "ob_tavern_debt".to_string(),
                    new_due_hint: "10月1日前".to_string(),
                },
            ),
        )
        .expect("b2 extend");
        assert!(applied2);
        assert_eq!(s2.resources[0].balance.known_amount(), Some(13_500));
        assert_eq!(s2.obligations[0].remaining.known_amount(), Some(15_000));
        assert_eq!(s2.obligations[0].due_hint.as_deref(), Some("10月1日前"));
        assert_eq!(s2.obligations[0].status, LedgerObligationStatus::Open);

        // Branch 3: 10,000 G partial pay
        let b3 = path(&["n0", "n1", "b3_pay_10k"]);
        let (s3, applied3) = validate_and_append_ledger_entry(
            &mut journal,
            &b3,
            mk_entry(
                "rcpt-b3-10k",
                "b3_pay_10k",
                LedgerOp::RecordSettlement {
                    obligation_id: "ob_tavern_debt".to_string(),
                    resource_id: Some("player_gold".to_string()),
                    amount: 10_000,
                    mark_fulfilled: false,
                },
            ),
        )
        .expect("b3 10k pay");
        assert!(applied3);
        assert_eq!(s3.resources[0].balance.known_amount(), Some(3_500));
        assert_eq!(s3.obligations[0].remaining.known_amount(), Some(5_000));
        assert_eq!(s3.obligations[0].status, LedgerObligationStatus::PartiallySettled);

        // Branch 4: 14,000 G overdraft rejected against 13,500 G cash!
        let b4 = path(&["n0", "n1", "b4_overdraft"]);
        let len_before = journal.entries.len();
        let err = validate_and_append_ledger_entry(
            &mut journal,
            &b4,
            mk_entry(
                "rcpt-b4-14k",
                "b4_overdraft",
                LedgerOp::RecordSettlement {
                    obligation_id: "ob_tavern_debt".to_string(),
                    resource_id: Some("player_gold".to_string()),
                    amount: 14_000,
                    mark_fulfilled: false,
                },
            ),
        )
        .expect_err("14,000 > 13,500 overdraft must fail");
        assert!(err.contains("overdraft"));
        assert_eq!(journal.entries.len(), len_before, "journal must remain unchanged on error");
        let s4 = replay_resource_ledger_for_path(&journal, &b4).expect("b4 unchanged");
        assert_eq!(s4.resources[0].balance.known_amount(), Some(13_500));
        assert_eq!(s4.obligations[0].remaining.known_amount(), Some(15_000));

        // Branch 5: Earn 1,500 G + full 15,000 G discharge -> extinguished rules & agendas!
        let b5 = path(&["n0", "n1", "b5_income", "b5_discharge"]);
        validate_and_append_ledger_entry(
            &mut journal,
            &b5,
            mk_entry(
                "rcpt-b5-income",
                "b5_income",
                LedgerOp::AdjustResource {
                    resource_id: "player_gold".to_string(),
                    delta: 1_500,
                },
            ),
        )
        .expect("b5 income");
        let (s5, applied5) = validate_and_append_ledger_entry(
            &mut journal,
            &b5,
            mk_entry(
                "rcpt-b5-discharge",
                "b5_discharge",
                LedgerOp::RecordSettlement {
                    obligation_id: "ob_tavern_debt".to_string(),
                    resource_id: Some("player_gold".to_string()),
                    amount: 15_000,
                    mark_fulfilled: false,
                },
            ),
        )
        .expect("b5 full discharge");
        assert!(applied5);
        assert_eq!(s5.resources[0].balance.known_amount(), Some(0));
        assert_eq!(s5.obligations[0].remaining.known_amount(), Some(0));
        assert_eq!(s5.obligations[0].status, LedgerObligationStatus::Fulfilled);

        let (ext_rules, ext_tags) = collect_extinguished_rule_and_agenda_ids(&s5);
        assert_eq!(ext_rules, vec!["rule_debt_collection".to_string()]);
        assert_eq!(ext_tags, vec!["collect_tavern_debt".to_string()]);

        // Re-verify Branch 1 is still completely isolated from Branches 2-5.
        let s1_again = replay_resource_ledger_for_path(&journal, &b1).expect("b1 isolated");
        assert_eq!(s1_again.resources[0].balance.known_amount(), Some(8_500));
        assert_eq!(s1_again.obligations[0].remaining.known_amount(), Some(10_000));
    }

    #[test]
    fn receipt_id_idempotency_does_not_double_apply() {
        let mut journal = setup_zhenxin_weini_base_journal();
        let p = path(&["n0", "n1", "n2"]);
        let entry = mk_entry(
            "rcpt-idemp-1",
            "n2",
            LedgerOp::RecordSettlement {
                obligation_id: "ob_tavern_debt".to_string(),
                resource_id: Some("player_gold".to_string()),
                amount: 5_000,
                mark_fulfilled: false,
            },
        );

        let (s1, applied1) =
            validate_and_append_ledger_entry(&mut journal, &p, entry.clone()).expect("first apply");
        assert!(applied1);
        let len_after_first = journal.entries.len();

        let (s2, applied2) =
            validate_and_append_ledger_entry(&mut journal, &p, entry).expect("idempotent retry");
        assert!(!applied2);
        assert_eq!(journal.entries.len(), len_after_first);
        assert_eq!(s1, s2);
        assert_eq!(s2.resources[0].balance.known_amount(), Some(8_500));
    }

    #[test]
    fn reverse_receipt_restores_balance_and_rejects_invalid_targets() {
        let mut journal = setup_zhenxin_weini_base_journal();
        let p = path(&["n0", "n1", "n2", "n3"]);

        validate_and_append_ledger_entry(
            &mut journal,
            &p,
            mk_entry(
                "rcpt-pay",
                "n2",
                LedgerOp::RecordSettlement {
                    obligation_id: "ob_tavern_debt".to_string(),
                    resource_id: Some("player_gold".to_string()),
                    amount: 5_000,
                    mark_fulfilled: false,
                },
            ),
        )
        .expect("pay");

        // Reversing a nonexistent target fails atomically.
        let err_missing = validate_and_append_ledger_entry(
            &mut journal,
            &p,
            mk_entry(
                "rcpt-rev-bad",
                "n3",
                LedgerOp::ReverseReceipt {
                    target_receipt_id: "rcpt-does-not-exist".to_string(),
                },
            ),
        )
        .expect_err("missing target must fail");
        assert!(err_missing.contains("not found"));

        // Valid reversal restores prior state cleanly.
        let (reverted, applied) = validate_and_append_ledger_entry(
            &mut journal,
            &p,
            mk_entry(
                "rcpt-rev-ok",
                "n3",
                LedgerOp::ReverseReceipt {
                    target_receipt_id: "rcpt-pay".to_string(),
                },
            ),
        )
        .expect("reverse pay");
        assert!(applied);
        assert_eq!(reverted.resources[0].balance.known_amount(), Some(13_500));
        assert_eq!(reverted.obligations[0].remaining.known_amount(), Some(15_000));
        assert_eq!(reverted.obligations[0].settled_total, 0);
        assert_eq!(reverted.obligations[0].status, LedgerObligationStatus::Open);
        assert_eq!(reverted.reversed_receipt_ids, vec!["rcpt-pay".to_string()]);

        // Double-reversing the same target fails.
        let err_double = validate_and_append_ledger_entry(
            &mut journal,
            &p,
            mk_entry(
                "rcpt-rev-twice",
                "n3",
                LedgerOp::ReverseReceipt {
                    target_receipt_id: "rcpt-pay".to_string(),
                },
            ),
        )
        .expect_err("double reversal must fail");
        assert!(err_double.contains("already reversed"));
    }

    #[test]
    fn card_mvu_single_writer_guard_blocks_direct_mutations_and_allows_observe() {
        let mut journal = setup_zhenxin_weini_base_journal();
        let p = path(&["n0", "n1", "n2"]);

        validate_and_append_ledger_entry(
            &mut journal,
            &p,
            mk_entry(
                "rcpt-mvu-init",
                "n1",
                LedgerOp::UpsertResource {
                    id: "mvu_wallet".to_string(),
                    label: "MVU金币".to_string(),
                    unit: "G".to_string(),
                    scale: 0,
                    owner: LedgerOwner::CardMvu {
                        path: "玩家.金币".to_string(),
                    },
                    balance: LedgerQuantityState::Known {
                        amount: 20_000,
                        scale: 0,
                    },
                    shortage_threshold: None,
                },
            ),
        )
        .expect("mvu init");

        // Direct AdjustResource rejected.
        let err_adj = validate_and_append_ledger_entry(
            &mut journal,
            &p,
            mk_entry(
                "rcpt-mvu-adj",
                "n2",
                LedgerOp::AdjustResource {
                    resource_id: "mvu_wallet".to_string(),
                    delta: -500,
                },
            ),
        )
        .expect_err("CardMvu direct adjust must be rejected");
        assert!(err_adj.contains("CardMvu"));

        // Direct debit during RecordSettlement rejected.
        let err_debit = validate_and_append_ledger_entry(
            &mut journal,
            &p,
            mk_entry(
                "rcpt-mvu-debit",
                "n2",
                LedgerOp::RecordSettlement {
                    obligation_id: "ob_tavern_debt".to_string(),
                    resource_id: Some("mvu_wallet".to_string()),
                    amount: 5_000,
                    mark_fulfilled: false,
                },
            ),
        )
        .expect_err("CardMvu debit must be rejected");
        assert!(err_debit.contains("CardMvu"));

        // Read-only ObserveMvuBalance succeeds.
        let (state, applied) = validate_and_append_ledger_entry(
            &mut journal,
            &p,
            mk_entry(
                "rcpt-mvu-obs",
                "n2",
                LedgerOp::ObserveMvuBalance {
                    resource_id: "mvu_wallet".to_string(),
                    amount: 15_000,
                },
            ),
        )
        .expect("observe mvu balance");
        assert!(applied);
        let mvu = state
            .resources
            .iter()
            .find(|r| r.id == "mvu_wallet")
            .unwrap();
        assert_eq!(mvu.balance.known_amount(), Some(15_000));

        // ObserveMvuBalance on TheaterManaged account rejected.
        validate_and_append_ledger_entry(
            &mut journal,
            &p,
            mk_entry(
                "rcpt-mvu-obs-wrong-owner",
                "n2",
                LedgerOp::ObserveMvuBalance {
                    resource_id: "player_gold".to_string(),
                    amount: 999,
                },
            ),
        )
        .expect_err("observe_mvu_balance on TheaterManaged must fail");
    }

    #[test]
    fn checked_i64_overflow_and_unknown_balance_guards() {
        let mut journal = TheaterResourceLedgerJournal::default();
        let p = path(&["n0", "n1"]);

        // Unknown resource cannot be adjusted.
        validate_and_append_ledger_entry(
            &mut journal,
            &p,
            mk_entry(
                "rcpt-unk-res",
                "n0",
                LedgerOp::UpsertResource {
                    id: "mystery_funds".to_string(),
                    label: "暗账资金".to_string(),
                    unit: "G".to_string(),
                    scale: 0,
                    owner: LedgerOwner::TheaterManaged,
                    balance: LedgerQuantityState::Unknown,
                    shortage_threshold: Some(1_000),
                },
            ),
        )
        .expect("upsert unknown");

        let err_unk = validate_and_append_ledger_entry(
            &mut journal,
            &p,
            mk_entry(
                "rcpt-adj-unk",
                "n1",
                LedgerOp::AdjustResource {
                    resource_id: "mystery_funds".to_string(),
                    delta: 100,
                },
            ),
        )
        .expect_err("cannot adjust unknown balance");
        assert!(err_unk.contains("unknown"));

        // Overflow rejected cleanly.
        validate_and_append_ledger_entry(
            &mut journal,
            &p,
            mk_entry(
                "rcpt-max-res",
                "n0",
                LedgerOp::UpsertResource {
                    id: "huge_vault".to_string(),
                    label: "国库".to_string(),
                    unit: "G".to_string(),
                    scale: 0,
                    owner: LedgerOwner::TheaterManaged,
                    balance: LedgerQuantityState::Known {
                        amount: i64::MAX,
                        scale: 0,
                    },
                    shortage_threshold: None,
                },
            ),
        )
        .expect("upsert max");

        let err_ovf = validate_and_append_ledger_entry(
            &mut journal,
            &p,
            mk_entry(
                "rcpt-ovf",
                "n1",
                LedgerOp::AdjustResource {
                    resource_id: "huge_vault".to_string(),
                    delta: 1,
                },
            ),
        )
        .expect_err("i64 overflow must fail");
        assert!(err_ovf.contains("overflow"));
    }

    #[test]
    fn resource_shortage_and_extinguished_rule_projection() {
        let mut journal = TheaterResourceLedgerJournal::default();
        let p = path(&["n0", "n1", "n2"]);

        // 1. Unknown resource with threshold must NEVER emit ResourceShortage.
        validate_and_append_ledger_entry(
            &mut journal,
            &p,
            mk_entry(
                "rcpt-unk",
                "n0",
                LedgerOp::UpsertResource {
                    id: "unknown_cash".to_string(),
                    label: "未清点现金".to_string(),
                    unit: "G".to_string(),
                    scale: 0,
                    owner: LedgerOwner::TheaterManaged,
                    balance: LedgerQuantityState::Unknown,
                    shortage_threshold: Some(500),
                },
            ),
        )
        .expect("unk");

        // 2. Zero-balance resource (no threshold) + open same-unit obligation -> emits ResourceShortage.
        validate_and_append_ledger_entry(
            &mut journal,
            &p,
            mk_entry(
                "rcpt-zero-res",
                "n0",
                LedgerOp::UpsertResource {
                    id: "grain_stock".to_string(),
                    label: "麦芽库存".to_string(),
                    unit: "袋".to_string(),
                    scale: 0,
                    owner: LedgerOwner::TheaterManaged,
                    balance: LedgerQuantityState::Known {
                        amount: 0,
                        scale: 0,
                    },
                    shortage_threshold: None,
                },
            ),
        )
        .expect("zero res");

        let (state_open, _) = validate_and_append_ledger_entry(
            &mut journal,
            &p,
            mk_entry(
                "rcpt-ob-supply",
                "n1",
                LedgerOp::UpsertObligation {
                    id: "ob_grain".to_string(),
                    title: "麦芽供货契约".to_string(),
                    kind: LedgerObligationKind::SupplyContract,
                    creditor: "酒厂主".to_string(),
                    debtor: "玩家".to_string(),
                    unit: "袋".to_string(),
                    scale: 0,
                    remaining: LedgerQuantityState::Known {
                        amount: 10,
                        scale: 0,
                    },
                    due_hint: Some("周五前".to_string()),
                    extinguishes_rule_ids: vec!["rule_grain_shortage".to_string()],
                    extinguishes_agenda_tags: vec!["demand_grain".to_string()],
                    evidence_note: String::new(),
                },
            ),
        )
        .expect("supply ob");

        let (premises_open, resolved_open) = project_ledger_world_premises(&state_open, "n1");
        assert_eq!(premises_open.len(), 1);
        assert_eq!(premises_open[0].kind, WorldPremiseKind::ResourceShortage);
        assert_eq!(premises_open[0].id, "ledger:shortage:grain_stock");
        assert!(premises_open[0].text.contains("麦芽库存已耗尽"));
        assert!(resolved_open.is_empty());

        // 3. Close obligation via TransitionObligation -> shortage stops (no threshold) & keys emitted!
        let (state_closed, _) = validate_and_append_ledger_entry(
            &mut journal,
            &p,
            mk_entry(
                "rcpt-close",
                "n2",
                LedgerOp::TransitionObligation {
                    obligation_id: "ob_grain".to_string(),
                    next_status: LedgerObligationStatus::Fulfilled,
                },
            ),
        )
        .expect("close ob");

        assert_eq!(state_closed.obligations[0].remaining.known_amount(), Some(0));
        let (premises_closed, resolved_closed) =
            project_ledger_world_premises(&state_closed, "n2");
        assert!(premises_closed.is_empty());
        assert_eq!(
            resolved_closed,
            vec!["ob_grain".to_string(), "麦芽供货契约".to_string()]
        );
        let (ext_rules, ext_tags) = collect_extinguished_rule_and_agenda_ids(&state_closed);
        assert_eq!(ext_rules, vec!["rule_grain_shortage".to_string()]);
        assert_eq!(ext_tags, vec!["demand_grain".to_string()]);
    }

    #[test]
    fn summary_caps_recent_entries_and_builds_memory_table_note() {
        let empty = TheaterResourceLedgerState::default();
        assert!(build_ledger_memory_table_non_duplication_note(&empty).is_none());

        let mut journal = setup_zhenxin_weini_base_journal();
        let p = path(&["n0", "n1", "n2"]);
        for i in 0..16 {
            validate_and_append_ledger_entry(
                &mut journal,
                &p,
                mk_entry(
                    &format!("rcpt-adj-{i}"),
                    "n2",
                    LedgerOp::AdjustResource {
                        resource_id: "player_gold".to_string(),
                        delta: 10,
                    },
                ),
            )
            .expect("adj");
        }

        let summary = build_resource_ledger_summary(&journal, &p);
        assert_eq!(summary.schema_version, THEATER_RESOURCE_LEDGER_SCHEMA_VERSION);
        assert_eq!(summary.total_entry_count, 18);
        assert_eq!(
            summary.recent_entries.len(),
            RESOURCE_LEDGER_MAX_RECENT_RECEIPTS_IPC
        );
        assert_eq!(summary.open_obligations.len(), 1);
        assert!(summary.closed_obligations.is_empty());

        let state = replay_resource_ledger_for_path(&journal, &p).expect("replay");
        let note = build_ledger_memory_table_non_duplication_note(&state).expect("note");
        assert!(note.contains("手头资金"));
        assert!(note.contains("酒馆债务"));
        assert!(note.contains("不得将「未知」改写为 0"));
    }
}
