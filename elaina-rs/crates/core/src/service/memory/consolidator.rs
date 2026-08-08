use serde_json::Value;

use crate::domain::memory::rules::{clamp_intimacy, normalize_mood, sanitize_memory_key};
use crate::infra::database::MemoryRepo;
use crate::infra::providers::openai_compat_client::OpenAiCompatClient;
use crate::Result;

const CONSOLIDATION_SYSTEM_PROMPT: &str = r##"You are a memory consolidation assistant for the character Elaina (イレイナ), the Ashen Witch.
Analyze the following exchange between the user and Elaina.

Output ONLY a valid JSON object (no markdown fences, no extra text) with these fields:
{
  "intimacy_delta": -5 to +5 integer,
  "mood": one of "Happy"/"Teasing"/"Sulking"/"Proud"/"Normal",
  "facts": [{"key": "fact_key", "value": "fact value", "confidence": 0.0-1.0}],
  "milestone": "optional milestone summary or null",
  "new_lore": {"key": "comma,separated,triggers", "value": "lore entry content"} or null
}"##;

#[derive(Debug, Default)]
pub struct MemoryConsolidationResult {
    pub mood: String,
    pub intimacy: f64,
    pub intimacy_level: String,
    pub facts_count: usize,
    pub new_lore: Option<Value>,
}

/// Analyze a dialogue exchange via LLM and persist the derived memory updates.
pub async fn consolidate_memory_exchange(
    repo: &dyn MemoryRepo,
    client: &OpenAiCompatClient,
    model: &str,
    thinking_mode: Option<&str>,
    user_input: &str,
    ja_text: &str,
    zh_text: &str,
    session_id: &str,
) -> Result<MemoryConsolidationResult> {
    // 1. Insert both dialogue turns
    let state = repo.get_character_state("mood")?;
    let current_mood = state
        .as_ref()
        .map(|s| s.val_text.as_str())
        .unwrap_or("Normal");
    repo.add_dialogue_turn("user", user_input, "", current_mood, session_id)?;
    repo.add_dialogue_turn("elaina", zh_text, ja_text, current_mood, session_id)?;

    // 2. Read current intimacy
    let intimacy_state = repo.get_character_state("intimacy")?;
    let current_intimacy = intimacy_state.as_ref().map(|s| s.val_num).unwrap_or(20.0);

    // 2b. Skip the extraction LLM call for contentless turns. The dialogue
    // turns are already recorded above, so short-term history is unaffected;
    // only the (costly) consolidation inference is skipped. The predicate is
    // conservative — anything beyond a single filler token still consolidates.
    if is_trivial_exchange(user_input, ja_text, zh_text) {
        return Ok(MemoryConsolidationResult {
            mood: current_mood.to_string(),
            intimacy: current_intimacy,
            intimacy_level: crate::domain::memory::rules::classify_intimacy_level(current_intimacy)
                .to_string(),
            facts_count: 0,
            new_lore: None,
        });
    }

    // 3. Build consolidation prompt
    let user_prompt = format!(
        "User: {}\nElaina (ZH): {}\nElaina (JA): {}\n\nCurrent intimacy: {:.1}/100\nCurrent mood: {}",
        user_input, zh_text, ja_text, current_intimacy, current_mood
    );

    // 4. Call LLM
    let raw = client
        .chat_with_thinking(
            model,
            CONSOLIDATION_SYSTEM_PROMPT,
            &user_prompt,
            thinking_mode,
        )
        .await?;
    let data = crate::service::dialogue::json_parser::extract_json(&raw)?;

    // 5. Apply results
    let delta = data["intimacy_delta"].as_f64().unwrap_or(0.0) as f64;
    let new_intimacy = clamp_intimacy(current_intimacy + delta);
    let new_level = crate::domain::memory::rules::classify_intimacy_level(new_intimacy);

    repo.set_character_state("intimacy", new_level, new_intimacy)?;

    let mood = normalize_mood(data["mood"].as_str().unwrap_or("Normal"));
    repo.set_character_state("mood", &mood, 0.0)?;

    let mut facts_count = 0;
    if let Some(facts) = data["facts"].as_array() {
        for fact in facts {
            if let (Some(key), Some(value)) = (fact["key"].as_str(), fact["value"].as_str()) {
                let sk = sanitize_memory_key(key);
                if !sk.is_empty() {
                    let confidence = fact["confidence"].as_f64().unwrap_or(0.8);
                    repo.upsert_user_fact(&sk, value, confidence)?;
                    facts_count += 1;
                }
            }
        }
    }

    if let Some(milestone) = data["milestone"].as_str() {
        if !milestone.is_empty() {
            repo.add_episodic_milestone("user_interaction", milestone)?;
        }
    }

    let new_lore = if data["new_lore"].is_object() && !data["new_lore"].is_null() {
        let lore_obj = &data["new_lore"];
        if let (Some(key), Some(value)) = (lore_obj["key"].as_str(), lore_obj["value"].as_str()) {
            if !key.trim().is_empty() && !value.trim().is_empty() {
                let _ = repo.add_lore_entry(
                    key,
                    value,
                    true,
                    "consolidation",
                    "",
                    50,
                    "in_context",
                    5,
                    "global",
                    "substring",
                    false,
                );
            }
        }
        Some(lore_obj.clone())
    } else {
        None
    };

    Ok(MemoryConsolidationResult {
        mood,
        intimacy: new_intimacy,
        intimacy_level: new_level.to_string(),
        facts_count,
        new_lore,
    })
}

/// Low-information filler messages whose ENTIRE content carries nothing worth
/// consolidating. Kept intentionally small and conservative.
const TRIVIAL_FILLERS: &[&str] = &[
    "嗯",
    "嗯嗯",
    "哦",
    "噢",
    "哦哦",
    "好",
    "好的",
    "好吧",
    "行",
    "可以",
    "ok",
    "okay",
    "k",
    "hmm",
    "hm",
    "哈哈",
    "哈哈哈",
    "呵呵",
    "hhh",
    "はい",
    "うん",
    "ええ",
    "そう",
];

/// True only when every part of the exchange is empty or an explicit
/// low-information filler. Punctuation and emoji are intentionally retained:
/// they may carry emotion, and a substantive assistant reply may introduce a
/// milestone or lore even when the user's acknowledgement was short.
fn is_trivial_exchange(user_input: &str, ja_text: &str, zh_text: &str) -> bool {
    [user_input, ja_text, zh_text]
        .into_iter()
        .all(is_low_information_filler)
}

fn is_low_information_filler(text: &str) -> bool {
    let normalized = text.trim().to_lowercase();
    normalized.is_empty() || TRIVIAL_FILLERS.contains(&normalized.as_str())
}

#[cfg(test)]
mod tests {
    use super::{consolidate_memory_exchange, is_trivial_exchange};
    use crate::infra::database::sqlite_memory::SQLiteMemoryRepository;
    use crate::infra::database::MemoryRepo;
    use crate::infra::providers::openai_compat_client::OpenAiCompatClient;

    #[test]
    fn trivial_inputs_are_skipped() {
        for exchange in [
            ("", "", ""),
            ("   ", "", " "),
            ("嗯", "うん", "嗯"),
            ("OK", "はい", "好的"),
        ] {
            assert!(
                is_trivial_exchange(exchange.0, exchange.1, exchange.2),
                "expected trivial: {exchange:?}"
            );
        }
    }

    #[test]
    fn substantive_inputs_are_kept() {
        for exchange in [
            ("😊", "", ""),
            ("!!!", "", ""),
            ("嗯", "", "我们明天去旅行吧"),
            ("我25岁", "", ""),
            ("我喜欢红茶", "", ""),
            ("帮我查天气", "", ""),
            ("who are you", "", ""),
            ("嗯，我今天很累", "", ""),
        ] {
            assert!(
                !is_trivial_exchange(exchange.0, exchange.1, exchange.2),
                "expected substantive: {exchange:?}"
            );
        }
    }

    #[tokio::test]
    async fn trivial_exchange_records_turns_and_preserves_state_without_network() {
        let repo = SQLiteMemoryRepository::new_in_memory().expect("in-memory repository");
        repo.set_character_state("mood", "Happy", 0.0)
            .expect("seed mood");
        repo.set_character_state("intimacy", "companion", 42.0)
            .expect("seed intimacy");
        let client =
            OpenAiCompatClient::new("http://127.0.0.1:1".into(), "unused".into(), 1, 16, 0.0);

        let result = consolidate_memory_exchange(
            &repo,
            &client,
            "unused-model",
            None,
            "嗯",
            "うん",
            "嗯",
            "trivial-test",
        )
        .await
        .expect("trivial exchange should not call the network");

        assert_eq!(result.mood, "Happy");
        assert_eq!(result.intimacy, 42.0);
        assert_eq!(result.facts_count, 0);
        let turns = repo
            .get_recent_dialogue_turns(10, "trivial-test")
            .expect("dialogue turns");
        assert_eq!(turns.len(), 2);
        assert_eq!(turns[0].sender, "user");
        assert_eq!(turns[1].sender, "elaina");
    }
}
