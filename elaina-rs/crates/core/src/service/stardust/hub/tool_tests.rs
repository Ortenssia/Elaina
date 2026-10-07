//! The hub's chat tools over the fake worker port: real PostgreSQL (isolated
//! schema) and real Git on temporary repositories, as in `tests.rs`.
use super::tests::{fixture, Fixture};
use super::tools::{conductor_preset, is_hub_tool, parameters, HUB_TOOLS};
use crate::domain::stardust::hub::HubRunStatus;
use crate::AppError;
use serde_json::{json, Value};

impl Fixture {
    async fn tool(&self, id: &str, arguments: Value) -> crate::Result<Value> {
        self.hub.call_tool(id, &arguments).await
    }
}

fn status(value: &Value) -> &str {
    value.as_str().unwrap_or_default()
}

#[tokio::test]
async fn hub_tools_take_a_task_from_creation_to_merge() {
    let f = fixture(2).await;
    let plugins = f
        .tool("capability.hub_list_plugins", json!({}))
        .await
        .unwrap();
    let fake = plugins["plugins"]
        .as_array()
        .unwrap()
        .iter()
        .find(|plugin| plugin["id"] == "fake")
        .unwrap();
    assert_eq!(fake["enabled"], true);
    assert_eq!(fake["protocol"], "acp");

    let draft = |plugin: &str| {
        json!({"title": "Tool task", "goal": "edit feature.txt", "repository": f.source,
               "baseRef": "main", "acceptance": ["echo checked-by-hub"], "pluginId": plugin})
    };
    assert!(matches!(
        f.tool(
            "capability.hub_create_task",
            json!({"title": "x", "surprise": true})
        )
        .await,
        Err(AppError::Parse(_))
    ));
    assert!(f
        .tool("capability.hub_create_task", draft("missing"))
        .await
        .is_err());
    assert!(
        f.hub.tasks().unwrap().is_empty(),
        "a refused call created nothing"
    );
    let created = f
        .tool("capability.hub_create_task", draft("fake"))
        .await
        .unwrap();
    let task_id = created["taskId"].as_str().unwrap().to_owned();
    let run_id = created["run"]["id"].as_str().unwrap().to_owned();
    f.wait(&run_id, "waiting", |run| {
        run.status == HubRunStatus::Waiting
    })
    .await;

    let read = f
        .tool("capability.hub_read_task", json!({"taskId": task_id}))
        .await
        .unwrap();
    assert_eq!(status(&read["task"]["status"]), "needs_input");
    let request = &read["pendingRequests"][0];
    assert_eq!(request["options"][0]["id"], "allow");
    assert!(read["transcript"]
        .as_array()
        .unwrap()
        .iter()
        .any(|entry| entry["kind"] == "prompt" && entry["text"] == "edit feature.txt"));
    let answered = f
        .tool(
            "capability.hub_answer",
            json!({"itemId": request["id"], "expectedRevision": request["revision"], "optionId": "allow"}),
        )
        .await
        .unwrap();
    assert_eq!(answered["status"], "answered");
    f.checked(&run_id, 1).await;

    let read = f
        .tool(
            "capability.hub_read_task",
            json!({"taskId": task_id, "transcript": 0}),
        )
        .await
        .unwrap();
    let run = &read["runs"][0];
    assert_eq!(status(&run["status"]), "settled");
    assert_eq!(run["result"]["acceptance"][0]["exitCode"], 0);
    assert!(read["transcript"].as_array().unwrap().is_empty());
    let diff = f
        .tool("capability.hub_read_diff", json!({"runId": run_id}))
        .await
        .unwrap();
    assert_eq!(
        (diff["files"].as_u64(), diff["insertions"].as_u64()),
        (Some(1), Some(1))
    );
    assert!(diff["patch"]
        .as_str()
        .unwrap()
        .contains("+edited by the fake worker"));
    assert_eq!(diff["truncated"], false);

    let listed = f
        .tool("capability.hub_list_tasks", json!({}))
        .await
        .unwrap();
    assert_eq!(listed["total"], 1);
    assert_eq!(status(&listed["tasks"][0]["status"]), "review");
    let revision = read["task"]["revision"].as_u64().unwrap();
    assert!(f
        .tool(
            "capability.hub_merge",
            json!({"taskId": task_id, "expectedRevision": revision + 1, "runId": run_id}),
        )
        .await
        .is_err());
    let merged = f
        .tool(
            "capability.hub_merge",
            json!({"taskId": task_id, "expectedRevision": revision, "runId": run_id}),
        )
        .await
        .unwrap();
    assert_eq!(
        (merged["outcome"].as_str(), status(&merged["taskStatus"])),
        (Some("merged"), "done")
    );
    assert_eq!(
        std::fs::read_to_string(f.source.join("feature.txt"))
            .unwrap()
            .replace("\r\n", "\n"),
        "edited by the fake worker\n"
    );
    let open = f
        .tool("capability.hub_list_tasks", json!({}))
        .await
        .unwrap();
    assert_eq!(open["total"], 0, "done tasks are closed");
    let all = f
        .tool("capability.hub_list_tasks", json!({"includeClosed": true}))
        .await
        .unwrap();
    assert_eq!(all["total"], 1);
    assert!(
        f.tool("capability.hub_read_diff", json!({"runId": run_id}))
            .await
            .is_err(),
        "a merged run has no worktree left"
    );
}

#[tokio::test]
async fn hub_tool_results_stay_bounded() {
    let f = fixture(2).await;
    let many_lines = if cfg!(windows) {
        "for /L %i in (1,1,20000) do @echo %i"
    } else {
        "seq 1 20000"
    };
    let created = f
        .tool(
            "capability.hub_create_task",
            json!({"title": "Big", "goal": "hello", "repository": f.source, "baseRef": "main",
                   "acceptance": [many_lines], "pluginId": "fake"}),
        )
        .await
        .unwrap();
    let run_id = created["run"]["id"].as_str().unwrap().to_owned();
    let run = f.checked(&run_id, 1).await;
    let worktree = run.worktree.unwrap().path;
    let line = "中文与 ASCII 混排的一行改动\n";
    std::fs::write(
        std::path::Path::new(&worktree).join("big.txt"),
        line.repeat(8000),
    )
    .unwrap();
    let diff = f
        .tool("capability.hub_read_diff", json!({"runId": run_id}))
        .await
        .unwrap();
    assert_eq!(diff["truncated"], true);
    assert!(diff["bytes"].as_u64().unwrap() > 48 * 1024);
    assert!(diff["patch"].as_str().unwrap().len() <= 48 * 1024 + 3);
    assert_eq!(diff["insertions"], 8000);

    let read = f
        .tool(
            "capability.hub_read_task",
            json!({"taskId": created["taskId"], "transcript": 30}),
        )
        .await
        .unwrap();
    let output = read["runs"][0]["result"]["acceptance"][0]["output"]
        .as_str()
        .unwrap();
    assert!(
        output.starts_with('…') && output.contains("20000"),
        "the tail is kept"
    );
    assert!(serde_json::to_vec(&read).unwrap().len() <= 60 * 1024);
    assert!(matches!(
        f.tool(
            "capability.hub_read_task",
            json!({"taskId": created["taskId"], "transcript": 31}),
        )
        .await,
        Err(AppError::Parse(_))
    ));
    assert!(f.tool("capability.hub_unknown", json!({})).await.is_err());
}

#[test]
fn hub_tools_are_described_for_models_and_the_conductor() {
    for tool in &HUB_TOOLS {
        assert!(is_hub_tool(tool.id));
        crate::service::agent::tool_schema::check_schema(&parameters(tool.id)).unwrap();
        assert_eq!(parameters(tool.id)["additionalProperties"], false);
    }
    assert_eq!(HUB_TOOLS.iter().filter(|tool| !tool.effect).count(), 4);
    let preset = conductor_preset();
    assert_eq!(preset.tools.len(), HUB_TOOLS.len());
    assert!(preset.tools.len() <= crate::domain::stardust::workbench::MAX_CHAT_TOOLS);
    for function in [
        "hub_list_plugins",
        "hub_read_task",
        "hub_answer",
        "hub_read_diff",
        "hub_merge",
    ] {
        assert!(
            preset.system_prompt.contains(function),
            "the conductor prompt names {function}"
        );
    }
}
