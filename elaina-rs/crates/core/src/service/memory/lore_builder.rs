use serde_json::Value;

use crate::service::providers::openai_compat_client::OpenAiCompatClient;
use crate::Result;

pub async fn generate_lore_from_seed(
    client: &OpenAiCompatClient,
    model: &str,
    seed_word: &str,
) -> Result<Value> {
    let system_prompt = "You are a creative world builder for the anime universe of 'Wandering Witch: The Journey of Elaina'. Output ONLY a valid JSON object.";
    let user_prompt = format!(
        "Generate a lore entry for the term '{}'. Output JSON: {{\"keywords\": \"comma,separated,trigger,words\", \"lore\": \"detailed lore description in Chinese\"}}",
        seed_word
    );
    let raw = client.chat(model, system_prompt, &user_prompt).await?;
    crate::service::dialogue::json_parser::extract_json(&raw)
}

pub async fn extract_lore_from_text(
    client: &OpenAiCompatClient,
    model: &str,
    raw_text: &str,
) -> Result<Value> {
    let system_prompt = "You are an expert lore builder. Extract structured lore from the provided text. Output ONLY a valid JSON object.";
    let user_prompt = format!(
        "Extract lore entries from this text. Output JSON array: [{{\"keywords\": \"triggers\", \"lore\": \"description\"}}]\n\nText:\n{}",
        raw_text
    );
    let raw = client.chat(model, system_prompt, &user_prompt).await?;
    crate::service::dialogue::json_parser::extract_json(&raw)
}
