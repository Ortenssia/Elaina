//! The Coding Hub as chat tools: what a Workbench assistant may read and do
//! in the hub. Reads run freely; the runtime registers effects as
//! grant-gated, so each call waits for the user unless the assistant holds a
//! grant. Results are compact and stay well below a tool receipt's 64 KiB.
use super::{HubMergeReport, HubService};
use crate::domain::stardust::hub::{
    HubInboxAnswer, HubInboxItem, HubInboxStatus, HubRun, HubRunEvent, HubTaskDraft,
};
use crate::domain::stardust::workspaces::AssistantPreset;
use crate::infra::hub_worker::worktree;
use crate::{AppError, Result};
use serde::de::DeserializeOwned;
use serde::Deserialize;
use serde_json::{json, Value};
use std::path::Path;

/// One hub tool as the registry and the chat tool catalog describe it.
pub struct HubTool {
    pub id: &'static str,
    /// The name the Workbench shows.
    pub name: &'static str,
    /// What the model reads about the tool.
    pub description: &'static str,
    /// Whether it changes anything; effects need the user's approval.
    pub effect: bool,
}

pub const HUB_TOOLS: [HubTool; 11] = [
    HubTool {
        id: "capability.hub_list_tasks",
        name: "列出编码任务",
        description: "List Coding Hub tasks, newest first, with their status and latest run. Closed tasks are left out unless includeClosed is true.",
        effect: false,
    },
    HubTool {
        id: "capability.hub_read_task",
        name: "读取编码任务",
        description: "Read one Coding Hub task: goal, runs (status, revision, summary, diff size, acceptance results), pending worker requests with their options and revisions, and the latest run's recent transcript.",
        effect: false,
    },
    HubTool {
        id: "capability.hub_read_diff",
        name: "读取运行改动",
        description: "Read a run's current changes as a patch against its base commit, clipped to 48 KiB.",
        effect: false,
    },
    HubTool {
        id: "capability.hub_list_plugins",
        name: "列出编码插件",
        description: "List the coding agent plugins: whether each is enabled, its protocol, login mode and last check.",
        effect: false,
    },
    HubTool {
        id: "capability.hub_create_task",
        name: "新建编码任务",
        description: "Create a Coding Hub task in a Git repository (absolute path of its root) and start its first run with an enabled plugin. The worker runs with the user's permissions in its own worktree.",
        effect: true,
    },
    HubTool {
        id: "capability.hub_start_run",
        name: "开始编码运行",
        description: "Start another run of a task with an enabled plugin. resumeOf continues a cancelled or interrupted run's worktree and agent session.",
        effect: true,
    },
    HubTool {
        id: "capability.hub_follow_up",
        name: "追问编码运行",
        description: "Send a follow-up turn to a settled run, with the run's revision from hub_read_task.",
        effect: true,
    },
    HubTool {
        id: "capability.hub_answer",
        name: "回答编码请求",
        description: "Answer a pending worker request with one of its options, or with text when the request allows text. Only answer what the user decided.",
        effect: true,
    },
    HubTool {
        id: "capability.hub_cancel_run",
        name: "停止编码运行",
        description: "Stop a queued or active run, with its revision from hub_read_task.",
        effect: true,
    },
    HubTool {
        id: "capability.hub_check_run",
        name: "重新检查编码运行",
        description: "Recompute a settled run's diff and rerun the task's acceptance commands in its worktree.",
        effect: true,
    },
    HubTool {
        id: "capability.hub_merge",
        name: "合并编码任务",
        description: "Merge a settled run into the task's base branch as one commit, with the task's revision. Conflicts change nothing and are reported.",
        effect: true,
    },
];

pub fn is_hub_tool(id: &str) -> bool {
    HUB_TOOLS.iter().any(|tool| tool.id == id)
}

/// The JSON Schema of a hub tool's arguments.
pub fn parameters(id: &str) -> Value {
    let id_field = json!({"type": "string", "minLength": 1, "maxLength": 128});
    let revision = json!({"type": "integer", "minimum": 1});
    let (properties, required): (Value, Vec<&str>) = match id {
        "capability.hub_list_tasks" => (
            json!({"includeClosed": {"type": "boolean"},
                   "limit": {"type": "integer", "minimum": 1, "maximum": 50}}),
            vec![],
        ),
        "capability.hub_read_task" => (
            json!({"taskId": id_field,
                   "transcript": {"type": "integer", "minimum": 0, "maximum": MAX_TRANSCRIPT,
                                  "description": "Recent transcript entries of the latest run (default 12)."}}),
            vec!["taskId"],
        ),
        "capability.hub_read_diff" | "capability.hub_check_run" => {
            (json!({"runId": id_field}), vec!["runId"])
        }
        "capability.hub_create_task" => (
            json!({"title": {"type": "string", "minLength": 1, "maxLength": 200},
                   "goal": {"type": "string", "minLength": 1, "maxLength": 32000},
                   "repository": {"type": "string", "minLength": 1, "maxLength": 1024},
                   "baseRef": {"type": "string", "minLength": 1, "maxLength": 255},
                   "acceptance": {"type": "array", "maxItems": 8,
                                  "items": {"type": "string", "minLength": 1, "maxLength": 2000}},
                   "pluginId": id_field}),
            vec!["title", "goal", "repository", "baseRef", "pluginId"],
        ),
        "capability.hub_start_run" => (
            json!({"taskId": id_field, "pluginId": id_field, "resumeOf": id_field}),
            vec!["taskId", "pluginId"],
        ),
        "capability.hub_follow_up" => (
            json!({"runId": id_field, "expectedRevision": revision,
                   "text": {"type": "string", "minLength": 1, "maxLength": 32000}}),
            vec!["runId", "expectedRevision", "text"],
        ),
        "capability.hub_answer" => (
            json!({"itemId": id_field, "expectedRevision": revision, "optionId": id_field,
                   "text": {"type": "string", "minLength": 1, "maxLength": 8000}}),
            vec!["itemId", "expectedRevision"],
        ),
        "capability.hub_cancel_run" => (
            json!({"runId": id_field, "expectedRevision": revision}),
            vec!["runId", "expectedRevision"],
        ),
        "capability.hub_merge" => (
            json!({"taskId": id_field, "expectedRevision": revision, "runId": id_field}),
            vec!["taskId", "expectedRevision", "runId"],
        ),
        _ => (json!({}), vec![]),
    };
    json!({"type": "object", "properties": properties, "required": required,
           "additionalProperties": false})
}

/// The conductor assistant: dispatches coding work to the hub, follows it
/// and merges only with the user's consent.
pub fn conductor_preset() -> AssistantPreset {
    AssistantPreset {
        id: "conductor",
        name: "编码指挥",
        description: "通过编码中枢把编码任务交给外部 agent，跟进、审阅，并在你同意后合并。",
        system_prompt: CONDUCTOR_PROMPT,
        tools: HUB_TOOLS.iter().map(|tool| tool.id.to_owned()).collect(),
        max_tool_calls: 16,
    }
}

const CONDUCTOR_PROMPT: &str = "你是编码指挥。你用编码中枢的工具把编码任务交给外部编码 agent（编码插件），跟进进度，审阅结果，并在用户同意后合并。

- 新建任务前用 hub_list_plugins 确认有已启用的插件；没有就请用户先在编码中枢里启用。仓库目录必须是 Git 仓库根目录的绝对路径，基础分支要写准确；不确定就问用户，不要猜。
- 任务目标写清楚要改什么、怎样算完成、不能碰什么；验收命令写成能在仓库根目录直接运行的单行命令。
- 运行需要时间。派发后告诉用户任务标题和编号，不要反复查询；用户问起时再用 hub_read_task 查看。
- 插件提出权限请求或问题时，把请求原样转述给用户，由用户决定；只有用户明确选择后才用 hub_answer 回答。
- 合并前用 hub_read_task 和 hub_read_diff 审阅改动和验收结果，说明风险，等用户同意再用 hub_merge。有冲突时说明冲突文件，可以用 hub_follow_up 请插件处理。
- 一切以工具返回为准，不要编造任务状态或结果。放弃和删除任务由用户在编码中枢里操作。";

/// Entries of a run's transcript `hub_read_task` returns at most.
const MAX_TRANSCRIPT: u64 = 30;
const DEFAULT_TRANSCRIPT: u64 = 12;
/// Earlier runs `hub_read_task` lists besides the latest one.
const EARLIER_RUNS: usize = 5;
/// Pending requests `hub_read_task` lists.
const PENDING_REQUESTS: usize = 4;
const PATCH_BYTES: usize = 48 * 1024;
/// Bytes a whole result may take, below the receipt's 64 KiB.
const RESULT_BYTES: usize = 60 * 1024;

#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct ListTasks {
    #[serde(default)]
    include_closed: bool,
    #[serde(default = "default_task_limit")]
    limit: usize,
}
fn default_task_limit() -> usize {
    20
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct ReadTask {
    task_id: String,
    #[serde(default = "default_transcript")]
    transcript: u64,
}
fn default_transcript() -> u64 {
    DEFAULT_TRANSCRIPT
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct RunRef {
    run_id: String,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Empty {}
#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct CreateTask {
    title: String,
    goal: String,
    repository: String,
    base_ref: String,
    #[serde(default)]
    acceptance: Vec<String>,
    plugin_id: String,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct StartRun {
    task_id: String,
    plugin_id: String,
    #[serde(default)]
    resume_of: Option<String>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct FollowUp {
    run_id: String,
    expected_revision: u64,
    text: String,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct Answer {
    item_id: String,
    expected_revision: u64,
    #[serde(default)]
    option_id: Option<String>,
    #[serde(default)]
    text: Option<String>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct CancelRun {
    run_id: String,
    expected_revision: u64,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct Merge {
    task_id: String,
    expected_revision: u64,
    run_id: String,
}

fn parse<T: DeserializeOwned>(arguments: &Value) -> Result<T> {
    serde_json::from_value(arguments.clone())
        .map_err(|error| AppError::Parse(format!("编码中枢工具参数无效：{error}")))
}

/// At most `bytes` of `text` from its start, cut at a character boundary.
fn head(text: &str, bytes: usize) -> String {
    if text.len() <= bytes {
        return text.to_owned();
    }
    let mut end = bytes;
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    format!("{}…", &text[..end])
}

/// At most `bytes` of `text` from its end, where command failures show.
fn tail(text: &str, bytes: usize) -> String {
    if text.len() <= bytes {
        return text.to_owned();
    }
    let mut start = text.len() - bytes;
    while !text.is_char_boundary(start) {
        start += 1;
    }
    format!("…{}", &text[start..])
}

/// Clips every string inside `value` to `bytes`.
fn clip_strings(value: &mut Value, bytes: usize) {
    match value {
        Value::String(text) => *text = head(text, bytes),
        Value::Array(items) => items.iter_mut().for_each(|item| clip_strings(item, bytes)),
        Value::Object(fields) => fields
            .values_mut()
            .for_each(|field| clip_strings(field, bytes)),
        _ => {}
    }
}

fn to_value<T: serde::Serialize>(value: T) -> Value {
    serde_json::to_value(value).unwrap_or(Value::Null)
}

fn run_brief(run: &HubRun) -> Value {
    json!({"id": run.id, "taskId": run.task_id, "attempt": run.attempt,
           "pluginId": run.plugin_id, "status": to_value(run.status), "revision": run.revision})
}

fn run_detail(run: &HubRun, latest: bool, live: bool, checking: bool) -> Value {
    let mut row = run_brief(run);
    row["resumeOf"] = to_value(&run.resume_of);
    row["live"] = json!(live);
    row["checking"] = json!(checking);
    row["error"] = to_value(run.error.as_deref().map(|error| head(error, 1024)));
    row["result"] = match &run.result {
        Some(result) if latest => json!({
            "summary": head(&result.summary, 2048),
            "diff": to_value(&result.diff),
            "acceptance": result.acceptance.iter().map(|check| json!({
                "command": head(&check.command, 256), "exitCode": check.exit_code,
                "durationMs": check.duration_ms, "output": tail(&check.output, 1024),
            })).collect::<Vec<_>>(),
        }),
        Some(result) => json!({
            "summary": head(&result.summary, 256),
            "diff": to_value(&result.diff),
            "acceptanceExitCodes": result.acceptance.iter().map(|check| check.exit_code).collect::<Vec<_>>(),
        }),
        None => Value::Null,
    };
    row
}

fn request(item: &HubInboxItem) -> Value {
    json!({"id": item.id, "runId": item.run_id, "kind": item.kind.as_str(),
           "title": head(&item.request.title, 512), "detail": head(&item.request.detail, 1024),
           "options": item.request.options.iter().map(|option| json!({
               "id": option.id, "name": head(&option.name, 128), "kind": option.kind,
           })).collect::<Vec<_>>(),
           "allowText": item.request.allow_text, "revision": item.revision})
}

fn transcript_entry(event: &HubRunEvent) -> Value {
    let mut entry = to_value(&event.event);
    clip_strings(&mut entry, 600);
    entry["seq"] = json!(event.seq);
    entry
}

impl HubService {
    /// Runs one hub tool with its model-written arguments.
    pub async fn call_tool(&self, id: &str, arguments: &Value) -> Result<Value> {
        match id {
            "capability.hub_list_tasks" => self.list_tasks_tool(parse(arguments)?),
            "capability.hub_read_task" => self.read_task_tool(parse(arguments)?),
            "capability.hub_read_diff" => self.read_diff_tool(parse(arguments)?).await,
            "capability.hub_list_plugins" => {
                let Empty {} = parse(arguments)?;
                self.list_plugins_tool()
            }
            "capability.hub_create_task" => self.create_task_tool(parse(arguments)?),
            "capability.hub_start_run" => {
                let args: StartRun = parse(arguments)?;
                self.start_run(&args.task_id, &args.plugin_id, args.resume_of.as_deref())
                    .map(|run| run_brief(&run))
            }
            "capability.hub_follow_up" => {
                let args: FollowUp = parse(arguments)?;
                self.prompt_run(&args.run_id, args.expected_revision, &args.text)
                    .await
                    .map(|run| run_brief(&run))
            }
            "capability.hub_answer" => {
                let args: Answer = parse(arguments)?;
                let answer = HubInboxAnswer {
                    option_id: args.option_id,
                    text: args.text,
                };
                let item = self
                    .answer(&args.item_id, args.expected_revision, &answer)
                    .await?;
                Ok(json!({"id": item.id, "runId": item.run_id,
                          "status": to_value(item.status), "revision": item.revision}))
            }
            "capability.hub_cancel_run" => {
                let args: CancelRun = parse(arguments)?;
                self.cancel_run(&args.run_id, args.expected_revision)
                    .await
                    .map(|run| run_brief(&run))
            }
            "capability.hub_check_run" => {
                let args: RunRef = parse(arguments)?;
                self.check_run(&args.run_id)
                    .map(|run| json!({"runId": run.id, "checking": true}))
            }
            "capability.hub_merge" => {
                let args: Merge = parse(arguments)?;
                Ok(
                    match self
                        .merge(&args.task_id, args.expected_revision, &args.run_id)
                        .await?
                    {
                        HubMergeReport::Merged { commit, task } => json!({
                            "outcome": "merged", "commit": commit,
                            "taskStatus": to_value(task.status), "taskRevision": task.task.revision,
                        }),
                        HubMergeReport::Conflicts { files } => {
                            json!({"outcome": "conflicts", "files": files})
                        }
                        HubMergeReport::NothingToMerge => json!({"outcome": "nothing_to_merge"}),
                    },
                )
            }
            _ => Err(AppError::NotFound(format!("Unknown hub tool {id}"))),
        }
    }

    fn list_tasks_tool(&self, args: ListTasks) -> Result<Value> {
        if !(1..=50).contains(&args.limit) {
            return Err(AppError::Parse("limit 须为 1～50".into()));
        }
        let mut tasks: Vec<_> = self
            .tasks()?
            .into_iter()
            .filter(|overview| args.include_closed || overview.task.closed.is_none())
            .collect();
        tasks.sort_by(|a, b| b.task.updated_at.cmp(&a.task.updated_at));
        let total = tasks.len();
        let rows: Vec<Value> = tasks
            .iter()
            .take(args.limit)
            .map(|overview| {
                let task = &overview.task;
                json!({"id": task.id, "title": head(&task.title, 256),
                       "status": to_value(overview.status), "revision": task.revision,
                       "repository": task.repository, "baseRef": task.base_ref,
                       "updatedAt": task.updated_at,
                       "latestRun": overview.latest_run.as_ref().map(run_brief)})
            })
            .collect();
        Ok(json!({"tasks": rows, "total": total}))
    }

    fn read_task_tool(&self, args: ReadTask) -> Result<Value> {
        if args.transcript > MAX_TRANSCRIPT {
            return Err(AppError::Parse(format!(
                "transcript 须为 0～{MAX_TRANSCRIPT}"
            )));
        }
        let detail = self.task(&args.task_id)?;
        let task = &detail.overview.task;
        let latest = detail.runs.last();
        let earlier = detail.runs.len().saturating_sub(1);
        let runs: Vec<Value> = detail
            .runs
            .iter()
            .skip(earlier.saturating_sub(EARLIER_RUNS))
            .map(|run| {
                run_detail(
                    run,
                    Some(&run.id) == latest.map(|run| &run.id),
                    detail.live_runs.contains(&run.id),
                    detail.checking_runs.contains(&run.id),
                )
            })
            .collect();
        let pending: Vec<&HubInboxItem> = detail
            .inbox
            .iter()
            .filter(|item| item.status == HubInboxStatus::Pending)
            .collect();
        let mut transcript: Vec<Value> = match latest {
            Some(run) if args.transcript > 0 => self
                .run_events(
                    &run.id,
                    run.seq.saturating_sub(args.transcript),
                    args.transcript as usize,
                )?
                .iter()
                .map(transcript_entry)
                .collect(),
            _ => vec![],
        };
        let mut result = json!({
            "task": {"id": task.id, "title": task.title, "revision": task.revision,
                     "status": to_value(detail.overview.status), "goal": head(&task.goal, 2048),
                     "repository": task.repository, "baseRef": task.base_ref,
                     "acceptance": task.acceptance, "closed": to_value(task.closed),
                     "merged": to_value(&task.merged)},
            "runs": runs,
            "omittedRuns": earlier.saturating_sub(EARLIER_RUNS),
            "pendingRequests": pending.iter().take(PENDING_REQUESTS).map(|item| request(item)).collect::<Vec<_>>(),
            "omittedRequests": pending.len().saturating_sub(PENDING_REQUESTS),
        });
        // The oldest transcript entries go first when the result runs long.
        loop {
            result["transcript"] = json!(transcript);
            if serde_json::to_vec(&result)?.len() <= RESULT_BYTES || transcript.is_empty() {
                return Ok(result);
            }
            transcript.remove(0);
        }
    }

    async fn read_diff_tool(&self, args: RunRef) -> Result<Value> {
        let run = self.store.hub_run(&args.run_id)?;
        let worktree = run
            .worktree
            .as_ref()
            .ok_or_else(|| AppError::Config("这次运行还没有工作树".into()))?;
        if !Path::new(&worktree.path).exists() {
            return Err(AppError::Config(
                "这次运行的工作树已经移除（任务已合并或已放弃）".into(),
            ));
        }
        let patch = worktree::patch(
            &self.paths.area,
            Path::new(&worktree.path),
            &worktree.base_commit,
        )
        .await?;
        let lines = || patch.lines();
        Ok(json!({
            "runId": run.id, "taskId": run.task_id, "baseCommit": worktree.base_commit,
            "files": lines().filter(|line| line.starts_with("diff --git ")).count(),
            "insertions": lines().filter(|line| line.starts_with('+') && !line.starts_with("+++")).count(),
            "deletions": lines().filter(|line| line.starts_with('-') && !line.starts_with("---")).count(),
            "bytes": patch.len(),
            "truncated": patch.len() > PATCH_BYTES,
            "patch": head(&patch, PATCH_BYTES),
        }))
    }

    fn list_plugins_tool(&self) -> Result<Value> {
        let plugins: Vec<Value> = self
            .workers()?
            .iter()
            .map(|worker| {
                json!({"id": worker.id, "name": worker.name, "preset": worker.preset,
                       "enabled": worker.choice.enabled,
                       "protocol": to_value(&worker.manifest)["protocol"],
                       "login": to_value(worker.choice.login),
                       "installed": worker.installation.as_ref().map(|installation| &installation.version),
                       "health": worker.probe.as_ref().map(|probe| to_value(probe.health)),
                       "version": worker.probe.as_ref().and_then(|probe| probe.version.clone())})
            })
            .collect();
        Ok(json!({"plugins": plugins}))
    }

    fn create_task_tool(&self, args: CreateTask) -> Result<Value> {
        let worker = self.worker(&args.plugin_id)?;
        if !worker.choice.enabled {
            return Err(AppError::Config(format!(
                "插件「{}」没有启用；请用户先在编码中枢里启用它",
                worker.name
            )));
        }
        worker.choice.validate(&worker.manifest)?;
        let draft = HubTaskDraft {
            title: args.title,
            goal: args.goal,
            repository: args.repository,
            base_ref: args.base_ref,
            acceptance: args.acceptance,
        };
        draft.validate()?;
        let overview = self.create_task(&draft)?;
        let task_id = overview.task.id;
        let run = self
            .start_run(&task_id, &args.plugin_id, None)
            .map_err(|error| {
                AppError::Other(format!(
                    "任务 {task_id} 已创建，但第一次运行没有开始：{error}"
                ))
            })?;
        Ok(
            json!({"taskId": task_id, "taskRevision": overview.task.revision, "run": run_brief(&run)}),
        )
    }
}
