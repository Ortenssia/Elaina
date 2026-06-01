use serde_json::Value;

use crate::infra::database::MemoryRepo;
use crate::domain::memory::rules::sanitize_memory_key;
use crate::service::providers::openai_compat_client::OpenAiCompatClient;
use crate::Result;

const MAINTENANCE_SYSTEM_PROMPT: &str = r##"You are a memory librarian for Elaina, the Ashen Witch.
Review the following memory snapshot. Output ONLY a valid JSON object (no markdown):

{
  "summary": "Chinese maintenance report string",
  "suggested_cleanup": [{"area": "turns|facts|milestones|lore", "keyword": "match text", "reason": "reason"}],
  "facts_to_upsert": [{"key": "key", "value": "value", "confidence": 0.8}],
  "milestones_to_add": [{"summary": "important milestone description"}]
}"##;

pub async fn run_memory_maintenance(
    repo: &dyn MemoryRepo,
    client: &OpenAiCompatClient,
    model: &str,
    apply_safe_updates: bool,
) -> Result<Value> {
    let snapshot = repo.get_memory_snapshot(80)?;
    let user_prompt = format!(
        "Memory snapshot:\n{}",
        serde_json::to_string_pretty(&snapshot).unwrap_or_default()
    );

    let raw = client
        .chat(model, MAINTENANCE_SYSTEM_PROMPT, &user_prompt)
        .await?;
    let data = crate::service::dialogue::json_parser::extract_json(&raw)?;

    let mut applied = serde_json::json!({"facts": 0, "milestones": 0});

    if apply_safe_updates {
        if let Some(facts) = data["facts_to_upsert"].as_array() {
            let mut count = 0;
            for fact in facts.iter().take(10) {
                if let (Some(key), Some(value)) = (fact["key"].as_str(), fact["value"].as_str()) {
                    let confidence = fact["confidence"].as_f64().unwrap_or(0.8);
                    if confidence < 0.75 {
                        continue;
                    }
                    let sk = sanitize_memory_key(key);
                    if !sk.is_empty() {
                        repo.upsert_user_fact(&sk, value, confidence)?;
                        count += 1;
                    }
                }
            }
            applied["facts"] = serde_json::json!(count);
        }

        if let Some(milestones) = data["milestones_to_add"].as_array() {
            let mut count = 0;
            for m in milestones.iter().take(5) {
                if let Some(summary) = m["summary"].as_str() {
                    if !summary.is_empty() {
                        repo.add_episodic_milestone("memory_maintenance", summary)?;
                        count += 1;
                    }
                }
            }
            applied["milestones"] = serde_json::json!(count);
        }
    }

    Ok(serde_json::json!({
        "summary": data["summary"],
        "applied": applied,
        "suggested_cleanup": data["suggested_cleanup"],
    }))
}
