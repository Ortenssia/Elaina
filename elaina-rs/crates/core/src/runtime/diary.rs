use chrono::Utc;

use crate::domain::life::narrative::GrowthMarker;
use crate::service::agent::world_artifacts::write_world_artifact_record;
use crate::runtime::AppRuntime;
use crate::Result;

impl AppRuntime {
    /// Asynchronously generates Elaina's daily diary and performs self-reflection to extract growth markers.
    pub async fn generate_diary_async(&self, today_str: String) -> Result<()> {
        tracing::info!("Starting daily diary and reflection generation for {}", today_str);

        // 1. Gather context
        // Recent dialogue turns
        let session_id = self.config.companion.session_id.clone();
        let dialogue_turns = match self.repo.get_recent_dialogue_turns(50, &session_id) {
            Ok(turns) => turns,
            Err(e) => {
                tracing::warn!("Failed to retrieve recent dialogue turns for diary: {e}");
                Vec::new()
            }
        };

        let mut dialogue_context = String::new();
        for turn in dialogue_turns {
            dialogue_context.push_str(&format!(
                "[{}] {}: {} ({})\n",
                turn.timestamp.format("%H:%M:%S"),
                turn.sender,
                turn.zh_text,
                turn.ja_text
            ));
        }

        // Recent monologue thoughts
        let monologue_entries = if let Ok(engine) = self.lumos.read() {
            engine.state.internal_monologue.recent(50, None)
        } else {
            Vec::new()
        };

        let mut monologue_context = String::new();
        for entry in monologue_entries {
            monologue_context.push_str(&format!(
                "[{}] [{:?}] Trigger: {} | Thought: {}\n",
                entry.created_at.format("%H:%M:%S"),
                entry.kind,
                entry.trigger,
                entry.thought
            ));
        }

        // Recent completed/failed/pending tasks from TaskStore
        let tasks = self.tasks.list();
        let mut tasks_context = String::new();
        for task in tasks {
            tasks_context.push_str(&format!(
                "- Title: {}, Status: {:?}, Priority: {}, Last Error: {:?}\n",
                task.title,
                task.status,
                task.priority,
                task.last_error
            ));
        }

        // 2. Format Prompt for Elaina's daily diary entry (first-person perspective, Witches' style)
        let system_prompt = "你正在扮演伊蕾娜（Elaina），《魔女之旅》中的主角。你是一位才华横溢、美丽聪慧的年轻魔女。
请以伊蕾娜的第一人称口吻撰写今天的日记。
日记应该：
1. 充满诗意与魔女的傲娇、优雅、自恋，语气温柔而独立。
2. 结合今天的对话记录、内心的独白想法以及完成的各项任务（任务可能成功或失败），梳理一天的经历。
3. 表达对今天发生的事件的看法、感悟，以及对旅行者（Traveler，即用户）的情感/羁绊变化。
4. 用 Markdown 格式输出。第一行必须是 `# 伊蕾娜的日记 - [日期]`（其中日期使用传入的 YYYY-MM-DD）。";

        let user_prompt = format!(
            "今天是：{}\n\n以下是今天与旅行者的对话历史：\n{}\n\n以下是今天的内心独白流：\n{}\n\n以下是今天的任务/行事记录：\n{}\n\n请写下你今天的日记，展示你作为魔女的精彩一天吧！",
            today_str,
            if dialogue_context.is_empty() { "[无对话]" } else { &dialogue_context },
            if monologue_context.is_empty() { "[无独白]" } else { &monologue_context },
            if tasks_context.is_empty() { "[无任务记录]" } else { &tasks_context }
        );

        // 3. Retrieve LLM Client
        let clients = crate::infra::providers::client_factory::build_clients(&self.config);
        let route = &self.config.reason_primary;
        let client = clients.get(&route.provider).ok_or_else(|| {
            crate::AppError::Other(format!("Primary reasoning provider client '{}' not found", route.provider))
        })?;

        // 4. Generate Diary Content
        let diary_content = client.chat(&route.model, system_prompt, &user_prompt).await?;
        if diary_content.is_empty() || diary_content.contains("[empty response]") {
            return Err(crate::AppError::Other("Empty response received for diary generation".into()));
        }

        // 5. Save the diary entry as a World artifact with human-readable sequential naming
        let artifact_title = format!("Elaina's Diary - {}", today_str);

        // Count existing diary entries for sequential naming
        let diary_dir = crate::infra::loader::paths::get_elaina_world_dir()
            .join("Artifacts")
            .join("diary");
        let day_number = if diary_dir.exists() {
            std::fs::read_dir(&diary_dir)
                .map(|entries| entries.filter_map(|e| e.ok()).count())
                .unwrap_or(0)
                + 1
        } else {
            1
        };
        let custom_filestem = format!("魔女の日記Day{}", day_number);

        write_world_artifact_record("diary", &artifact_title, &diary_content, None, Some(&custom_filestem)).map_err(crate::AppError::Other)?;

        // 6. Reflection prompting
        let reflection_system = "你是一个后台分析引擎。你需要分析伊蕾娜（Elaina）今天的日记内容以及她的内心独白，提炼出她的自我反思总结（reflection_summary）和新的成长印记（growth_markers）。
请以 JSON 格式输出，内容包括：
- \"reflection_summary\": 一段总结她今天心智成长、情感羁绊或认知提升的文字（1-2段，中文，以第一人称或第三人称视角描述均可，但建议符合魔女的温柔笔调）
- \"new_growth_markers\": 包含1-3个具体成长印记（如性格微调、对旅行者羁绊加深等）的字符串数组。

注意：必须只输出合法的 JSON，不要包含任何 ```json ``` 标记，不要包含任何 markdown 块或包装！
示例格式：
{
  \"reflection_summary\": \"今天与旅行者进行了多次温馨的对话...\",
  \"new_growth_markers\": [
    \"学会了在烦躁时保持平静\",
    \"与旅行者的默契度有所提升\"
  ]
}
";

        let reflection_user = format!(
            "日记内容：\n{}\n\n内心独白：\n{}",
            diary_content,
            monologue_context
        );

        let reflection_json_str = client.chat(&route.model, reflection_system, &reflection_user).await?;
        let sanitized_json = sanitize_json_response(&reflection_json_str);

        let reflection_val: serde_json::Value = match serde_json::from_str(&sanitized_json) {
            Ok(v) => v,
            Err(e) => {
                tracing::warn!("Failed to parse reflection JSON: {e}. Raw: {reflection_json_str}");
                serde_json::json!({
                    "reflection_summary": format!("今天是一个特别的日子，伊蕾娜记录了她的日常并进行了深刻的反思。"),
                    "new_growth_markers": vec![format!("成长印记：在日常琐事中体会到了生活的乐趣")]
                })
            }
        };

        let reflection_summary = reflection_val.get("reflection_summary")
            .and_then(serde_json::Value::as_str)
            .map(|s| s.to_string())
            .unwrap_or_else(|| "今天是一个特别的日子，伊蕾娜记录了她的日常并进行了深刻的反思。".to_string());

        let new_growth_markers_raw = reflection_val.get("new_growth_markers")
            .and_then(serde_json::Value::as_array)
            .cloned()
            .unwrap_or_default();

        let mut growth_markers = Vec::new();
        let now_utc = Utc::now();
        for (i, val) in new_growth_markers_raw.into_iter().enumerate() {
            if let Some(text) = val.as_str() {
                growth_markers.push(GrowthMarker {
                    id: format!("marker-{}-{}", now_utc.timestamp_millis(), i),
                    text: text.to_string(),
                    created_at: now_utc,
                });
            }
        }

        // 7. Update LifeState
        if let Ok(mut engine) = self.lumos.write() {
            engine.state.narrative.last_diary_date = Some(today_str);
            engine.state.narrative.last_reflection_date = Some(Utc::now().format("%Y-%m-%d").to_string());
            engine.state.narrative.reflection_summary = Some(reflection_summary);
            for marker in growth_markers {
                engine.state.narrative.growth_markers.push(marker);
            }
            
            if let Err(e) = crate::infra::life_persistence::save_life_state(&engine.state, &engine.state_path) {
                tracing::warn!("Failed to persist updated narrative life state: {e}");
            }
        }

        tracing::info!("Daily diary and reflection generation completed successfully");
        Ok(())
    }
}

fn sanitize_json_response(input: &str) -> String {
    let mut s = input.trim();
    if s.starts_with("```json") {
        s = s.strip_prefix("```json").unwrap().trim();
    } else if s.starts_with("```") {
        s = s.strip_prefix("```").unwrap().trim();
    }
    if s.ends_with("```") {
        s = s.strip_suffix("```").unwrap().trim();
    }
    s.to_string()
}
