//! Quick Ask's existing create/send workflow against disposable storage and
//! the Workbench loopback provider; no separate chat backend is introduced.
use super::stardust_workbench::{answer, command, rejected_chat, send, settled, write, Server};
use crate::domain::stardust::workbench::{ChatPurpose, ChatResponseStatus, ChatTopic};
use crate::domain::stardust::workspaces::AssistantCatalog;
use crate::infra::loader::config::{load_runtime_config, RuntimeConfig};
use crate::interface::command::CommandKind;
use crate::runtime::AppRuntime;
use crate::{AppError, Result};
use serde_json::{json, Value};
use std::path::Path;

const ASSISTANT: &str = "quick-ask-fixture";
const PROVIDER: &str = "quick-ask-fixture";

fn require(ok: bool, message: &str) -> Result<()> {
    if ok {
        Ok(())
    } else {
        Err(AppError::Other(format!("Quick Ask fixture: {message}")))
    }
}

async fn catalog(runtime: &AppRuntime) -> Result<AssistantCatalog> {
    Ok(serde_json::from_value(
        command(
            runtime,
            CommandKind::SettingsRead,
            json!({"scope":"stardust_assistants"}),
        )
        .await?,
    )?)
}

async fn run_inner(
    runtime: &AppRuntime,
    baseline: &RuntimeConfig,
    topics: &mut Vec<String>,
    assistant_added: &mut bool,
) -> Result<Value> {
    let mut server = Server::new().await?;
    let original = catalog(runtime).await?;
    require(
        !original
            .assistants
            .iter()
            .any(|assistant| assistant.id == ASSISTANT),
        "fixture assistant already exists",
    )?;
    write(
        runtime,
        json!({"action":"upsert_provider_config", "provider_id":PROVIDER,
        "expected_provider":null, "provider":{"base_url":server.base_url,
            "api_key":"local-fixture-only", "timeout_seconds":5, "max_tokens":512}}),
    )
    .await?;
    let mut next = original.clone();
    let mut chosen = original.assistants[0].clone();
    chosen.id = ASSISTANT.into();
    chosen.name = "Quick Ask fixture".into();
    chosen.revision = 1;
    chosen.settings = serde_json::from_value(json!({
        "models":[{"provider":PROVIDER,"model":"quick-a"},{"provider":PROVIDER,"model":"quick-b"}],
        "systemPrompt":"QUICK_ASK_SYSTEM_1", "maxContextMessages":14
    }))?;
    next.assistants.push(chosen);
    let saved = write(runtime, json!({
        "action":"stardust_assistants_save", "catalog":next, "expected_revision":original.revision
    })).await?;
    *assistant_added = true;
    let mut saved: AssistantCatalog = serde_json::from_value(saved)?;
    let mut settings = baseline.stardust.clone();
    settings.workbench.quick_ask.assistant_id = ASSISTANT.into();
    write(
        runtime,
        json!({"action":"save_stardust_config", "stardust":settings,
        "expected_stardust":baseline.stardust}),
    )
    .await?;
    require(
        runtime
            .current_runtime_config()
            .stardust
            .workbench
            .quick_ask
            .assistant_id
            == ASSISTANT,
        "chosen assistant setting was not published",
    )?;

    let mut completed = Vec::new();
    for (index, input) in ["First quick question", "Second quick question"]
        .into_iter()
        .enumerate()
    {
        let assistant = saved.find(ASSISTANT)?.clone();
        // A stale assistant revision must not create even an empty topic.
        rejected_chat(
            runtime,
            json!({"action":"stardust_chat_create", "purpose":"chat",
            "title":"Rejected quick question", "assistant_id":ASSISTANT,
            "assistant_revision":assistant.revision + 1}),
        )
        .await?;
        let topic: ChatTopic = serde_json::from_value(
            write(
                runtime,
                json!({
                    "action":"stardust_chat_create", "purpose":"chat", "title":input,
                    "assistant_id":ASSISTANT, "assistant_revision":assistant.revision
                }),
            )
            .await?,
        )?;
        topics.push(topic.id.clone());
        require(
            topic.assistant_id == ASSISTANT
                && topic.purpose == ChatPurpose::Chat
                && serde_json::to_value(&topic.settings)?
                    == serde_json::to_value(&assistant.settings)?,
            "topic did not capture the chosen assistant's current defaults",
        )?;
        let accepted = send(
            runtime,
            &topic.id,
            input,
            serde_json::to_value(&topic.settings.models)?,
            Value::Null,
        )
        .await?;
        require(
            accepted.topic_id == topic.id
                && accepted.topic.exchanges.len() == 1
                && accepted.topic.exchanges[0].input == input
                && accepted.response_ids.len() == assistant.settings.models.len()
                && accepted.topic.exchanges[0]
                    .responses
                    .iter()
                    .all(|response| response.status == ChatResponseStatus::Queued),
            "send did not return the persisted queued acceptance",
        )?;
        for _ in &assistant.settings.models {
            let request = server.next().await?;
            require(
                request.body["stream"] == true
                    && request.body["messages"].as_array().map(Vec::len) == Some(2)
                    && request.body["messages"][0]["content"] == assistant.settings.system_prompt
                    && request.body["messages"][1]["content"] == input,
                "request lost streaming/defaults or included another question's context",
            )?;
            let model = request.body["model"]
                .as_str()
                .unwrap_or_default()
                .to_string();
            require(
                assistant
                    .settings
                    .models
                    .iter()
                    .any(|route| route.model == model),
                "request used a model outside the captured assistant defaults",
            )?;
            answer(request, &format!("answer-{index}-{model}")).await?;
        }
        let done = settled(runtime, &topic.id).await?;
        require(
            done.exchanges.len() == 1
                && done.exchanges[0].input == input
                && done.exchanges[0].responses.len() == assistant.settings.models.len()
                && done.exchanges[0].responses.iter().all(|response| {
                    response.status == ChatResponseStatus::Completed
                        && response.seq > 0
                        && response.text == format!("answer-{index}-{}", response.route.model)
                }),
            "streamed answers did not persist with their identities",
        )?;
        require(
            serde_json::to_value(catalog(runtime).await?)? == serde_json::to_value(&saved)?,
            "creating or sending a quick question changed the shared catalog",
        )?;
        completed.push(done);
        if index == 0 {
            // Editing defaults affects the next question while the first keeps
            // the snapshot it captured. The shared selected assistant stays put.
            let old_revision = saved.revision;
            let assistant = saved
                .assistants
                .iter_mut()
                .find(|assistant| assistant.id == ASSISTANT)
                .unwrap();
            assistant.settings.system_prompt = "QUICK_ASK_SYSTEM_2".into();
            assistant.settings.models.remove(0);
            saved = serde_json::from_value(write(runtime, json!({
                "action":"stardust_assistants_save", "catalog":saved, "expected_revision":old_revision
            })).await?)?;
        }
    }
    require(
        topics.len() == 2 && topics[0] != topics[1],
        "questions reused the same topic",
    )?;
    for topic in &completed {
        let reopened = runtime.stardust.workbench_store()?.get_topic(&topic.id)?;
        require(
            serde_json::to_value(reopened)? == serde_json::to_value(topic)?,
            "persisted topic changed on reopen",
        )?;
    }
    require(
        catalog(runtime).await?.selected_id == original.selected_id,
        "Quick Ask changed the globally selected assistant",
    )?;
    Ok(json!({"runtime_create_send_path":true, "distinct_topics":2,
        "assistant_revision_checked":true, "current_assistant_defaults_captured":true,
        "persisted_queued_acceptance":true, "loopback_streamed_answers":3,
        "question_context_isolated":true, "persisted_reopen":true,
        "previous_topic_defaults_preserved":true, "global_catalog_selection_unchanged":true}))
}

pub async fn run(runtime: &AppRuntime, root: &Path) -> Result<Value> {
    let baseline = load_runtime_config(&root.join("Config"))?;
    let mut topics = Vec::new();
    let mut assistant_added = false;
    let result = run_inner(runtime, &baseline, &mut topics, &mut assistant_added).await;
    let restored = async {
        for id in topics {
            runtime.stardust.workbench_chat()?.delete_topic(&id)?;
        }
        if assistant_added {
            let mut current = catalog(runtime).await?;
            current
                .assistants
                .retain(|assistant| assistant.id != ASSISTANT);
            write(
                runtime,
                json!({"action":"stardust_assistants_save", "catalog":current,
                "expected_revision":current.revision}),
            )
            .await?;
        }
        write(
            runtime,
            json!({"action":"save_stardust_config", "stardust":baseline.stardust}),
        )
        .await?;
        write(
            runtime,
            json!({"action":"save_runtime_config", "config":baseline}),
        )
        .await?;
        Ok::<(), AppError>(())
    }
    .await;
    match (result, restored) {
        (Ok(report), Ok(())) => Ok(report),
        (Err(error), Ok(())) | (Ok(_), Err(error)) => Err(error),
        (Err(error), Err(restore)) => Err(AppError::Other(format!(
            "{error}; fixture restoration failed: {restore}"
        ))),
    }
}
