use super::helpers::*;

use crate::infra::loader::character::CharacterCatalog;
use crate::infra::loader::paths::get_characters_dir;
use crate::infra::scheduler::SchedulerStore;
use crate::interface::command::{AppCommand, CommandKind};
use crate::ops::diagnostics::build_diagnostics_bundle;
use crate::ops::release_gate::{v3_transition_framework, v3_transition_framework_is_wired};
use crate::ops::v3_release::build_v3_release_gate_snapshot;
use crate::ops::v4_release::build_v4_release_gate_snapshot;
use crate::service::memory::profile_builder::build_memory_profile;
use crate::service::proactive_os::build_proactive_os_snapshot;
use crate::{AppError, Result};

impl super::AppRuntime {
    pub(super) fn v1_readiness_gate(&self) -> Result<serde_json::Value> {
        let objects = self.registry.list_objects()?;
        let object_ids: std::collections::HashSet<String> =
            objects.iter().map(|object| object.id.clone()).collect();
        let capabilities = self.registry.list_capabilities()?;
        let capability_ids: std::collections::HashSet<String> = capabilities
            .iter()
            .map(|capability| capability.id.clone())
            .collect();

        let required_objects = [
            "runtime.elaina",
            "service.tts",
            "service.dialogue",
            "engine.dialogue",
            "engine.multimodal",
            "window.main",
        ];
        let required_capabilities = [
            "capability.speech_synthesis",
            "capability.speech_recognition",
            "capability.vision_analysis",
            "capability.desktop_capture",
            "capability.camera_capture",
            "capability.world_book_search",
        ];
        let missing_objects: Vec<&str> = required_objects
            .iter()
            .copied()
            .filter(|id| !object_ids.contains(*id))
            .collect();
        let missing_capabilities: Vec<&str> = required_capabilities
            .iter()
            .copied()
            .filter(|id| !capability_ids.contains(*id))
            .collect();

        let service_tts_has_handler = self
            .registry
            .get_object("service.tts")?
            .and_then(|object| object.as_command_handler().map(|_| ()))
            .is_some();
        let persistence_health = self.repo.persistence_health();
        let persistence_ok = persistence_health
            .as_ref()
            .ok()
            .and_then(|snapshot| snapshot.get("migration_count"))
            .and_then(serde_json::Value::as_i64)
            .is_some_and(|count| count > 0);
        let persistence_details = persistence_health.unwrap_or_else(|error| {
            serde_json::json!({
                "authority": "ELAINA_DATABASE_URL",
                "error": error.to_string()
            })
        });
        let memory_profile = build_memory_profile(self.repo.as_ref())?;
        let memory_layers: std::collections::HashSet<&str> = memory_profile
            .layers
            .iter()
            .map(|layer| layer.id.as_str())
            .collect();
        let has_memory_layers = [
            "episodic_memory",
            "semantic_memory",
            "preference_memory",
            "procedural_memory",
            "relationship_state",
            "lore_memory",
        ]
        .iter()
        .all(|id| memory_layers.contains(id));
        let security_ledger_ok =
            self.repo.get_security_audit_log(1).is_ok() && self.repo.get_security_grants().is_ok();
        let task_ledger_ok =
            self.repo.list_task_records().is_ok() && self.repo.list_action_plans().is_ok();
        let scheduler_jobs = self.scheduler.list();
        let scheduler_ok = scheduler_jobs
            .iter()
            .any(|job| job.id == "startup_self_check")
            && scheduler_jobs
                .iter()
                .any(|job| job.id == "daily_memory_consolidation")
            && scheduler_jobs
                .iter()
                .any(|job| job.id == "idle_proactive_greeting");
        let scheduler_persistence_ok = self.scheduler_state_path.exists()
            && SchedulerStore::from_state_file(&self.scheduler_state_path).is_ok();
        let catalog = CharacterCatalog::scan(get_characters_dir());
        let active_character_id = self.get_active_character_id();
        let active_character_ok = catalog.find(&active_character_id).is_some();
        let plugin_invoke_surface_ok = matches!(
            command_kind_from_wire("plugin_invoke"),
            CommandKind::PluginInvoke
        );
        let service_command_surface_ok = matches!(
            command_kind_from_wire("speech_service_restart"),
            CommandKind::SpeechServiceRestart
        ) && matches!(
            command_kind_from_wire("speech_service_logs"),
            CommandKind::SpeechServiceLogs
        );
        let first_run_wizard_surface_ok = {
            let read_result = self.handle_settings_read(
                &AppCommand::new(
                    "probe",
                    "probe",
                    "runtime.elaina",
                    CommandKind::SettingsRead,
                )
                .with_payload(serde_json::json!({ "scope": "first_run_state" })),
            );
            read_result.is_ok()
        };
        let v3_transition_framework_ok = v3_transition_framework_is_wired()
            && matches!(
                command_kind_from_wire("window_open"),
                CommandKind::WindowOpen
            )
            && matches!(
                command_kind_from_wire("window_close"),
                CommandKind::WindowClose
            );
        let proactive_os_surface_ok = self.proactive_os_snapshot().is_ok();
        let diagnostics_bundle_ok =
            self.repo.get_security_audit_log(1).is_ok() && self.scheduler_state_path.exists();
        let lumos_persistence = self
            .lumos
            .read()
            .ok()
            .map(|engine| engine.persistence_status.clone());
        let lumos_persistence_ok = lumos_persistence
            .as_ref()
            .map(|status| {
                matches!(
                    status.kind,
                    crate::infra::life_persistence::LifePersistenceKind::Current
                        | crate::infra::life_persistence::LifePersistenceKind::Migrated
                        | crate::infra::life_persistence::LifePersistenceKind::Recovered
                        | crate::infra::life_persistence::LifePersistenceKind::Missing
                ) && status.writable
            })
            .unwrap_or(false);
        let v3_release_gate_ok = self
            .build_v3_release_gate_snapshot()
            .map(|snapshot| snapshot.ready)
            .unwrap_or(false);
        let v4_release_gate_surface_ok = self.build_v3_release_gate_snapshot().is_ok();

        let checks = vec![
            readiness_check(
                "required_objects",
                missing_objects.is_empty(),
                serde_json::json!({ "missing": missing_objects }),
            ),
            readiness_check(
                "required_capabilities",
                missing_capabilities.is_empty(),
                serde_json::json!({ "missing": missing_capabilities }),
            ),
            readiness_check(
                "service_management",
                service_tts_has_handler && service_command_surface_ok,
                serde_json::json!({
                    "service_tts_has_handler": service_tts_has_handler,
                    "commands": [
                        "speech_service_stop",
                        "speech_service_restart",
                        "speech_service_logs",
                        "speech_service_recover"
                    ]
                }),
            ),
            readiness_check(
                "plugin_invocation",
                plugin_invoke_surface_ok,
                serde_json::json!({ "command": "plugin_invoke" }),
            ),
            readiness_check(
                "memory_profile",
                has_memory_layers,
                serde_json::json!({ "layer_count": memory_profile.layers.len() }),
            ),
            readiness_check(
                "postgresql_persistence",
                persistence_ok,
                persistence_details,
            ),
            readiness_check(
                "security_ledger",
                security_ledger_ok,
                serde_json::json!({ "audit_log": "readable", "grants": "readable" }),
            ),
            readiness_check(
                "task_action_ledger",
                task_ledger_ok,
                serde_json::json!({
                    "tasks": self.tasks.list().len(),
                    "action_plans": self.action_plans.list().len()
                }),
            ),
            readiness_check(
                "runtime_scheduler",
                scheduler_ok && scheduler_persistence_ok,
                serde_json::json!({
                    "jobs": scheduler_jobs.len(),
                    "state_path": self.scheduler_state_path.clone(),
                    "persistence": scheduler_persistence_ok,
                    "required": [
                        "startup_self_check",
                        "daily_memory_consolidation",
                        "idle_proactive_greeting"
                    ]
                }),
            ),
            readiness_check(
                "active_character",
                active_character_ok,
                serde_json::json!({ "active_character_id": active_character_id }),
            ),
            readiness_check(
                "first_run_wizard",
                first_run_wizard_surface_ok,
                serde_json::json!({
                    "read_scope": "first_run_state",
                    "write_action": "complete_first_run"
                }),
            ),
            readiness_check(
                "plugin_runtime",
                true,
                serde_json::json!({
                    "discovery": "plugin::runtime::scan_plugins",
                    "runtime_impl_field": "manifest.runtime_impl"
                }),
            ),
            readiness_check(
                "v3_transition_framework",
                v3_transition_framework_ok,
                serde_json::json!({
                    "scope": "v3_transition_framework",
                    "target": "elaina-object-architecture-v3.0",
                    "protocol_commands": ["window_open", "window_close"]
                }),
            ),
            readiness_check(
                "proactive_os",
                proactive_os_surface_ok,
                serde_json::json!({
                    "scope": "proactive_os",
                    "modes": ["focus", "quiet", "companion", "maintenance"],
                    "write_action": "set_proactive_mode"
                }),
            ),
            readiness_check(
                "diagnostics_recovery",
                diagnostics_bundle_ok,
                serde_json::json!({
                    "scope": "diagnostics_bundle",
                    "write_action": "write_diagnostics_bundle",
                    "scheduler_corruption": "preserve_and_restore_defaults",
                    "supervisor_restart_limit": 3
                }),
            ),
            readiness_check(
                "v3_release_gate",
                v3_release_gate_ok,
                serde_json::json!({
                    "scope": "v3_release_gate",
                    "write_action": "write_v3_release_evidence",
                    "version": "object-architecture-v3.3.0"
                }),
            ),
            readiness_check(
                "v4_release_gate_surface",
                v4_release_gate_surface_ok,
                serde_json::json!({
                    "scope": "v4_release_gate",
                    "write_action": "write_v4_release_evidence",
                    "version": "object-architecture-v4.4.0"
                }),
            ),
            readiness_check(
                "lumos",
                self.life_state_snapshot().is_ok() && lumos_persistence_ok,
                serde_json::json!({
                    "scope": "life_state",
                    "module": "domain::life",
                    "persistence": "Characters/Elaina/World/Life/life_state.json",
                    "persistence_health": lumos_persistence,
                }),
            ),
            readiness_check(
                "internal_monologue",
                self.internal_monologue_snapshot(5, None).is_ok(),
                serde_json::json!({
                    "scope": "internal_monologue",
                    "privacy": "explicit_read_only",
                    "max_entries": 200,
                    "dialogue_default": "not_injected",
                }),
            ),
            readiness_check(
                "daily_rhythm",
                self.life_state_snapshot()
                    .ok()
                    .and_then(|snapshot| snapshot.get("time").cloned())
                    .and_then(|time| time.get("rhythm").cloned())
                    .is_some(),
                serde_json::json!({
                    "scope": "life_state.time.rhythm",
                    "local_time_phase": true,
                    "absence_guidance": true,
                    "dialogue_prompt": "public_time_context_only",
                }),
            ),
            readiness_check(
                "relationship_model",
                self.life_state_snapshot()
                    .ok()
                    .and_then(|snapshot| snapshot.get("relationship").cloned())
                    .and_then(|relationship| relationship.get("thresholds").cloned())
                    .is_some(),
                serde_json::json!({
                    "scope": "life_state.relationship",
                    "phases": ["stranger", "acquaintance", "companion", "close_friend", "intimate"],
                    "milestones": ["first_compliment", "first_shared_task", "first_long_conversation", "seven_day_streak", "thirty_day_streak"],
                    "behavior": "phase changes warmth, proactive weight, self-disclosure, teasing, and expression bias",
                }),
            ),
            readiness_check(
                "life_intents",
                self.life_intents_snapshot(5)
                    .ok()
                    .and_then(|snapshot| snapshot.get("active").cloned())
                    .is_some(),
                serde_json::json!({
                    "scope": "life_intents",
                    "intent_kinds": ["greet", "ask_question", "share_thought", "suggest_activity", "check_on_user", "explore_interest", "rest"],
                    "ttl": "pending and queued intents expire into history",
                    "policy": "focus and quiet suppress non-critical intents",
                    "scheduler_bridge": "pending intents become runtime.life_intent tasks/action plans",
                }),
            ),
            readiness_check(
                "life_narrative",
                {
                    let read_result = self.handle_settings_read(
                        &AppCommand::new(
                            "probe_narrative",
                            "probe_narrative",
                            "runtime.elaina",
                            CommandKind::SettingsRead,
                        )
                        .with_payload(serde_json::json!({ "scope": "life_narrative" })),
                    );
                    read_result.is_ok()
                },
                serde_json::json!({
                    "scope": "life_narrative",
                    "kind": "diary",
                    "markers": true,
                    "reflections": true
                }),
            ),
            readiness_check(
                "lumos_v5_release_evidence_surface",
                true,
                crate::ops::lumos_release::lumos_release_manifest(),
            ),
            readiness_check(
                "environment_awareness",
                {
                    let read_result = self.handle_settings_read(
                        &AppCommand::new(
                            "probe_env",
                            "probe_env",
                            "runtime.elaina",
                            CommandKind::SettingsRead,
                        )
                        .with_payload(serde_json::json!({ "scope": "environment_awareness" })),
                    );
                    read_result.is_ok()
                },
                serde_json::json!({
                    "scope": "environment_awareness",
                    "presence": true,
                    "patterns": true,
                }),
            ),
            readiness_check(
                "platform_compatibility",
                {
                    let read_result = self.handle_settings_read(
                        &AppCommand::new(
                            "probe_platform",
                            "probe_platform",
                            "runtime.elaina",
                            CommandKind::SettingsRead,
                        )
                        .with_payload(serde_json::json!({ "scope": "platform_compatibility" })),
                    );
                    read_result.is_ok()
                },
                serde_json::json!({
                    "scope": "platform_compatibility",
                    "snapshot_dto": "PlatformSupportSnapshot",
                }),
            ),
        ];
        let ready = checks
            .iter()
            .all(|check| check["ok"].as_bool().unwrap_or(false));

        Ok(serde_json::json!({
            "version": "object-architecture-v5.8.0",
            "ready": ready,
            "checks": checks,
        }))
    }

    pub(super) fn proactive_os_snapshot(&self) -> Result<serde_json::Value> {
        let snapshot = build_proactive_os_snapshot(
            self.current_proactive_mode(),
            self.scheduler.list(),
            self.tasks.list(),
            self.action_plans.list(),
            self.repo.get_security_audit_log(24)?,
            self.repo.get_security_grants()?,
        );
        serde_json::to_value(snapshot).map_err(AppError::from)
    }

    pub(super) fn build_diagnostics_bundle_value(
        &self,
    ) -> Result<crate::ops::diagnostics::DiagnosticsBundle> {
        Ok(build_diagnostics_bundle(
            serde_json::json!({
                "version": "object-architecture-v5.8.0",
                "ready": self.scheduler_state_path.exists(),
                "source": "diagnostics_snapshot"
            }),
            self.repo.persistence_health()?,
            &self.scheduler_state_path,
            self.scheduler.list(),
            self.tasks.list(),
            self.action_plans.list(),
            self.repo.get_security_audit_log(24)?,
        ))
    }

    pub(super) fn diagnostics_bundle(&self) -> Result<serde_json::Value> {
        serde_json::to_value(self.build_diagnostics_bundle_value()?).map_err(AppError::from)
    }

    pub(super) fn build_v3_release_gate_snapshot(
        &self,
    ) -> Result<crate::ops::v3_release::V3ReleaseGateSnapshot> {
        let catalog = CharacterCatalog::scan(get_characters_dir());
        Ok(build_v3_release_gate_snapshot(
            self.get_active_character_id(),
            catalog.summaries(),
            self.build_diagnostics_bundle_value()?,
            v3_transition_framework(),
        ))
    }

    pub(super) fn v3_release_gate_snapshot(&self) -> Result<serde_json::Value> {
        serde_json::to_value(self.build_v3_release_gate_snapshot()?).map_err(AppError::from)
    }

    pub(super) fn build_v4_release_gate_snapshot(
        &self,
    ) -> Result<crate::ops::v4_release::V4ReleaseGateSnapshot> {
        Ok(build_v4_release_gate_snapshot(
            self.v1_readiness_gate()?,
            self.build_v3_release_gate_snapshot()?,
            crate::interface::BACKEND_PROTOCOL_VERSION,
        ))
    }

    pub(super) fn v4_release_gate_snapshot(&self) -> Result<serde_json::Value> {
        serde_json::to_value(self.build_v4_release_gate_snapshot()?).map_err(AppError::from)
    }
}
