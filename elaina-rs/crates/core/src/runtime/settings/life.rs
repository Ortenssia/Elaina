use crate::domain::life::internal_monologue::MonologueKind;
use crate::interface::command::AppCommand;
use crate::runtime::ProactiveModeId;
use crate::Result;

use super::super::helpers::*;

impl super::super::AppRuntime {
    fn environment_awareness_snapshot(&self) -> serde_json::Value {
        let env = self
            .lumos
            .read()
            .ok()
            .map(|engine| engine.state.environment.clone())
            .unwrap_or_default();
        let policy = env.policy();
        serde_json::json!({
            "presence": env.presence,
            "last_active_at": env.last_active_at,
            "screen_context": env.screen_context,
            "permission_granted": env.permission_granted,
            "activity_patterns": env.activity_patterns,
            "policy": policy,
        })
    }

    pub(super) fn dispatch_life_read(
        &self,
        scope: &str,
        command: &AppCommand,
    ) -> Option<Result<serde_json::Value>> {
        match scope {
            "proactive_mode" => Some(Ok(serde_json::json!({
                "mode": self.current_proactive_mode(),
            }))),
            "life_state" => Some(self.life_state_snapshot()),
            "life_intents" => {
                let limit = command
                    .payload
                    .get("limit")
                    .and_then(serde_json::Value::as_u64)
                    .unwrap_or(20) as usize;
                Some(self.life_intents_snapshot(limit))
            }
            "internal_monologue" => {
                let limit = command
                    .payload
                    .get("limit")
                    .and_then(serde_json::Value::as_u64)
                    .unwrap_or(20) as usize;
                let kind = command
                    .payload
                    .get("kind")
                    .and_then(serde_json::Value::as_str)
                    .and_then(MonologueKind::from_filter);
                Some(self.internal_monologue_snapshot(limit, kind))
            }
            "life_narrative" => {
                let narrative = self
                    .lumos
                    .read()
                    .ok()
                    .map(|engine| engine.state.narrative.clone())
                    .unwrap_or_default();
                let artifacts_res =
                    crate::service::agent::world_artifacts::build_world_artifact_context(
                        &serde_json::json!({
                            "kind": "diary",
                            "limit": 50
                        }),
                    );
                let diaries = match artifacts_res {
                    Ok(val) => hydrate_diary_artifacts(
                        val.get("artifacts")
                            .and_then(serde_json::Value::as_array)
                            .cloned()
                            .unwrap_or_default(),
                    ),
                    Err(_) => serde_json::json!([]),
                };
                Some(Ok(serde_json::json!({
                    "growth_markers": narrative.growth_markers,
                    "reflection_summary": narrative.reflection_summary,
                    "diaries": diaries
                })))
            }
            "environment_awareness" => Some(Ok(self.environment_awareness_snapshot())),
            "lumos_task_queue" => {
                let queue = self
                    .lumos
                    .read()
                    .ok()
                    .map(|engine| engine.state.lumos_task_queue.summary())
                    .unwrap_or_default();
                Some(Ok(queue))
            }
            _ => None,
        }
    }

    pub(super) async fn dispatch_life_write(
        &self,
        action: &str,
        command: &AppCommand,
    ) -> Option<Result<serde_json::Value>> {
        match action {
            "set_proactive_mode" => {
                let mode = match payload_str(command, "mode") {
                    Ok(value) => value,
                    Err(error) => return Some(Err(error)),
                };
                let Some(mode) = ProactiveModeId::from_wire(mode) else {
                    return Some(Err(crate::AppError::Parse(format!(
                        "Invalid proactive mode: '{mode}'"
                    ))));
                };
                if let Ok(mut guard) = self.proactive_mode.write() {
                    *guard = mode;
                }
                Some(Ok(serde_json::json!({ "mode": mode })))
            }
            "set_environment_permission" => {
                let granted = command
                    .payload
                    .get("granted")
                    .and_then(serde_json::Value::as_bool)
                    .unwrap_or(false);
                let persist_result = self
                    .lumos
                    .write()
                    .map_err(|_| crate::AppError::Other("Lumos state lock poisoned".to_string()))
                    .and_then(|mut engine| {
                        let previous = engine.state.environment.clone();
                        engine.state.environment.permission_granted = granted;
                        if !granted {
                            engine.state.environment.screen_context = None;
                        }
                        engine.persist_state().map_err(|error| {
                            engine.state.environment = previous;
                            crate::AppError::Other(error)
                        })
                    });
                if let Err(error) = persist_result {
                    return Some(Err(error));
                }
                Some(Ok(self.environment_awareness_snapshot()))
            }
            "force_life_tick" => {
                let before_tick_count = self
                    .lumos
                    .read()
                    .ok()
                    .map(|engine| engine.state.tick_count)
                    .unwrap_or(0);
                let (pending, diary_due, today_str) = self.tick_lumos_impl();
                self.enqueue_life_intents(pending);
                if diary_due {
                    if let Err(e) = self.generate_diary_async(today_str).await {
                        tracing::error!("Failed to generate daily diary on forced tick: {e}");
                    }
                }
                let mut snapshot = self.environment_awareness_snapshot();
                let after_tick_count = self
                    .lumos
                    .read()
                    .ok()
                    .map(|engine| engine.state.tick_count)
                    .unwrap_or(before_tick_count);
                snapshot["success"] = serde_json::json!(true);
                snapshot["tick_changed"] = serde_json::json!(after_tick_count > before_tick_count);
                snapshot["tick_count"] = serde_json::json!(after_tick_count);
                Some(Ok(snapshot))
            }
            "reset_life_state" => {
                let confirmed = command
                    .payload
                    .get("confirmation")
                    .and_then(serde_json::Value::as_str)
                    == Some("RESET_LIFE_STATE");
                if !confirmed {
                    return Some(Err(crate::AppError::PermissionDenied(
                        "reset_life_state requires confirmation token RESET_LIFE_STATE".into(),
                    )));
                }
                let reset_result = self
                    .lumos
                    .write()
                    .map_err(|_| crate::AppError::Other("Lumos state lock poisoned".to_string()))
                    .and_then(|mut engine| {
                        let previous = engine.state.clone();
                        engine.state = crate::domain::life::state::LifeState::default();
                        engine.persist_state().map_err(|error| {
                            engine.state = previous;
                            crate::AppError::Other(error)
                        })
                    });
                if let Err(error) = reset_result {
                    return Some(Err(error));
                }
                Some(Ok(serde_json::json!({
                    "success": true
                })))
            }
            "query_weather" => {
                let lat = command
                    .payload
                    .get("latitude")
                    .and_then(serde_json::Value::as_f64)
                    .unwrap_or(31.2);
                let lon = command
                    .payload
                    .get("longitude")
                    .and_then(serde_json::Value::as_f64)
                    .unwrap_or(121.4);
                let imperial = self.current_runtime_config().lumos.weather_units_imperial;
                let service = crate::service::weather::WeatherService::new();
                match service.query_current(lat, lon, imperial).await {
                    Ok(conditions) => {
                        Some(serde_json::to_value(&conditions).map_err(crate::AppError::from))
                    }
                    Err(e) => Some(Err(e)),
                }
            }
            _ => None,
        }
    }
}

fn hydrate_diary_artifacts(items: Vec<serde_json::Value>) -> serde_json::Value {
    let hydrated: Vec<serde_json::Value> = items
        .into_iter()
        .map(|mut item| {
            let Some(path) = item.get("path").and_then(serde_json::Value::as_str) else {
                return item;
            };
            let raw = crate::service::agent::world_artifacts::read_world_artifact(path);
            if raw.starts_with("Error reading Elaina World artifact:") {
                return item;
            }
            let body = extract_diary_prose(&raw);
            let created_at = extract_diary_created_at(&raw);
            if let Some(obj) = item.as_object_mut() {
                if !body.is_empty() {
                    obj.insert("body".into(), serde_json::Value::String(body));
                }
                if let Some(ts) = created_at {
                    obj.insert("created_at".into(), serde_json::Value::String(ts));
                }
            }
            item
        })
        .collect();
    serde_json::Value::Array(hydrated)
}

fn extract_diary_created_at(raw: &str) -> Option<String> {
    let marker = "name=\"elaina-artifact-created-at\"";
    let idx = raw.find(marker)?;
    let tail = &raw[idx + marker.len()..];
    let content_idx = tail.find("content=\"")?;
    let rest = &tail[content_idx + "content=\"".len()..];
    let end = rest.find('"')?;
    let value = rest[..end].trim();
    if value.is_empty() {
        None
    } else {
        Some(value.to_string())
    }
}

fn extract_diary_prose(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    let lower = trimmed.to_ascii_lowercase();
    if lower.contains("<!doctype html") || lower.contains("<article") || lower.contains("<body") {
        let slice = extract_html_section(trimmed, "article")
            .or_else(|| extract_html_section(trimmed, "body"))
            .unwrap_or(trimmed);
        return clean_html_to_paragraphs(slice);
    }
    // Markdown artifact: strip leading '# Title' and metadata comment lines
    let mut lines = Vec::new();
    let mut skipped_header = false;
    for line in trimmed.lines() {
        let l = line.trim();
        if !skipped_header && (l.starts_with("# ") || l.starts_with("- kind:") || l.starts_with("- created_at:") || l.starts_with("- source:") || l.is_empty()) {
            if l.starts_with("# ") || l.starts_with("- ") {
                continue;
            }
            if lines.is_empty() {
                continue;
            }
        }
        skipped_header = true;
        lines.push(line.trim_end());
    }
    lines.join("\n").trim().to_string()
}

fn extract_html_section<'a>(html: &'a str, tag: &str) -> Option<&'a str> {
    let lower = html.to_ascii_lowercase();
    let open_pat = format!("<{tag}");
    let close_pat = format!("</{tag}>");
    let start_tag = lower.find(&open_pat)?;
    let content_start = html[start_tag..].find('>')? + start_tag + 1;
    let end_tag = lower[content_start..].find(&close_pat)? + content_start;
    Some(&html[content_start..end_tag])
}

fn clean_html_to_paragraphs(fragment: &str) -> String {
    // Strip <style> and <script> blocks if any leaked into body fallback
    let mut s = fragment.to_string();
    for tag in ["style", "script"] {
        loop {
            let lower = s.to_ascii_lowercase();
            let open_pat = format!("<{tag}");
            let close_pat = format!("</{tag}>");
            let Some(start) = lower.find(&open_pat) else {
                break;
            };
            let Some(rel_end) = lower[start..].find(&close_pat) else {
                s.truncate(start);
                break;
            };
            s.replace_range(start..start + rel_end + close_pat.len(), "");
        }
    }
    // Preserve paragraph breaks before stripping tags
    let mut with_breaks = String::with_capacity(s.len());
    let mut in_tag = false;
    let mut tag_buf = String::new();
    for ch in s.chars() {
        if ch == '<' {
            in_tag = true;
            tag_buf.clear();
            continue;
        }
        if in_tag {
            if ch == '>' {
                in_tag = false;
                let tag_name = tag_buf
                    .trim()
                    .trim_start_matches('/')
                    .split_whitespace()
                    .next()
                    .unwrap_or("")
                    .to_ascii_lowercase();
                if matches!(tag_name.as_str(), "p" | "br" | "div" | "h1" | "h2" | "h3" | "li") {
                    with_breaks.push_str("\n\n");
                }
            } else {
                tag_buf.push(ch);
            }
            continue;
        }
        with_breaks.push(ch);
    }
    let decoded = with_breaks
        .replace("&nbsp;", " ")
        .replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'");
    let mut paragraphs = Vec::new();
    let mut current = String::new();
    for line in decoded.lines() {
        let piece = line.trim();
        if piece.is_empty() {
            if !current.is_empty() {
                paragraphs.push(std::mem::take(&mut current));
            }
        } else {
            if let (Some(prev_ch), Some(next_ch)) = (current.chars().last(), piece.chars().next()) {
                if prev_ch.is_ascii_alphanumeric() && next_ch.is_ascii_alphanumeric() {
                    current.push(' ');
                }
            }
            current.push_str(piece);
        }
    }
    if !current.is_empty() {
        paragraphs.push(current);
    }
    paragraphs.join("\n\n")
}

#[cfg(test)]
mod tests {
    use super::{extract_diary_created_at, extract_diary_prose};

    #[test]
    fn extracts_html_diary_article_paragraphs_and_timestamp() {
        let html = r#"<!DOCTYPE html>
<html><head>
<meta name="elaina-artifact-created-at" content="2026-10-16T15:37:48Z">
<style>body { color: red; }</style>
</head><body>
<header><h1>Title</h1></header>
<article class="diary-body">
<p><span>十月十六日。晴。</span><span>今天飞了大半天。</span></p>
<p><span>傍晚喝了热果茶。</span></p>
</article>
<footer>Footer</footer>
</body></html>"#;
        assert_eq!(
            extract_diary_created_at(html).as_deref(),
            Some("2026-10-16T15:37:48Z")
        );
        let prose = extract_diary_prose(html);
        assert!(prose.contains("十月十六日。晴。今天飞了大半天。"));
        assert!(prose.contains("傍晚喝了热果茶。"));
        assert!(!prose.contains("Footer"));
        assert!(!prose.contains("color: red"));
    }
}
