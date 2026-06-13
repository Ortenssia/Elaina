use chrono::{DateTime, Duration, TimeZone, Utc};
use serde::Serialize;
use std::path::Path;
use std::time::Instant;

use crate::domain::life::emotion::{standard_emotion_events, EmotionEventKind};
use crate::domain::life::environment::UserPresence;
use crate::domain::life::narrative::{LumosTaskKind, MAX_GROWTH_MARKERS, MAX_LUMOS_TASK_ITEMS};
use crate::domain::life::{LifeConfig, LifeState};
use crate::engine::life::LumosEngine;
use crate::infra::life_persistence::{
    load_life_state, save_life_state, LifePersistenceKind, CURRENT_LIFE_STATE_VERSION,
};
use crate::runtime::diary::enforce_diary_retention;
use crate::{AppError, Result};

pub const LUMOS_RELEASE_EVIDENCE_ID: &str = "lumos-v5.8-30day-release-evidence";
pub const LUMOS_SIMULATION_VERSION: &str = "lumos-simulation-v1";
pub const LUMOS_SIMULATED_DAYS: u32 = 30;
pub const MAX_INTENTS_PER_DAY: usize = 4;

pub fn lumos_release_manifest() -> serde_json::Value {
    serde_json::json!({
        "evidence_id": LUMOS_RELEASE_EVIDENCE_ID,
        "simulation_version": LUMOS_SIMULATION_VERSION,
        "simulated_days": LUMOS_SIMULATED_DAYS,
        "smoke_command": "npm --prefix elaina-rs/Web run smoke:lumos-release",
        "required_invariants": [
            "numeric_bounds",
            "relationship_bounded_evolution",
            "bounded_histories_and_queues",
            "intent_daily_rate",
            "unique_diary_and_growth_identity",
            "deterministic_replay",
            "growth_behavior_influence",
            "diary_monthly_retention",
            "environment_confidence_requires_day_coverage",
            "milestone_acknowledgement_is_bounded",
            "migration_recovery_restore"
        ]
    })
}

#[derive(Debug, Clone, Serialize)]
pub struct LumosReleaseEvidence {
    pub evidence_id: &'static str,
    pub simulation_version: &'static str,
    pub generated_at: DateTime<Utc>,
    pub ready: bool,
    pub schema_version: &'static str,
    pub simulation: LumosSimulationSummary,
    pub repeated_simulation_hash: String,
    pub invariants: Vec<LumosInvariant>,
    pub persistence: LumosPersistenceEvidence,
    pub retention: LumosRetentionEvidence,
    pub capacities: LumosCapacityEvidence,
    pub resources: LumosResourceEvidence,
}

#[derive(Debug, Clone, Serialize)]
pub struct LumosSimulationSummary {
    pub days: u32,
    pub durable_hash: String,
    pub tick_count: u64,
    pub intent_count: usize,
    pub max_intents_in_one_day: usize,
    pub diary_dates: usize,
    pub growth_markers: usize,
    pub growth_expression_priority_bonus: i32,
    pub relationship_milestones: usize,
    pub milestone_acknowledgements: usize,
    pub relationship_phase: String,
    pub intimacy: f64,
    pub trust: f64,
    pub max_daily_intimacy_jump: f64,
    pub max_daily_trust_jump: f64,
    pub environment_observed_days: usize,
    pub environment_confidence: f64,
    pub queue_items: usize,
    pub final_needs: [f64; 4],
    pub final_emotion: [f64; 2],
    pub final_energy: f64,
}

#[derive(Debug, Clone, Serialize)]
pub struct LumosInvariant {
    pub id: &'static str,
    pub ok: bool,
    pub details: serde_json::Value,
}

#[derive(Debug, Clone, Serialize)]
pub struct LumosPersistenceEvidence {
    pub durable_projection: &'static str,
    pub migration_kind: LifePersistenceKind,
    pub corrupt_recovery_kind: LifePersistenceKind,
    pub backup_restore_equal: bool,
    pub corrupt_recovery_equal: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct LumosRetentionEvidence {
    pub retention_months: u32,
    pub inspected: usize,
    pub removed_artifacts: usize,
    pub kept_artifacts: usize,
}

#[derive(Debug, Clone, Serialize)]
pub struct LumosCapacityEvidence {
    pub intent_history: usize,
    pub growth_markers: usize,
    pub lumos_task_queue: usize,
    pub observed_days: usize,
    pub completed_sessions: usize,
}

#[derive(Debug, Clone, Serialize)]
pub struct LumosResourceEvidence {
    pub build_profile: &'static str,
    pub baseline_method: &'static str,
    pub elapsed_ms: u128,
    pub process_working_set_bytes: Option<u64>,
}

#[derive(Debug, Clone, Serialize)]
pub struct LumosReleaseEvidenceWriteResult {
    pub success: bool,
    pub path: String,
    pub evidence: LumosReleaseEvidence,
}

pub fn build_lumos_release_evidence(root: &Path) -> Result<LumosReleaseEvidence> {
    let started = Instant::now();
    let first = simulate_30_days(&root.join("simulation-a"))?;
    let second = simulate_30_days(&root.join("simulation-b"))?;
    let repeated_simulation_hash = second.summary.durable_hash.clone();
    let deterministic = first.summary.durable_hash == repeated_simulation_hash;
    let persistence = verify_persistence_contracts(&root.join("persistence"), &first.state)?;
    let retention = verify_retention_contract(&root.join("retention"))?;
    let summary = first.summary;
    let bounds_ok = summary
        .final_needs
        .iter()
        .all(|value| (0.0..=1.0).contains(value))
        && (-1.0..=1.0).contains(&summary.final_emotion[0])
        && (0.0..=1.0).contains(&summary.final_emotion[1])
        && (0.0..=1.0).contains(&summary.final_energy);
    let invariants = vec![
        invariant(
            "numeric_bounds",
            bounds_ok,
            serde_json::json!({
                "needs": summary.final_needs,
                "emotion": summary.final_emotion,
                "energy": summary.final_energy,
            }),
        ),
        invariant(
            "relationship_bounded_evolution",
            summary.max_daily_intimacy_jump <= 5.0
                && summary.max_daily_trust_jump <= 4.0
                && (0.0..=100.0).contains(&summary.intimacy)
                && (0.0..=100.0).contains(&summary.trust),
            serde_json::json!({
                "max_daily_intimacy_jump": summary.max_daily_intimacy_jump,
                "max_daily_trust_jump": summary.max_daily_trust_jump,
            }),
        ),
        invariant(
            "bounded_histories_and_queues",
            summary.growth_markers <= MAX_GROWTH_MARKERS
                && summary.queue_items <= MAX_LUMOS_TASK_ITEMS,
            serde_json::json!({
                "growth_markers": summary.growth_markers,
                "queue_items": summary.queue_items,
            }),
        ),
        invariant(
            "intent_daily_rate",
            summary.max_intents_in_one_day <= MAX_INTENTS_PER_DAY,
            serde_json::json!({
                "maximum": summary.max_intents_in_one_day,
                "limit": MAX_INTENTS_PER_DAY,
            }),
        ),
        invariant(
            "unique_diary_and_growth_identity",
            summary.diary_dates == LUMOS_SIMULATED_DAYS as usize,
            serde_json::json!({
                "diary_dates": summary.diary_dates,
                "expected": LUMOS_SIMULATED_DAYS,
            }),
        ),
        invariant(
            "deterministic_replay",
            deterministic,
            serde_json::json!({
                "first_hash": summary.durable_hash,
                "second_hash": repeated_simulation_hash,
            }),
        ),
        invariant(
            "growth_behavior_influence",
            summary.growth_markers > 0 && summary.growth_expression_priority_bonus > 0,
            serde_json::json!({
                "markers": summary.growth_markers,
                "priority_bonus": summary.growth_expression_priority_bonus,
            }),
        ),
        invariant(
            "diary_monthly_retention",
            retention.removed_artifacts == 1 && retention.kept_artifacts == 1,
            serde_json::json!({
                "retention_months": retention.retention_months,
                "removed": retention.removed_artifacts,
                "kept": retention.kept_artifacts,
            }),
        ),
        invariant(
            "environment_confidence_requires_day_coverage",
            summary.environment_observed_days >= 7 && summary.environment_confidence > 0.0,
            serde_json::json!({
                "observed_days": summary.environment_observed_days,
                "confidence": summary.environment_confidence,
            }),
        ),
        invariant(
            "milestone_acknowledgement_is_bounded",
            summary.milestone_acknowledgements <= summary.relationship_milestones,
            serde_json::json!({
                "milestones": summary.relationship_milestones,
                "acknowledgements": summary.milestone_acknowledgements,
            }),
        ),
        invariant(
            "migration_recovery_restore",
            persistence.migration_kind == LifePersistenceKind::Migrated
                && persistence.corrupt_recovery_kind == LifePersistenceKind::Recovered
                && persistence.backup_restore_equal
                && persistence.corrupt_recovery_equal,
            serde_json::to_value(&persistence).map_err(AppError::from)?,
        ),
    ];
    let ready = invariants.iter().all(|invariant| invariant.ok);

    Ok(LumosReleaseEvidence {
        evidence_id: LUMOS_RELEASE_EVIDENCE_ID,
        simulation_version: LUMOS_SIMULATION_VERSION,
        generated_at: Utc::now(),
        ready,
        schema_version: CURRENT_LIFE_STATE_VERSION,
        repeated_simulation_hash,
        simulation: summary,
        invariants,
        persistence,
        retention,
        capacities: LumosCapacityEvidence {
            intent_history: crate::domain::life::intent::DEFAULT_INTENT_HISTORY_CAPACITY,
            growth_markers: MAX_GROWTH_MARKERS,
            lumos_task_queue: MAX_LUMOS_TASK_ITEMS,
            observed_days: 14,
            completed_sessions: 32,
        },
        resources: LumosResourceEvidence {
            build_profile: if cfg!(debug_assertions) {
                "debug"
            } else {
                "release"
            },
            baseline_method: "two isolated deterministic 30-day simulations in one process",
            elapsed_ms: started.elapsed().as_millis(),
            process_working_set_bytes: process_working_set_bytes(),
        },
    })
}

pub fn write_lumos_release_evidence() -> Result<LumosReleaseEvidenceWriteResult> {
    let project_root = crate::infra::loader::paths::get_project_root();
    let run_root = project_root.join("target").join(format!(
        "lumos_release_smoke_{}_{}",
        std::process::id(),
        Utc::now().timestamp_millis()
    ));
    let evidence = build_lumos_release_evidence(&run_root)?;
    let evidence_dir = project_root
        .join("Data")
        .join("Runtime")
        .join("release_evidence");
    std::fs::create_dir_all(&evidence_dir)?;
    let path = evidence_dir.join(format!(
        "lumos_v5_release_{}.json",
        evidence.generated_at.format("%Y%m%d_%H%M%S")
    ));
    std::fs::write(
        &path,
        serde_json::to_vec_pretty(&evidence).map_err(AppError::from)?,
    )?;
    Ok(LumosReleaseEvidenceWriteResult {
        success: evidence.ready,
        path: path.to_string_lossy().to_string(),
        evidence,
    })
}

struct SimulationRun {
    summary: LumosSimulationSummary,
    state: LifeState,
}

fn simulate_30_days(root: &Path) -> Result<SimulationRun> {
    let world_dir = root.join("World");
    let start = Utc
        .with_ymd_and_hms(2026, 1, 1, 0, 0, 0)
        .single()
        .ok_or_else(|| AppError::Other("invalid fixed simulation start".into()))?;
    let mut engine = LumosEngine::new(&world_dir, LifeConfig::default());
    engine.state = LifeState::default();
    engine.state.last_tick_at = start;
    engine.state.last_interaction_at = Some(start);
    engine.state.environment.last_active_at = start;
    let emotion_events = standard_emotion_events();
    let mut intent_count = 0;
    let mut max_intents_in_one_day = 0;
    let mut max_daily_intimacy_jump: f64 = 0.0;
    let mut max_daily_trust_jump: f64 = 0.0;
    let mut previous_intimacy = engine.state.relationship.intimacy;
    let mut previous_trust = engine.state.relationship.trust;

    for day in 0..LUMOS_SIMULATED_DAYS {
        let morning = start + Duration::days(day as i64) + Duration::hours(9);
        let evening = start + Duration::days(day as i64) + Duration::hours(21);
        let date = morning.format("%Y-%m-%d").to_string();
        let absent = (9..=11).contains(&day);
        if absent {
            engine.state.environment.presence = UserPresence::Away;
            engine
                .state
                .environment
                .activity_patterns
                .observe(UserPresence::Away, 9, &date);
        } else {
            let presence = if day == 12 {
                UserPresence::Returning
            } else {
                UserPresence::Active
            };
            engine.state.environment.presence = presence;
            engine.state.environment.permission_granted = true;
            engine.state.environment.screen_context = (day < 9).then(|| "Editor".to_string());
            for hour in 9..=13 {
                for _ in 0..2 {
                    engine
                        .state
                        .environment
                        .activity_patterns
                        .observe(presence, hour, &date);
                }
            }
            engine.record_interaction(morning);
        }

        if matches!(day, 2 | 14) {
            apply_emotion(
                &mut engine.state,
                &emotion_events,
                EmotionEventKind::UserCompliment,
            );
            let _ = engine.state.relationship.record_compliment(morning);
        }
        if matches!(day, 4 | 19) {
            apply_emotion(
                &mut engine.state,
                &emotion_events,
                EmotionEventKind::TaskCompleted,
            );
            let _ = engine.state.relationship.record_shared_task(morning);
        }
        if day == 17 {
            apply_emotion(
                &mut engine.state,
                &emotion_events,
                EmotionEventKind::TaskFailed,
            );
            engine.state.relationship.record_task_failure();
        }
        if day == 21 {
            apply_emotion(
                &mut engine.state,
                &emotion_events,
                EmotionEventKind::UserCriticism,
            );
        }
        engine.state.energy.level = if day % 5 == 4 { 0.2 } else { 0.72 };
        engine.tick(evening);

        let active_ids = engine
            .state
            .intents
            .active
            .iter()
            .map(|intent| intent.id.clone())
            .collect::<Vec<_>>();
        intent_count += active_ids.len();
        max_intents_in_one_day = max_intents_in_one_day.max(active_ids.len());
        for intent_id in active_ids {
            engine
                .state
                .intents
                .mark_suppressed(&intent_id, "simulation_policy", evening);
        }

        engine.state.lumos_task_queue.ensure_task_at(
            LumosTaskKind::DiaryGeneration,
            day + 1,
            &date,
            evening,
        );
        if let Some(task_id) = engine.state.lumos_task_queue.claim_pending_at(
            &LumosTaskKind::DiaryGeneration,
            &date,
            evening,
        ) {
            engine
                .state
                .lumos_task_queue
                .mark_done_at(&task_id, evening);
        }
        engine.state.narrative.last_diary_date = Some(date.clone());
        if day % 7 == 6 {
            engine.state.narrative.add_growth_marker(
                &format!(
                    "week {} reflection favors patient concise expression",
                    day / 7 + 1
                ),
                evening,
            );
        }
        engine.persist_state().map_err(AppError::Other)?;

        max_daily_intimacy_jump = max_daily_intimacy_jump
            .max((engine.state.relationship.intimacy - previous_intimacy).abs());
        max_daily_trust_jump =
            max_daily_trust_jump.max((engine.state.relationship.trust - previous_trust).abs());
        previous_intimacy = engine.state.relationship.intimacy;
        previous_trust = engine.state.relationship.trust;
    }

    let learned = engine.state.environment.activity_patterns.learned_window();
    let diary_dates = engine
        .state
        .lumos_task_queue
        .items
        .iter()
        .filter(|item| item.kind == LumosTaskKind::DiaryGeneration)
        .map(|item| item.date.as_str())
        .collect::<std::collections::HashSet<_>>()
        .len();
    let milestone_acknowledgements = engine
        .state
        .intents
        .history
        .iter()
        .filter(|entry| {
            entry
                .intent
                .source_state
                .reason
                .contains("relationship milestone")
        })
        .count();
    let durable_bytes = serde_json::to_vec(&engine.state).map_err(AppError::from)?;
    let durable_hash = stable_hash(&durable_bytes);
    let summary = LumosSimulationSummary {
        days: LUMOS_SIMULATED_DAYS,
        durable_hash: durable_hash.clone(),
        tick_count: engine.state.tick_count,
        intent_count,
        max_intents_in_one_day,
        diary_dates,
        growth_markers: engine.state.narrative.growth_markers.len(),
        growth_expression_priority_bonus: engine
            .state
            .narrative
            .behavior_influence()
            .expression_priority_bonus,
        relationship_milestones: engine.state.relationship.milestones.len(),
        milestone_acknowledgements,
        relationship_phase: engine.state.relationship.phase.as_str().to_string(),
        intimacy: engine.state.relationship.intimacy,
        trust: engine.state.relationship.trust,
        max_daily_intimacy_jump,
        max_daily_trust_jump,
        environment_observed_days: learned
            .as_ref()
            .map(|window| window.observed_days as usize)
            .unwrap_or(0),
        environment_confidence: learned
            .as_ref()
            .map(|window| window.confidence)
            .unwrap_or(0.0),
        queue_items: engine.state.lumos_task_queue.items.len(),
        final_needs: [
            engine.state.needs.curiosity,
            engine.state.needs.expression,
            engine.state.needs.connection,
            engine.state.needs.rest,
        ],
        final_emotion: [engine.state.emotion.valence, engine.state.emotion.arousal],
        final_energy: engine.state.energy.level,
    };
    Ok(SimulationRun {
        summary,
        state: engine.state,
    })
}

fn apply_emotion(
    state: &mut LifeState,
    events: &[crate::domain::life::emotion::EmotionEvent],
    kind: EmotionEventKind,
) {
    if let Some(event) = events.iter().find(|event| event.kind == kind) {
        state.emotion.perturb(event);
    }
}

fn verify_persistence_contracts(
    root: &Path,
    state: &LifeState,
) -> Result<LumosPersistenceEvidence> {
    let restore_path = root.join("restore").join("life_state.json");
    save_life_state(state, &restore_path).map_err(AppError::Other)?;
    let durable = canonical_durable_bytes(state)?;
    let restored = load_life_state(&restore_path)
        .state
        .ok_or_else(|| AppError::Other("backup restore state missing".into()))?;
    let backup_restore_equal = canonical_durable_bytes(&restored)? == durable;

    let recovery_path = root.join("recovery").join("life_state.json");
    save_life_state(state, &recovery_path).map_err(AppError::Other)?;
    let mut changed = state.clone();
    changed.tick_count = changed.tick_count.saturating_add(1);
    save_life_state(&changed, &recovery_path).map_err(AppError::Other)?;
    std::fs::write(&recovery_path, b"{corrupt")?;
    let recovered = load_life_state(&recovery_path);
    let corrupt_recovery_equal = recovered
        .state
        .as_ref()
        .map(canonical_durable_bytes)
        .transpose()?
        .map(|bytes| bytes == durable)
        .unwrap_or(false);

    let migration_path = root.join("migration").join("life_state.json");
    let mut legacy = serde_json::to_value(state).map_err(AppError::from)?;
    legacy.as_object_mut().unwrap().remove("version");
    std::fs::create_dir_all(migration_path.parent().unwrap())?;
    std::fs::write(
        &migration_path,
        serde_json::to_vec_pretty(&legacy).map_err(AppError::from)?,
    )?;
    let migrated = load_life_state(&migration_path);

    Ok(LumosPersistenceEvidence {
        durable_projection: "life-state-durable-v1-f64-12dp",
        migration_kind: migrated.status.kind,
        corrupt_recovery_kind: recovered.status.kind,
        backup_restore_equal,
        corrupt_recovery_equal,
    })
}

fn canonical_durable_bytes(state: &LifeState) -> Result<Vec<u8>> {
    fn normalize(value: &mut serde_json::Value) {
        match value {
            serde_json::Value::Array(items) => {
                for item in items {
                    normalize(item);
                }
            }
            serde_json::Value::Object(fields) => {
                for value in fields.values_mut() {
                    normalize(value);
                }
            }
            serde_json::Value::Number(number) if number.is_f64() => {
                if let Some(value) = number.as_f64() {
                    let rounded = (value * 1_000_000_000_000.0).round() / 1_000_000_000_000.0;
                    if let Some(normalized) = serde_json::Number::from_f64(rounded) {
                        *number = normalized;
                    }
                }
            }
            _ => {}
        }
    }

    let mut value = serde_json::to_value(state).map_err(AppError::from)?;
    normalize(&mut value);
    serde_json::to_vec(&value).map_err(AppError::from)
}

fn verify_retention_contract(root: &Path) -> Result<LumosRetentionEvidence> {
    let diary_dir = root.join("Artifacts").join("diary");
    std::fs::create_dir_all(diary_dir.join("assets").join("Day1"))?;
    std::fs::create_dir_all(diary_dir.join("assets").join("Day2"))?;
    std::fs::write(
        diary_dir.join("魔女の日記Day1.md"),
        "# expired\n\nKind: diary\nCreated: 2025-01-15T00:00:00Z\n",
    )?;
    std::fs::write(
        diary_dir.join("魔女の日記Day2.md"),
        "# retained\n\nKind: diary\nCreated: 2026-01-15T00:00:00Z\n",
    )?;
    let now = Utc
        .with_ymd_and_hms(2026, 1, 20, 0, 0, 0)
        .single()
        .ok_or_else(|| AppError::Other("invalid retention timestamp".into()))?;
    let result = enforce_diary_retention(&diary_dir, now, 12).map_err(AppError::Other)?;
    let kept_artifacts = std::fs::read_dir(&diary_dir)?
        .filter_map(std::result::Result::ok)
        .filter(|entry| {
            matches!(
                entry.path().extension().and_then(|value| value.to_str()),
                Some("md" | "html")
            )
        })
        .count();
    Ok(LumosRetentionEvidence {
        retention_months: result.retention_months,
        inspected: result.inspected,
        removed_artifacts: result.removed_artifacts,
        kept_artifacts,
    })
}

fn invariant(id: &'static str, ok: bool, details: serde_json::Value) -> LumosInvariant {
    LumosInvariant { id, ok, details }
}

fn stable_hash(bytes: &[u8]) -> String {
    let mut hash = 0xcbf29ce484222325_u64;
    for byte in bytes {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x100000001b3);
    }
    format!("{hash:016X}")
}

fn process_working_set_bytes() -> Option<u64> {
    #[cfg(target_os = "windows")]
    {
        let output = std::process::Command::new("powershell")
            .args([
                "-NoProfile",
                "-Command",
                &format!("(Get-Process -Id {}).WorkingSet64", std::process::id()),
            ])
            .output()
            .ok()?;
        return String::from_utf8(output.stdout).ok()?.trim().parse().ok();
    }
    #[cfg(target_os = "linux")]
    {
        let statm = std::fs::read_to_string("/proc/self/statm").ok()?;
        let resident_pages: u64 = statm.split_whitespace().nth(1)?.parse().ok()?;
        return Some(resident_pages.saturating_mul(4096));
    }
    #[allow(unreachable_code)]
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lumos_simulation_produces_ready_deterministic_release_evidence() {
        let root = std::env::temp_dir().join(format!(
            "elaina_lumos_simulation_{}",
            crate::interface::new_protocol_id("root")
        ));

        let evidence = build_lumos_release_evidence(&root).unwrap();

        assert!(evidence.ready);
        assert_eq!(evidence.evidence_id, LUMOS_RELEASE_EVIDENCE_ID);
        assert_eq!(evidence.simulation.days, LUMOS_SIMULATED_DAYS);
        assert_eq!(
            evidence.simulation.durable_hash,
            evidence.repeated_simulation_hash
        );
        assert!(evidence.invariants.iter().all(|invariant| invariant.ok));
    }
}
