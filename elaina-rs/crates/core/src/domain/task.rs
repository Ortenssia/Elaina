use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use std::sync::RwLock;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum TaskStatus {
    Pending,
    Running,
    Completed,
    Failed,
    Cancelled,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TaskRecord {
    pub id: String,
    pub title: String,
    pub source: String,
    pub priority: i32,
    pub schedule: Option<String>,
    pub status: TaskStatus,
    pub required_capabilities: Vec<String>,
    pub memory_context: serde_json::Value,
    pub last_error: Option<String>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct TaskPatch {
    #[serde(default)]
    pub title: Option<String>,
    #[serde(default)]
    pub priority: Option<i32>,
    #[serde(default)]
    pub schedule: Option<Option<String>>,
    #[serde(default)]
    pub status: Option<TaskStatus>,
    #[serde(default)]
    pub required_capabilities: Option<Vec<String>>,
    #[serde(default)]
    pub memory_context: Option<serde_json::Value>,
    #[serde(default)]
    pub last_error: Option<Option<String>>,
}

pub struct TaskStore {
    tasks: RwLock<Vec<TaskRecord>>,
}

impl TaskStore {
    pub fn new() -> Self {
        Self {
            tasks: RwLock::new(Vec::new()),
        }
    }

    pub fn from_records(tasks: Vec<TaskRecord>) -> Self {
        Self {
            tasks: RwLock::new(tasks),
        }
    }

    pub fn list(&self) -> Vec<TaskRecord> {
        let mut tasks = self.tasks.read().unwrap().clone();
        tasks.sort_by(|a, b| {
            b.priority
                .cmp(&a.priority)
                .then_with(|| a.created_at.cmp(&b.created_at))
        });
        tasks
    }

    pub fn create(
        &self,
        id: String,
        title: String,
        source: String,
        priority: i32,
        schedule: Option<String>,
        required_capabilities: Vec<String>,
        memory_context: serde_json::Value,
    ) -> TaskRecord {
        let now = Utc::now();
        let task = TaskRecord {
            id,
            title,
            source,
            priority,
            schedule,
            status: TaskStatus::Pending,
            required_capabilities,
            memory_context,
            last_error: None,
            created_at: now,
            updated_at: now,
        };
        self.tasks.write().unwrap().push(task.clone());
        task
    }

    pub fn update(&self, id: &str, patch: TaskPatch) -> Option<TaskRecord> {
        let mut tasks = self.tasks.write().unwrap();
        let task = tasks.iter_mut().find(|task| task.id == id)?;

        if let Some(title) = patch.title {
            task.title = title;
        }
        if let Some(priority) = patch.priority {
            task.priority = priority;
        }
        if let Some(schedule) = patch.schedule {
            task.schedule = schedule;
        }
        if let Some(status) = patch.status {
            task.status = status;
        }
        if let Some(required_capabilities) = patch.required_capabilities {
            task.required_capabilities = required_capabilities;
        }
        if let Some(memory_context) = patch.memory_context {
            task.memory_context = memory_context;
        }
        if let Some(last_error) = patch.last_error {
            task.last_error = last_error;
        }
        task.updated_at = Utc::now();
        Some(task.clone())
    }

    pub fn get(&self, id: &str) -> Option<TaskRecord> {
        self.tasks
            .read()
            .unwrap()
            .iter()
            .find(|task| task.id == id)
            .cloned()
    }

    pub fn remove(&self, id: &str) -> Option<TaskRecord> {
        let mut tasks = self.tasks.write().unwrap();
        let index = tasks.iter().position(|task| task.id == id)?;
        Some(tasks.remove(index))
    }
}

impl Default for TaskStore {
    fn default() -> Self {
        Self::new()
    }
}

pub fn default_required_capabilities(payload: &serde_json::Value) -> Vec<String> {
    payload
        .get("required_capabilities")
        .and_then(serde_json::Value::as_array)
        .map(|items| {
            items
                .iter()
                .filter_map(serde_json::Value::as_str)
                .map(ToString::to_string)
                .collect()
        })
        .unwrap_or_default()
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ActionPlanStatus {
    Planned,
    Running,
    Completed,
    Failed,
    Cancelled,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ActionStepStatus {
    Pending,
    Running,
    Completed,
    Failed,
    Skipped,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ActionStep {
    pub id: String,
    pub modality: String,
    pub target: String,
    pub command_kind: String,
    pub payload: serde_json::Value,
    pub status: ActionStepStatus,
    pub result: Option<serde_json::Value>,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct WorldArtifactReference {
    pub path: String,
    #[serde(default)]
    pub kind: Option<String>,
    #[serde(default)]
    pub title: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ActionPlan {
    pub id: String,
    pub task_id: String,
    pub status: ActionPlanStatus,
    pub cursor: usize,
    pub steps: Vec<ActionStep>,
    #[serde(default)]
    pub world_artifacts: Vec<WorldArtifactReference>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct ActionStepPatch {
    #[serde(default)]
    pub status: Option<ActionStepStatus>,
    #[serde(default)]
    pub result: Option<Option<serde_json::Value>>,
    #[serde(default)]
    pub error: Option<Option<String>>,
}

pub struct ActionPlanStore {
    plans: RwLock<Vec<ActionPlan>>,
}

impl ActionPlanStore {
    pub fn new() -> Self {
        Self {
            plans: RwLock::new(Vec::new()),
        }
    }

    pub fn from_plans(plans: Vec<ActionPlan>) -> Self {
        Self {
            plans: RwLock::new(plans),
        }
    }

    pub fn list(&self) -> Vec<ActionPlan> {
        let mut plans = self.plans.read().unwrap().clone();
        plans.sort_by(|a, b| a.created_at.cmp(&b.created_at));
        plans
    }

    pub fn get(&self, id: &str) -> Option<ActionPlan> {
        self.plans
            .read()
            .unwrap()
            .iter()
            .find(|plan| plan.id == id)
            .cloned()
    }

    pub fn remove(&self, id: &str) -> Option<ActionPlan> {
        let mut plans = self.plans.write().unwrap();
        let index = plans.iter().position(|plan| plan.id == id)?;
        Some(plans.remove(index))
    }

    pub fn cancel_if_unstarted(&self, id: &str) -> Option<ActionPlan> {
        let mut plans = self.plans.write().unwrap();
        let plan = plans.iter_mut().find(|plan| plan.id == id)?;
        if plan.status != ActionPlanStatus::Planned {
            return Some(plan.clone());
        }
        plan.status = ActionPlanStatus::Cancelled;
        for step in &mut plan.steps {
            if step.status == ActionStepStatus::Pending {
                step.status = ActionStepStatus::Skipped;
            }
        }
        plan.updated_at = Utc::now();
        Some(plan.clone())
    }

    pub fn create_for_task(
        &self,
        id: String,
        task: &TaskRecord,
        requested_steps: Option<Vec<ActionStep>>,
        requested_world_artifacts: Option<Vec<WorldArtifactReference>>,
    ) -> ActionPlan {
        let now = Utc::now();
        let world_artifacts = requested_world_artifacts
            .filter(|artifacts| !artifacts.is_empty())
            .unwrap_or_else(|| parse_world_artifact_refs(&task.memory_context));
        let steps = requested_steps.unwrap_or_else(|| default_action_steps(task, &world_artifacts));
        let plan = ActionPlan {
            id,
            task_id: task.id.clone(),
            status: ActionPlanStatus::Planned,
            cursor: 0,
            steps,
            world_artifacts,
            created_at: now,
            updated_at: now,
        };
        self.plans.write().unwrap().push(plan.clone());
        plan
    }

    pub fn start(&self, id: &str) -> Option<ActionPlan> {
        let mut plans = self.plans.write().unwrap();
        let plan = plans.iter_mut().find(|plan| plan.id == id)?;
        plan.status = ActionPlanStatus::Running;
        if let Some(step) = plan.steps.get_mut(plan.cursor) {
            step.status = ActionStepStatus::Running;
        }
        plan.updated_at = Utc::now();
        Some(plan.clone())
    }

    pub fn patch_step(
        &self,
        id: &str,
        step_id: &str,
        patch: ActionStepPatch,
    ) -> Option<ActionPlan> {
        let mut plans = self.plans.write().unwrap();
        let plan = plans.iter_mut().find(|plan| plan.id == id)?;
        let step_index = plan.steps.iter().position(|step| step.id == step_id)?;
        let step = &mut plan.steps[step_index];

        if let Some(status) = patch.status {
            step.status = status;
        }
        if let Some(result) = patch.result {
            step.result = result;
        }
        if let Some(error) = patch.error {
            step.error = error;
        }

        if matches!(
            step.status,
            ActionStepStatus::Completed | ActionStepStatus::Skipped
        ) && plan.cursor == step_index
        {
            plan.cursor += 1;
            if let Some(next) = plan.steps.get_mut(plan.cursor) {
                next.status = ActionStepStatus::Running;
                plan.status = ActionPlanStatus::Running;
            } else {
                plan.status = ActionPlanStatus::Completed;
            }
        } else if step.status == ActionStepStatus::Failed {
            plan.status = ActionPlanStatus::Failed;
        }

        plan.updated_at = Utc::now();
        Some(plan.clone())
    }
}

impl Default for ActionPlanStore {
    fn default() -> Self {
        Self::new()
    }
}

pub fn parse_requested_steps(payload: &serde_json::Value) -> Option<Vec<ActionStep>> {
    payload
        .get("steps")
        .cloned()
        .and_then(|steps| serde_json::from_value(steps).ok())
}

pub fn parse_world_artifact_refs(payload: &serde_json::Value) -> Vec<WorldArtifactReference> {
    let mut refs = Vec::new();
    if let Some(items) = payload
        .get("world_artifacts")
        .and_then(serde_json::Value::as_array)
    {
        for item in items {
            match item {
                serde_json::Value::String(path) => {
                    push_world_artifact_ref(&mut refs, path, None, None)
                }
                serde_json::Value::Object(map) => {
                    if let Some(path) = map.get("path").and_then(serde_json::Value::as_str) {
                        let kind = map
                            .get("kind")
                            .and_then(serde_json::Value::as_str)
                            .map(ToString::to_string);
                        let title = map
                            .get("title")
                            .and_then(serde_json::Value::as_str)
                            .map(ToString::to_string);
                        push_world_artifact_ref(&mut refs, path, kind, title);
                    }
                }
                _ => {}
            }
        }
    }
    if let Some(paths) = payload
        .get("world_artifact_paths")
        .and_then(serde_json::Value::as_array)
    {
        for path in paths.iter().filter_map(serde_json::Value::as_str) {
            push_world_artifact_ref(&mut refs, path, None, None);
        }
    }
    refs
}

fn push_world_artifact_ref(
    refs: &mut Vec<WorldArtifactReference>,
    path: &str,
    kind: Option<String>,
    title: Option<String>,
) {
    let path = path.trim();
    if path.is_empty() || refs.iter().any(|existing| existing.path == path) {
        return;
    }
    refs.push(WorldArtifactReference {
        path: path.to_string(),
        kind,
        title,
    });
}

fn default_action_steps(
    task: &TaskRecord,
    world_artifacts: &[WorldArtifactReference],
) -> Vec<ActionStep> {
    let mut steps = Vec::new();
    let task_context = serde_json::json!({
        "task_id": task.id,
        "task_title": task.title,
        "memory_context": task.memory_context,
        "world_artifacts": world_artifacts,
    });

    steps.push(ActionStep {
        id: "memory_context".into(),
        modality: "memory".into(),
        target: "runtime.elaina".into(),
        command_kind: "settings_read".into(),
        payload: serde_json::json!({
            "scope": "memory_profile",
            "task": task_context
        }),
        status: ActionStepStatus::Pending,
        result: None,
        error: None,
    });

    if !world_artifacts.is_empty() {
        steps.push(ActionStep {
            id: "world_artifact_context".into(),
            modality: "world".into(),
            target: "runtime.elaina".into(),
            command_kind: "settings_read".into(),
            payload: serde_json::json!({
                "scope": "world_artifacts",
                "artifacts": world_artifacts,
                "task": task_context
            }),
            status: ActionStepStatus::Pending,
            result: None,
            error: None,
        });
    }

    for capability in &task.required_capabilities {
        match capability.as_str() {
            "capability.vision_analysis" => steps.push(ActionStep {
                id: "vision_analysis".into(),
                modality: "vision".into(),
                target: "engine.multimodal".into(),
                command_kind: "vision_analyze".into(),
                payload: serde_json::json!({
                    "instruction": task.title,
                    "image_paths": [],
                    "task": task_context
                }),
                status: ActionStepStatus::Pending,
                result: None,
                error: None,
            }),
            "capability.speech_synthesis" => steps.push(ActionStep {
                id: "speech_synthesis".into(),
                modality: "speech".into(),
                target: "engine.multimodal".into(),
                command_kind: "speech_synthesize".into(),
                payload: serde_json::json!({
                    "text": task.title,
                    "mood": "Normal",
                    "session_id": "default",
                    "surface_mode": "companion",
                    "standalone": true,
                    "task": task_context
                }),
                status: ActionStepStatus::Pending,
                result: None,
                error: None,
            }),
            "capability.speech_recognition" => steps.push(ActionStep {
                id: "speech_recognition".into(),
                modality: "audio".into(),
                target: "engine.multimodal".into(),
                command_kind: "speech_transcribe".into(),
                payload: serde_json::json!({
                    "audio": [],
                    "task": task_context
                }),
                status: ActionStepStatus::Pending,
                result: None,
                error: None,
            }),
            "capability.world_book_search" => steps.push(ActionStep {
                id: "knowledge_context".into(),
                modality: "memory".into(),
                target: "runtime.elaina".into(),
                command_kind: "knowledge_search".into(),
                payload: serde_json::json!({
                    "action": "lore_entries",
                    "task": task_context
                }),
                status: ActionStepStatus::Pending,
                result: None,
                error: None,
            }),
            _ => steps.push(ActionStep {
                id: format!("tool_{}", steps.len()),
                modality: "tool".into(),
                target: capability.clone(),
                command_kind: "custom".into(),
                payload: serde_json::json!({
                    "task": task_context
                }),
                status: ActionStepStatus::Pending,
                result: None,
                error: None,
            }),
        }
    }

    steps.push(ActionStep {
        id: "dialogue_feedback".into(),
        modality: "dialogue".into(),
        target: "engine.dialogue".into(),
        command_kind: "dialogue_send_text".into(),
        payload: serde_json::json!({
            "text": format!("请基于任务 '{}' 的多模态结果给出反馈。", task.title),
            "task": task_context
        }),
        status: ActionStepStatus::Pending,
        result: None,
        error: None,
    });

    steps.push(ActionStep {
        id: "memory_writeback".into(),
        modality: "memory".into(),
        target: "runtime.elaina".into(),
        command_kind: "settings_write".into(),
        payload: serde_json::json!({
            "action": "record_memory_audit",
            "event_type": "action_loop",
            "summary": format!("Completed action loop for task '{}'", task.title),
            "task": task_context
        }),
        status: ActionStepStatus::Pending,
        result: None,
        error: None,
    });

    steps
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn task_store_creates_and_updates_task_records() {
        let store = TaskStore::new();
        let task = store.create(
            "task_1".into(),
            "Check memory".into(),
            "ui.frontend".into(),
            10,
            Some("daily".into()),
            vec!["capability.world_book_search".into()],
            serde_json::json!({"scope": "memory"}),
        );

        assert_eq!(task.status, TaskStatus::Pending);
        assert_eq!(store.list().len(), 1);

        let updated = store
            .update(
                "task_1",
                TaskPatch {
                    status: Some(TaskStatus::Running),
                    last_error: Some(None),
                    ..TaskPatch::default()
                },
            )
            .unwrap();

        assert_eq!(updated.status, TaskStatus::Running);
        assert!(updated.updated_at >= updated.created_at);
    }

    #[test]
    fn action_plan_defaults_cover_multimodal_loop() {
        let store = TaskStore::new();
        let task = store.create(
            "task_multi".into(),
            "Look and speak".into(),
            "ui.frontend".into(),
            90,
            None,
            vec![
                "capability.vision_analysis".into(),
                "capability.speech_synthesis".into(),
            ],
            serde_json::json!({"source": "test"}),
        );
        let plans = ActionPlanStore::new();
        let plan = plans.create_for_task("plan_1".into(), &task, None, None);

        let modalities: Vec<_> = plan
            .steps
            .iter()
            .map(|step| step.modality.as_str())
            .collect();
        assert!(modalities.contains(&"memory"));
        assert!(modalities.contains(&"vision"));
        assert!(modalities.contains(&"speech"));
        assert!(modalities.contains(&"dialogue"));
        assert_eq!(plan.steps.last().unwrap().id, "memory_writeback");
    }

    #[test]
    fn action_plan_defaults_include_world_artifact_context() {
        let store = TaskStore::new();
        let task = store.create(
            "task_world".into(),
            "Use saved clip".into(),
            "ui.frontend".into(),
            70,
            None,
            Vec::new(),
            serde_json::json!({
                "world_artifacts": [
                    {
                        "path": "Artifacts/web_clip/example.md",
                        "kind": "web_clip",
                        "title": "Example"
                    }
                ]
            }),
        );
        let plans = ActionPlanStore::new();
        let plan = plans.create_for_task("plan_world".into(), &task, None, None);

        assert_eq!(plan.world_artifacts.len(), 1);
        assert!(plan
            .steps
            .iter()
            .any(|step| step.id == "world_artifact_context"
                && step.payload["artifacts"][0]["path"] == "Artifacts/web_clip/example.md"));
    }

    #[test]
    fn action_plan_payload_world_artifacts_override_task_context() {
        let store = TaskStore::new();
        let task = store.create(
            "task_override".into(),
            "Use explicit clip".into(),
            "ui.frontend".into(),
            70,
            None,
            Vec::new(),
            serde_json::json!({
                "world_artifacts": ["Artifacts/note/old.md"]
            }),
        );
        let plans = ActionPlanStore::new();
        let explicit_refs = parse_world_artifact_refs(&serde_json::json!({
            "world_artifacts": [
                {
                    "path": "Artifacts/draft/new.md",
                    "kind": "draft",
                    "title": "New Draft"
                }
            ]
        }));
        let plan = plans.create_for_task("plan_override".into(), &task, None, Some(explicit_refs));

        assert_eq!(plan.world_artifacts.len(), 1);
        assert_eq!(plan.world_artifacts[0].path, "Artifacts/draft/new.md");
        assert_eq!(plan.world_artifacts[0].kind.as_deref(), Some("draft"));
    }
}
