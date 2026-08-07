use std::pin::Pin;

use futures::{stream, Stream, StreamExt};
use reqwest::Client as HttpClient;
use serde_json::{json, Value};

use crate::Result;

/// OpenAI-compatible HTTP client. All AI models accessed via the same API surface.
#[derive(Clone)]
pub struct OpenAiCompatClient {
    client: HttpClient,
    base_url: String,
    api_key: String,
    max_tokens: u32,
    temperature: f64,
}

impl OpenAiCompatClient {
    pub fn new(
        base_url: String,
        api_key: String,
        timeout_seconds: u32,
        max_tokens: u32,
        temperature: f64,
    ) -> Self {
        let client = HttpClient::builder()
            .timeout(std::time::Duration::from_secs(timeout_seconds as u64))
            .build()
            .expect("Failed to build HTTP client");
        Self {
            client,
            base_url: base_url.trim_end_matches('/').to_string(),
            api_key,
            max_tokens,
            temperature,
        }
    }

    fn endpoint(&self) -> String {
        format!("{}/chat/completions", self.base_url)
    }

    // ── Non-streaming chat ─────────────────────────────────────

    pub async fn chat(
        &self,
        model: &str,
        system_prompt: &str,
        user_prompt: &str,
    ) -> Result<String> {
        let body = json!({
            "model": model,
            "messages": [
                {"role": "system", "content": system_prompt},
                {"role": "user", "content": user_prompt}
            ],
            "max_tokens": self.max_tokens,
            "temperature": self.temperature,
        });
        let resp = self
            .client
            .post(self.endpoint())
            .header("Authorization", format!("Bearer {}", self.api_key))
            .json(&body)
            .send()
            .await?;
        let data: Value = resp.json().await?;
        Ok(extract_text(&data))
    }

    // ── Agent chat (with tool support) ─────────────────────────

    pub async fn chat_agent(
        &self,
        model: &str,
        system_prompt: &str,
        messages: &[Value],
        tools: Option<&[Value]>,
        max_tokens_override: Option<u32>,
    ) -> Result<Value> {
        self.chat_agent_with_tool_choice(
            model,
            system_prompt,
            messages,
            tools,
            None,
            max_tokens_override,
        )
        .await
    }

    pub async fn chat_agent_with_tool_choice(
        &self,
        model: &str,
        system_prompt: &str,
        messages: &[Value],
        tools: Option<&[Value]>,
        tool_choice: Option<&Value>,
        max_tokens_override: Option<u32>,
    ) -> Result<Value> {
        let mut full_messages = vec![json!({"role": "system", "content": system_prompt})];
        full_messages.extend(messages.iter().cloned());

        let mut body = json!({
            "model": model,
            "messages": full_messages,
            "max_tokens": max_tokens_override.unwrap_or(self.max_tokens),
            "temperature": self.temperature,
        });
        if let Some(tools) = tools {
            body["tools"] = json!(tools);
        }
        if let Some(tool_choice) = tool_choice {
            body["tool_choice"] = tool_choice.clone();
        }

        let resp = self
            .client
            .post(self.endpoint())
            .header("Authorization", format!("Bearer {}", self.api_key))
            .json(&body)
            .send()
            .await?;

        Ok(resp.json().await?)
    }

    // ── Streaming chat ─────────────────────────────────────────

    pub async fn chat_agent_stream(
        &self,
        model: &str,
        system_prompt: &str,
        messages: &[Value],
    ) -> Result<Pin<Box<dyn Stream<Item = Result<String>> + Send>>> {
        let mut full_messages = vec![json!({"role": "system", "content": system_prompt})];
        full_messages.extend(messages.iter().cloned());

        let body = json!({
            "model": model,
            "messages": full_messages,
            "max_tokens": self.max_tokens,
            "temperature": self.temperature,
            "stream": true,
        });

        let resp = self
            .client
            .post(self.endpoint())
            .header("Authorization", format!("Bearer {}", self.api_key))
            .json(&body)
            .send()
            .await?;

        let stream = resp
            .bytes_stream()
            .map(|chunk| -> Result<Vec<u8>> {
                match chunk {
                    Ok(b) => Ok(b.to_vec()),
                    Err(e) => Err(crate::AppError::Api(format!(
                        "Stream connection error: {}",
                        e
                    ))),
                }
            })
            .map(|bytes_result| -> Result<Vec<String>> {
                let bytes = bytes_result?;
                let text = String::from_utf8_lossy(&bytes).to_string();
                let mut tokens = Vec::new();
                for line in text.lines() {
                    let line = line.trim();
                    if line.is_empty() {
                        continue;
                    }
                    let data = if let Some(d) = line.strip_prefix("data: ") {
                        d
                    } else if line.starts_with("data:") {
                        &line[5..].trim()
                    } else {
                        continue;
                    };
                    if data == "[DONE]" {
                        break;
                    }
                    if let Ok(parsed) = serde_json::from_str::<Value>(data) {
                        if let Some(content) = parsed["choices"][0]["delta"]["content"].as_str() {
                            tokens.push(content.to_string());
                        }
                    }
                }
                Ok(tokens)
            })
            .map(|tokens_result| -> Vec<crate::Result<String>> {
                match tokens_result {
                    Ok(tokens) => tokens.into_iter().map(Ok).collect(),
                    Err(e) => vec![Err(e)],
                }
            })
            .flat_map(|results| stream::iter(results));

        Ok(Box::pin(stream))
    }

    // ── Vision chat ────────────────────────────────────────────

    pub async fn chat_vision(
        &self,
        model: &str,
        system_prompt: &str,
        user_text: &str,
        image_paths: &[String],
    ) -> Result<String> {
        let mut content: Vec<Value> = vec![json!({"type": "text", "text": user_text})];
        for path in image_paths {
            let mime = mime_from_path(path);
            let data = encode_image(path)?;
            content.push(json!({
                "type": "image_url",
                "image_url": {
                    "url": format!("data:image/{};base64,{}", mime, data)
                }
            }));
        }

        let body = json!({
            "model": model,
            "messages": [
                {"role": "system", "content": system_prompt},
                {"role": "user", "content": content}
            ],
            "max_tokens": self.max_tokens,
            "temperature": 0.2,
        });

        let resp = self
            .client
            .post(self.endpoint())
            .header("Authorization", format!("Bearer {}", self.api_key))
            .json(&body)
            .send()
            .await?;
        let data: Value = resp.json().await?;
        Ok(extract_text(&data))
    }

    // ── Embeddings ─────────────────────────────────────────────

    pub async fn embeddings(&self, model: &str, input: &str) -> Result<Vec<f32>> {
        let endpoint = format!("{}/embeddings", self.base_url);
        let body = json!({
            "model": model,
            "input": input,
        });
        let resp = self
            .client
            .post(&endpoint)
            .header("Authorization", format!("Bearer {}", self.api_key))
            .json(&body)
            .send()
            .await?;
        let data: Value = resp.json().await?;

        let embedding_val = &data["data"][0]["embedding"];
        if let Some(arr) = embedding_val.as_array() {
            let vec: Vec<f32> = arr
                .iter()
                .filter_map(|v| v.as_f64().map(|f| f as f32))
                .collect();
            Ok(vec)
        } else {
            Err(crate::AppError::Api(format!(
                "Failed to parse embedding from response: {:?}",
                data
            )))
        }
    }

    /// Embed multiple inputs in a single OpenAI-compatible request. Returns
    /// one vector per input, in the same order (results are re-ordered by the
    /// response `index` field defensively).
    pub async fn embeddings_batch(&self, model: &str, inputs: &[&str]) -> Result<Vec<Vec<f32>>> {
        if inputs.is_empty() {
            return Ok(Vec::new());
        }
        let endpoint = format!("{}/embeddings", self.base_url);
        let body = json!({
            "model": model,
            "input": inputs,
        });
        let resp = self
            .client
            .post(&endpoint)
            .header("Authorization", format!("Bearer {}", self.api_key))
            .json(&body)
            .send()
            .await?;
        let data: Value = resp.json().await?;
        parse_embeddings_batch_response(&data, inputs.len())
    }

    pub fn base_url(&self) -> &str {
        &self.base_url
    }
    pub fn api_key(&self) -> &str {
        &self.api_key
    }
    pub fn temperature(&self) -> f64 {
        self.temperature
    }
}

// ── Helpers ─────────────────────────────────────────────────────

fn parse_embeddings_batch_response(data: &Value, expected_len: usize) -> Result<Vec<Vec<f32>>> {
    let items = data["data"].as_array().ok_or_else(|| {
        crate::AppError::Api("Batch embeddings response has no data array".into())
    })?;
    if items.len() != expected_len {
        return Err(crate::AppError::Api(format!(
            "Batch embeddings response count mismatch: expected {expected_len}, got {}",
            items.len()
        )));
    }

    let mut ordered: Vec<Option<Vec<f32>>> = vec![None; expected_len];
    for (position, item) in items.iter().enumerate() {
        let index = match item["index"].as_u64() {
            Some(raw) => usize::try_from(raw).map_err(|_| {
                crate::AppError::Api(format!(
                    "Batch embeddings response index {raw} does not fit this platform"
                ))
            })?,
            None => position,
        };
        if index >= expected_len {
            return Err(crate::AppError::Api(format!(
                "Batch embeddings response index {index} is outside 0..{expected_len}"
            )));
        }

        let values = item["embedding"].as_array().ok_or_else(|| {
            crate::AppError::Api(format!(
                "Batch embeddings response item {position} has no embedding array"
            ))
        })?;
        if values.is_empty() {
            return Err(crate::AppError::Api(format!(
                "Batch embeddings response item {position} has an empty embedding"
            )));
        }
        let mut embedding = Vec::with_capacity(values.len());
        for value in values {
            let component = value.as_f64().ok_or_else(|| {
                crate::AppError::Api(format!(
                    "Batch embeddings response item {position} contains a non-numeric component"
                ))
            })? as f32;
            if !component.is_finite() {
                return Err(crate::AppError::Api(format!(
                    "Batch embeddings response item {position} contains a non-finite component"
                )));
            }
            embedding.push(component);
        }

        if ordered[index].replace(embedding).is_some() {
            return Err(crate::AppError::Api(format!(
                "Batch embeddings response contains duplicate index {index}"
            )));
        }
    }

    ordered
        .into_iter()
        .enumerate()
        .map(|(index, embedding)| {
            embedding.ok_or_else(|| {
                crate::AppError::Api(format!(
                    "Batch embeddings response is missing index {index}"
                ))
            })
        })
        .collect()
}

fn extract_text(data: &Value) -> String {
    if let Some(content) = data["choices"][0]["message"]["content"].as_str() {
        return content.trim().to_string();
    }
    if let Some(content) = data["choices"][0]["message"]["content"].as_array() {
        return content
            .iter()
            .filter_map(|b| b["text"].as_str())
            .collect::<Vec<_>>()
            .join("");
    }
    if data["choices"].as_array().map_or(true, |a| a.is_empty()) {
        return "[empty response]".to_string();
    }
    "[no final answer returned]".to_string()
}

fn mime_from_path(path: &str) -> &str {
    let lower = path.to_lowercase();
    if lower.ends_with(".png") {
        "png"
    } else if lower.ends_with(".jpg") || lower.ends_with(".jpeg") {
        "jpeg"
    } else if lower.ends_with(".gif") {
        "gif"
    } else if lower.ends_with(".webp") {
        "webp"
    } else if lower.ends_with(".bmp") {
        "bmp"
    } else {
        "png"
    }
}

fn encode_image(path: &str) -> Result<String> {
    let data = std::fs::read(path)?;
    Ok(base64::Engine::encode(
        &base64::engine::general_purpose::STANDARD,
        &data,
    ))
}

#[cfg(test)]
mod tests {
    use super::parse_embeddings_batch_response;
    use serde_json::json;

    #[test]
    fn batch_embeddings_are_reordered_by_response_index() {
        let response = json!({
            "data": [
                {"index": 1, "embedding": [2.0, 2.5]},
                {"index": 0, "embedding": [1.0, 1.5]}
            ]
        });

        let parsed = parse_embeddings_batch_response(&response, 2).expect("valid response");
        assert_eq!(parsed, vec![vec![1.0, 1.5], vec![2.0, 2.5]]);
    }

    #[test]
    fn batch_embeddings_reject_count_mismatch() {
        let response = json!({
            "data": [{"index": 0, "embedding": [1.0]}]
        });

        let error = parse_embeddings_batch_response(&response, 2).unwrap_err();
        assert!(error.to_string().contains("count mismatch"));
    }

    #[test]
    fn batch_embeddings_reject_duplicate_indices() {
        let response = json!({
            "data": [
                {"index": 0, "embedding": [1.0]},
                {"index": 0, "embedding": [2.0]}
            ]
        });

        let error = parse_embeddings_batch_response(&response, 2).unwrap_err();
        assert!(error.to_string().contains("duplicate index"));
    }

    #[test]
    fn batch_embeddings_reject_malformed_vectors() {
        let response = json!({
            "data": [{"index": 0, "embedding": [1.0, "bad"]}]
        });

        let error = parse_embeddings_batch_response(&response, 1).unwrap_err();
        assert!(error.to_string().contains("non-numeric"));
    }
}
