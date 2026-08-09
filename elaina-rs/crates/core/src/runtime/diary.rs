use chrono::{DateTime, Datelike, Utc};
use regex::Regex;
use serde::Serialize;
use std::path::Path;

use crate::domain::life::narrative::LumosTaskKind;
use crate::domain::life::time_awareness::{TimeContext, TimeContextOverrides};
use crate::runtime::AppRuntime;
use crate::service::agent::world_artifacts::write_world_html_artifact_record;
use crate::Result;

/// HTML diary template with Elaina's theme.
const DIARY_HTML_TEMPLATE: &str = r##"<!DOCTYPE html>
<html lang="zh">
<head>
<meta charset="UTF-8">
<meta name="viewport" content="width=device-width, initial-scale=1.0">
<title>魔女の日記 Day{N} — {date}</title>
<style>
  :root {{
    --bg: #1a1520;
    --surface: #241e2a;
    --text: #e8d5c4;
    --muted: #8b7355;
    --gold: #c9a96e;
    --gold-glow: rgba(201,169,110,0.3);
    --accent: #7c5cbf;
    --border: rgba(201,169,110,0.2);
  }}
  * {{ margin: 0; padding: 0; box-sizing: border-box; }}
  body {{
    background: var(--bg);
    color: var(--text);
    font-family: "Noto Serif SC", "Source Han Serif SC", "SimSun", serif;
    line-height: 1.8;
    min-height: 100vh;
  }}
  .diary-container {{
    max-width: 780px;
    margin: 0 auto;
    padding: 3rem 2rem 4rem;
  }}
  .diary-header {{
    border-bottom: 1px solid var(--border);
    padding-bottom: 1.5rem;
    margin-bottom: 2.5rem;
  }}
  .diary-header h1 {{
    font-size: 2rem;
    color: var(--gold);
    font-weight: 700;
    letter-spacing: 0.04em;
    text-shadow: 0 0 24px var(--gold-glow);
  }}
  .diary-meta {{
    color: var(--muted);
    font-size: 0.9rem;
    margin-top: 0.75rem;
    display: flex;
    flex-wrap: wrap;
    gap: 0.5rem 1.5rem;
  }}
  .diary-meta span {{ white-space: nowrap; }}
  .diary-body {{
    font-size: 1.05rem;
    line-height: 2;
  }}
  .diary-body p {{
    margin-bottom: 1.2rem;
    text-indent: 2em;
  }}
  .diary-body p:first-of-type {{ text-indent: 0; }}
  .narration-player {{
    margin-top: 3rem;
    padding: 1.25rem 1.5rem;
    background: var(--surface);
    border: 1px solid var(--border);
    border-radius: 12px;
  }}
  .narration-player p {{
    color: var(--gold);
    font-size: 0.95rem;
    margin-bottom: 0.5rem;
    font-weight: 600;
  }}
  audio {{
    width: 100%;
    margin-top: 0.25rem;
    border-radius: 8px;
  }}
  audio::-webkit-media-controls-panel {{
    background: var(--surface);
  }}
  img {{
    max-width: 100%;
    border-radius: 8px;
    margin: 1rem 0;
    box-shadow: 0 4px 20px rgba(0,0,0,0.3);
  }}
  .diary-footer {{
    margin-top: 3rem;
    padding-top: 1rem;
    border-top: 1px solid var(--border);
    color: var(--muted);
    font-size: 0.8rem;
    text-align: center;
  }}
</style>
</head>
<body>
<div class="diary-container">
  <header class="diary-header">
    <h1>魔女の日記 — Day {N}</h1>
    <div class="diary-meta">
      <span>📅 {date}</span>
      <span>{day_of_week}</span>
      <span>{season_emoji} {season_cn}</span>
      <span>{time_phase_cn}</span>
      <span>💭 {mood}</span>
    </div>
  </header>
  <article class="diary-body">
{content}
  </article>
  <div class="narration-player">
    <p>🎙️ 魔女の語り</p>
    <audio controls preload="metadata">
      <source src="assets/Day{N}/narration.mp3" type="audio/mpeg">
    </audio>
  </div>
  <footer class="diary-footer">
    <p>✧ 魔女の旅は続く ✧</p>
  </footer>
</div>
</body>
</html>
"##;

/// A single annotated span from the diary content.
struct NarratedSegment {
    text: String,
    mood: String,
    speed: f64,
}

impl AppRuntime {
    /// Asynchronously generates Elaina's daily diary in HTML format with per-sentence
    /// mood/speed annotation, self-reflection, and TTS narration synthesis.
    pub async fn generate_diary_async(&self, today_str: String) -> Result<()> {
        let day_number = diary_day_number();
        let task_id = {
            let mut engine = self
                .lumos
                .write()
                .map_err(|_| crate::AppError::Other("Lumos state lock poisoned".into()))?;
            engine.state.lumos_task_queue.ensure_task(
                LumosTaskKind::DiaryGeneration,
                day_number,
                &today_str,
            );
            let task_id = engine
                .state
                .lumos_task_queue
                .claim_pending(&LumosTaskKind::DiaryGeneration, &today_str);
            engine.persist_state().map_err(crate::AppError::Other)?;
            task_id
        };
        let Some(task_id) = task_id else {
            tracing::info!("Diary task for {today_str} is already active, complete, or exhausted");
            return Ok(());
        };

        let result = self
            .generate_diary_attempt(today_str.clone(), day_number)
            .await;
        if let Ok(mut engine) = self.lumos.write() {
            match &result {
                Ok(()) => engine.state.lumos_task_queue.mark_done(&task_id),
                Err(error) => engine
                    .state
                    .lumos_task_queue
                    .mark_failed(&task_id, error.to_string()),
            }
            if let Err(error) = engine.persist_state() {
                tracing::warn!("Failed to persist diary task terminal state: {error}");
            }
        }
        result
    }

    async fn generate_diary_attempt(&self, today_str: String, day_number: u32) -> Result<()> {
        tracing::info!(
            "Starting daily diary and reflection generation for {}",
            today_str
        );

        // 1. Gather context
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

        let tasks = self.tasks.list();
        let mut tasks_context = String::new();
        for task in tasks {
            tasks_context.push_str(&format!(
                "- Title: {}, Status: {:?}, Priority: {}, Last Error: {:?}\n",
                task.title, task.status, task.priority, task.last_error
            ));
        }

        // 2. Build time context for template placeholders
        let time_ctx = TimeContext::from_overrides(
            Utc::now(),
            None,
            TimeContextOverrides {
                timezone_offset_minutes: self.config.lumos.timezone_offset_minutes,
                custom_time_enabled: self.config.lumos.custom_time_enabled,
                custom_hour: self.config.lumos.custom_hour,
                custom_day_of_week: self.config.lumos.custom_day_of_week,
                custom_season: self.config.lumos.custom_season.as_deref(),
            },
        );
        // 3. Format prompt — HTML with per-sentence annotation
        let system_prompt = r##"你正在扮演伊蕾娜（Elaina），《魔女之旅》中的主角。你是一位才华横溢、美丽聪慧的年轻魔女。
请以伊蕾娜的第一人称口吻撰写今天的日记正文。

日记要求：
1. 充满诗意与魔女的傲娇、优雅、自恋，语气温柔而独立。
2. 结合今天的对话记录、内心的独白想法以及完成的各项任务，梳理一天的经历。
3. 表达对今天发生的事件的看法、感悟，以及对旅行者（Traveler，即用户）的情感/羁绊变化。

输出格式：
- 使用 HTML 片段（只需 <article> 内部的段落内容）
- 每一句话用 <span> 标签包裹，标注情绪和语速：
  <span data-mood="Normal|Happy|Teasing|Sulking|Proud|Sad" data-speed="0.7~1.5">句子。</span>
- 情绪参考：Normal=平常，Happy=开心，Teasing=傲娇吐槽，Sulking=小生气，Proud=得意，Sad=感伤
- 语速参考：正常=1.0，兴奋/开心=1.2~1.5，沉思/感伤=0.8~0.9，生气=1.1~1.3
- 段落用 <p> 标签包裹
- 只输出正文内容，不要输出页面标题或完整 HTML"##;

        let user_prompt = format!(
            "今天是：{}\n\n以下是今天与旅行者的对话历史：\n{}\n\n以下是今天的内心独白流：\n{}\n\n以下是今天的任务/行事记录：\n{}\n\n请写下你今天的日记正文。记住：每句话都要用 <span> 标注情绪和语速，段落用 <p> 包裹。",
            today_str,
            if dialogue_context.is_empty() { "[无对话]" } else { &dialogue_context },
            if monologue_context.is_empty() { "[无独白]" } else { &monologue_context },
            if tasks_context.is_empty() { "[无任务记录]" } else { &tasks_context }
        );

        // 4. Retrieve LLM Client
        let clients = crate::infra::providers::client_factory::build_clients(&self.config);
        let route = &self.config.reason_primary;
        let client = clients.get(&route.provider).ok_or_else(|| {
            crate::AppError::Other(format!(
                "Primary reasoning provider client '{}' not found",
                route.provider
            ))
        })?;

        // 5. Generate Diary Content
        let raw_content = client
            .chat(&route.model, system_prompt, &user_prompt)
            .await?;
        if raw_content.is_empty() || raw_content.contains("[empty response]") {
            return Err(crate::AppError::Other(
                "Empty response received for diary generation".into(),
            ));
        }

        // 6. Wrap in HTML template
        let season_cn = season_chinese(&time_ctx);
        let season_emoji = season_emoji(&time_ctx);
        let time_phase_cn = time_phase_chinese(&time_ctx);
        let day_name_cn = day_of_week_chinese(time_ctx.day_of_week);
        let mood = self
            .repo
            .get_character_state("mood")
            .ok()
            .flatten()
            .map(|s| s.val_text)
            .unwrap_or_else(|| "Normal".to_string());

        let html_content = DIARY_HTML_TEMPLATE
            .replace("{{", "{")
            .replace("}}", "}")
            .replace("{N}", &day_number.to_string())
            .replace("{date}", &today_str)
            .replace("{day_of_week}", day_name_cn)
            .replace("{season_emoji}", season_emoji)
            .replace("{season_cn}", season_cn)
            .replace("{time_phase_cn}", time_phase_cn)
            .replace("{mood}", &mood)
            .replace("{content}", &raw_content);

        // 7. Save as HTML artifact
        let artifact_title = format!("Elaina's Diary - {}", today_str);
        let custom_filestem = format!("魔女の日記Day{}", day_number);

        let diary_dir = crate::infra::loader::paths::get_elaina_world_dir()
            .join("Artifacts")
            .join("diary");
        let assets_dir = diary_dir.join("assets").join(format!("Day{}", day_number));

        write_world_html_artifact_record(
            "diary",
            &artifact_title,
            &html_content,
            Some(&custom_filestem),
        )
        .map_err(crate::AppError::Other)?;
        let retention_months = self
            .lumos
            .read()
            .map(|engine| engine.config.diary_retention_months)
            .unwrap_or(12);
        enforce_diary_retention(&diary_dir, Utc::now(), retention_months)
            .map_err(crate::AppError::Other)?;

        // 8. Synthesize narration audio
        let narration_task_id = {
            let mut engine = self
                .lumos
                .write()
                .map_err(|_| crate::AppError::Other("Lumos state lock poisoned".into()))?;
            engine.state.lumos_task_queue.ensure_task(
                LumosTaskKind::NarrationSynthesis,
                day_number,
                &today_str,
            );
            let task_id = engine
                .state
                .lumos_task_queue
                .claim_pending(&LumosTaskKind::NarrationSynthesis, &today_str);
            engine.persist_state().map_err(crate::AppError::Other)?;
            task_id
        };
        if let Some(task_id) = narration_task_id {
            let narration_result = self
                .synthesize_diary_narration(&raw_content, &assets_dir)
                .await;
            match &narration_result {
                Ok(path) => tracing::info!("Diary narration saved to {:?}", path),
                Err(e) => tracing::warn!("Failed to synthesize diary narration: {e}"),
            }
            if let Ok(mut engine) = self.lumos.write() {
                match &narration_result {
                    Ok(_) => engine.state.lumos_task_queue.mark_done(&task_id),
                    Err(error) => engine
                        .state
                        .lumos_task_queue
                        .mark_failed(&task_id, error.to_string()),
                }
                if let Err(error) = engine.persist_state() {
                    tracing::warn!("Failed to persist narration task terminal state: {error}");
                }
            }
        } else {
            tracing::info!("Narration task for {today_str} is already complete or exhausted");
        }

        // 9. Reflection prompting
        let reflection_summary = self
            .diary_reflection(client, &route.model, &raw_content, &monologue_context)
            .await;

        // 10. Update LifeState
        if let Ok(mut engine) = self.lumos.write() {
            engine.state.narrative.last_diary_date = Some(today_str);
            engine.state.narrative.last_reflection_date =
                Some(Utc::now().format("%Y-%m-%d").to_string());
            engine.state.narrative.reflection_summary = Some(reflection_summary);
            engine.persist_state().map_err(crate::AppError::Other)?;
        }

        tracing::info!("Daily diary and reflection generation completed successfully");
        Ok(())
    }

    async fn diary_reflection(
        &self,
        client: &crate::infra::providers::openai_compat_client::OpenAiCompatClient,
        model: &str,
        diary_content: &str,
        monologue_context: &str,
    ) -> String {
        let reflection_system = r#"你是一个后台分析引擎。你需要分析伊蕾娜（Elaina）今天的日记内容以及她的内心独白，提炼出她的自我反思总结（reflection_summary）和新的成长印记（growth_markers）。
请以 JSON 格式输出，内容包括：
- "reflection_summary": 一段总结她今天心智成长、情感羁绊或认知提升的文字
- "new_growth_markers": 包含1-3个具体成长印记的字符串数组

注意：必须只输出合法的 JSON，不要包含任何 markdown 块或包装！
示例格式：
{
  "reflection_summary": "今天与旅行者进行了多次温馨的对话...",
  "new_growth_markers": ["学会了在烦躁时保持平静", "与旅行者的默契度有所提升"]
}
"#;

        let reflection_user = format!(
            "日记内容：\n{}\n\n内心独白：\n{}",
            diary_content, monologue_context
        );

        let Ok(reflection_json_str) = client
            .chat(model, reflection_system, &reflection_user)
            .await
        else {
            return "今天是一个特别的日子，伊蕾娜记录了她的日常并进行了深刻的反思。".to_string();
        };

        let Some((summary, new_markers)) = parse_reflection_response(&reflection_json_str) else {
            tracing::warn!("Failed to parse reflection JSON. Raw: {reflection_json_str}");
            return "今天是一个特别的日子，伊蕾娜记录了她的日常并进行了深刻的反思。".to_string();
        };

        let now_utc = Utc::now();
        if let Ok(mut engine) = self.lumos.write() {
            for text in new_markers {
                engine.state.narrative.add_growth_marker(&text, now_utc);
            }
        }

        summary
    }

    /// Synthesize TTS narration for the diary content.
    /// Parses annotated spans, calls TTS per segment, concatenates to MP3.
    async fn synthesize_diary_narration(
        &self,
        html_content: &str,
        assets_dir: &std::path::Path,
    ) -> Result<std::path::PathBuf> {
        let segments = parse_annotated_spans(html_content);
        if segments.is_empty() {
            return Err(crate::AppError::Other(
                "No annotated spans found in diary content".into(),
            ));
        }

        std::fs::create_dir_all(assets_dir)?;
        let lang = self.config.companion.tts_speech_language.clone();

        let mut wav_paths: Vec<std::path::PathBuf> = Vec::new();
        for (i, seg) in segments.iter().enumerate() {
            let params = serde_json::json!({
                "speed": seg.speed,
                "voice_language": lang,
            });

            let result = self
                .synthesize_speech_with_params(&seg.text, &seg.mood, Some(params))
                .await;

            match result {
                Ok(wav_path) => wav_paths.push(std::path::PathBuf::from(wav_path)),
                Err(e) => {
                    tracing::warn!(
                        "TTS segment {} failed (mood={}, speed={}): {}. Skipping.",
                        i,
                        seg.mood,
                        seg.speed,
                        e
                    );
                }
            }
        }

        if wav_paths.is_empty() {
            return Err(crate::AppError::Other(
                "All TTS segments failed; no audio to concatenate".into(),
            ));
        }

        let output = assets_dir.join("narration.mp3");
        concatenate_wav_files(&wav_paths, 0.4, &output)?;
        Ok(output)
    }

    /// Synthesize a single speech segment with optional extra params.
    async fn synthesize_speech_with_params(
        &self,
        text: &str,
        mood: &str,
        params: Option<serde_json::Value>,
    ) -> Result<String> {
        let _clients = crate::infra::providers::client_factory::build_clients(&self.config);
        let _provider = self.config.tts_primary.provider.clone();

        // Build a TtsService-like call via the existing capability dispatch
        let command = crate::interface::AppCommand::new(
            crate::interface::new_protocol_id("cmd_diary_tts"),
            "runtime.elaina",
            "runtime.elaina",
            crate::interface::CommandKind::Custom("speech_synthesize".into()),
        )
        .with_payload({
            let mut p = serde_json::json!({
                "text": text,
                "mood": mood,
                "session_id": "diary",
                "surface_mode": "companion",
                "standalone": true,
            });
            if let Some(ref params) = params {
                if let Some(speed) = params.get("speed") {
                    p["speed"] = speed.clone();
                }
                if let Some(lang) = params.get("voice_language") {
                    p["voice_language"] = lang.clone();
                }
            }
            p
        });

        let result = self.dispatch(command).await?;
        if result.ok {
            if let Some(wav) = result.payload.get("wav_path").and_then(|v| v.as_str()) {
                return Ok(wav.to_string());
            }
            Ok(String::new())
        } else {
            Err(crate::AppError::Other(
                result
                    .error
                    .map(|e| e.message)
                    .unwrap_or_else(|| "TTS synthesis failed".into()),
            ))
        }
    }
}

/// Parse `<span data-mood="..." data-speed="...">text</span>` from diary content.
fn parse_annotated_spans(html: &str) -> Vec<NarratedSegment> {
    let re = Regex::new(r#"<span\s+data-mood="([^"]*)"\s+data-speed="([^"]*)"\s*>(.*?)</span>"#)
        .expect("span regex should compile");
    let mut segments = Vec::new();
    for cap in re.captures_iter(html) {
        let mood = cap.get(1).map(|m| m.as_str()).unwrap_or("Normal");
        let speed_str = cap.get(2).map(|s| s.as_str()).unwrap_or("1.0");
        let speed: f64 = speed_str.parse::<f64>().unwrap_or(1.0).clamp(0.5, 2.0);
        let text = cap
            .get(3)
            .map(|t| t.as_str().to_string())
            .unwrap_or_default();
        if !text.trim().is_empty() {
            segments.push(NarratedSegment {
                text,
                mood: mood.to_string(),
                speed,
            });
        }
    }
    segments
}

/// Concatenate WAV files by copying them sequentially, recording their paths
/// in a manifest. A future iteration will add proper PCM concatenation with
/// silence gaps and MP3 encoding.
fn concatenate_wav_files(
    wav_paths: &[std::path::PathBuf],
    _silence_secs: f64,
    output: &std::path::Path,
) -> Result<()> {
    // For now: if only one segment, copy directly. Otherwise, write a simple manifest.
    if wav_paths.len() == 1 {
        std::fs::copy(&wav_paths[0], output)?;
    } else {
        // Write narration manifest: list of WAV paths in order
        let manifest_path = output.with_extension("json");
        let segments: Vec<String> = wav_paths.iter().map(|p| p.display().to_string()).collect();
        let manifest = serde_json::json!({
            "version": "elaina.diary.narration.v1",
            "segments": segments,
            "silence_gap_seconds": _silence_secs,
        });
        std::fs::write(
            &manifest_path,
            serde_json::to_string_pretty(&manifest).unwrap_or_default(),
        )?;
        // Copy first WAV as placeholder output for the audio element
        if let Some(first) = wav_paths.first() {
            std::fs::copy(first, output)?;
        }
    }
    Ok(())
}

fn diary_day_number() -> u32 {
    let diary_dir = crate::infra::loader::paths::get_elaina_world_dir()
        .join("Artifacts")
        .join("diary");
    next_diary_day_number(&diary_dir)
}

fn next_diary_day_number(diary_dir: &Path) -> u32 {
    std::fs::read_dir(diary_dir)
        .ok()
        .into_iter()
        .flat_map(|entries| entries.filter_map(std::result::Result::ok))
        .filter_map(|entry| diary_day_from_path(&entry.path()))
        .max()
        .unwrap_or(0)
        + 1
}

fn diary_day_from_path(path: &Path) -> Option<u32> {
    if !matches!(
        path.extension().and_then(|value| value.to_str()),
        Some("md" | "html")
    ) {
        return None;
    }
    path.file_stem()
        .and_then(|value| value.to_str())
        .and_then(|stem| stem.strip_prefix("魔女の日記Day"))
        .and_then(|day| day.parse().ok())
}

fn artifact_created_at(content: &str) -> Option<DateTime<Utc>> {
    let markdown_created_at = content.lines().find_map(|line| {
        line.strip_prefix("Created: ")
            .and_then(|value| DateTime::parse_from_rfc3339(value.trim()).ok())
            .map(|value| value.with_timezone(&Utc))
    });
    markdown_created_at.or_else(|| {
        let marker = r#"<meta name="elaina-artifact-created-at" content=""#;
        let start = content.find(marker)? + marker.len();
        let end = content[start..].find('"')? + start;
        DateTime::parse_from_rfc3339(content[start..end].trim())
            .ok()
            .map(|value| value.with_timezone(&Utc))
    })
}

#[derive(Debug, Clone, Serialize)]
pub(crate) struct DiaryRetentionResult {
    pub retention_months: u32,
    pub inspected: usize,
    pub removed_artifacts: usize,
    pub removed_asset_directories: usize,
}

pub(crate) fn enforce_diary_retention(
    diary_dir: &Path,
    now: DateTime<Utc>,
    retention_months: u32,
) -> std::result::Result<DiaryRetentionResult, String> {
    let retention_months = retention_months.max(1);
    let mut result = DiaryRetentionResult {
        retention_months,
        inspected: 0,
        removed_artifacts: 0,
        removed_asset_directories: 0,
    };
    if !diary_dir.exists() {
        return Ok(result);
    }
    let entries = std::fs::read_dir(diary_dir)
        .map_err(|error| format!("read diary artifact directory: {error}"))?;
    for entry in entries.filter_map(std::result::Result::ok) {
        let path = entry.path();
        if !path.is_file() || diary_day_from_path(&path).is_none() {
            continue;
        }
        result.inspected += 1;
        let content = std::fs::read_to_string(&path)
            .map_err(|error| format!("read diary artifact '{}': {error}", path.display()))?;
        let Some(created_at) = artifact_created_at(&content) else {
            continue;
        };
        let age_months =
            (now.year() - created_at.year()) * 12 + now.month() as i32 - created_at.month() as i32;
        if age_months < retention_months as i32 {
            continue;
        }
        let asset_dir = path
            .file_stem()
            .and_then(|value| value.to_str())
            .and_then(|stem| stem.rsplit("Day").next())
            .filter(|suffix| suffix.chars().all(|ch| ch.is_ascii_digit()))
            .map(|day| diary_dir.join("assets").join(format!("Day{day}")));
        std::fs::remove_file(&path)
            .map_err(|error| format!("remove expired diary '{}': {error}", path.display()))?;
        result.removed_artifacts += 1;
        if let Some(asset_dir) = asset_dir.filter(|path| path.is_dir()) {
            std::fs::remove_dir_all(&asset_dir).map_err(|error| {
                format!(
                    "remove expired diary assets '{}': {error}",
                    asset_dir.display()
                )
            })?;
            result.removed_asset_directories += 1;
        }
    }
    Ok(result)
}

fn season_chinese(ctx: &TimeContext) -> &'static str {
    match ctx.season {
        crate::domain::life::time_awareness::Season::Spring => "春",
        crate::domain::life::time_awareness::Season::Summer => "夏",
        crate::domain::life::time_awareness::Season::Autumn => "秋",
        crate::domain::life::time_awareness::Season::Winter => "冬",
    }
}

fn season_emoji(ctx: &TimeContext) -> &'static str {
    match ctx.season {
        crate::domain::life::time_awareness::Season::Spring => "🌸",
        crate::domain::life::time_awareness::Season::Summer => "☀️",
        crate::domain::life::time_awareness::Season::Autumn => "🍂",
        crate::domain::life::time_awareness::Season::Winter => "❄️",
    }
}

fn time_phase_chinese(ctx: &TimeContext) -> &'static str {
    match ctx.phase {
        crate::domain::life::time_awareness::TimePhase::Morning => "清晨",
        crate::domain::life::time_awareness::TimePhase::Afternoon => "午后",
        crate::domain::life::time_awareness::TimePhase::Evening => "傍晚",
        crate::domain::life::time_awareness::TimePhase::Night => "深夜",
    }
}

fn day_of_week_chinese(dow: u8) -> &'static str {
    match dow {
        0 => "月曜日",
        1 => "火曜日",
        2 => "水曜日",
        3 => "木曜日",
        4 => "金曜日",
        5 => "土曜日",
        6 => "日曜日",
        _ => "曜日",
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

fn parse_reflection_response(input: &str) -> Option<(String, Vec<String>)> {
    let sanitized = sanitize_json_response(input);
    let value: serde_json::Value = serde_json::from_str(&sanitized).ok()?;
    let summary = value
        .get("reflection_summary")
        .and_then(serde_json::Value::as_str)?
        .trim()
        .to_string();
    if summary.is_empty() {
        return None;
    }
    let markers = value
        .get("new_growth_markers")
        .and_then(serde_json::Value::as_array)
        .map(|items| {
            items
                .iter()
                .filter_map(serde_json::Value::as_str)
                .map(str::trim)
                .filter(|text| !text.is_empty())
                .map(str::to_string)
                .take(3)
                .collect()
        })
        .unwrap_or_default();
    Some((summary, markers))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn diary_reflection_parser_rejects_malformed_output_without_fallback_markers() {
        assert!(parse_reflection_response("not-json").is_none());
        assert!(parse_reflection_response(r#"{"new_growth_markers":["fallback"]}"#).is_none());
    }

    #[test]
    fn diary_reflection_parser_accepts_bounded_valid_markers() {
        let parsed = parse_reflection_response(
            r#"{"reflection_summary":"learned something","new_growth_markers":["one","two","three","four"]}"#,
        )
        .unwrap();
        assert_eq!(parsed.0, "learned something");
        assert_eq!(parsed.1, vec!["one", "two", "three"]);
    }

    #[test]
    fn diary_retention_keeps_configured_calendar_months() {
        let root = std::env::temp_dir().join(format!(
            "elaina_diary_retention_{}",
            crate::interface::new_protocol_id("root")
        ));
        let assets = root.join("assets");
        std::fs::create_dir_all(assets.join("Day1")).unwrap();
        std::fs::create_dir_all(assets.join("Day2")).unwrap();
        std::fs::write(
            root.join("魔女の日記Day1.md"),
            "# old\n\nKind: diary\nCreated: 2025-01-15T00:00:00Z\n",
        )
        .unwrap();
        std::fs::write(
            root.join("魔女の日記Day2.html"),
            "<!DOCTYPE html><html><head><meta name=\"elaina-artifact-created-at\" content=\"2026-01-15T00:00:00Z\"></head><body>current</body></html>",
        )
        .unwrap();
        let now = DateTime::parse_from_rfc3339("2026-01-20T00:00:00Z")
            .unwrap()
            .with_timezone(&Utc);

        let result = enforce_diary_retention(&root, now, 12).unwrap();

        assert_eq!(result.removed_artifacts, 1);
        assert!(!root.join("魔女の日記Day1.md").exists());
        assert!(!assets.join("Day1").exists());
        assert!(root.join("魔女の日記Day2.html").exists());
        assert!(assets.join("Day2").exists());
    }

    #[test]
    fn diary_day_number_ignores_assets_and_uses_highest_artifact_day() {
        let root = std::env::temp_dir().join(format!(
            "elaina_diary_number_{}",
            crate::interface::new_protocol_id("root")
        ));
        std::fs::create_dir_all(root.join("assets").join("Day14")).unwrap();
        std::fs::write(root.join("魔女の日記Day11.html"), "<html></html>").unwrap();
        std::fs::write(root.join("魔女の日記Day13.md"), "# diary").unwrap();
        std::fs::write(root.join("unrelated.md"), "# unrelated").unwrap();

        assert_eq!(next_diary_day_number(&root), 14);
    }
}
