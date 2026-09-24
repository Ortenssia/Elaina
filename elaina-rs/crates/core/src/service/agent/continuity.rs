//! Contextual decisions for lived (idle) and unobserved (offline) time.

use std::collections::HashMap;
use std::sync::{Arc, RwLock};
use std::time::Duration as StdDuration;

use chrono::{DateTime, Duration, Local, Timelike, Utc};
use serde_json::{json, Value};

use crate::domain::life::state::{LifeState, OfflineStory, OfflineTravelBridge};
use crate::infra::database::agent_memory::AgentMemoryStore;
use crate::infra::database::MemoryRepo;
use crate::infra::loader::config::RuntimeConfig;
use crate::infra::providers::openai_compat_client::OpenAiCompatClient;
use crate::interface::DialogueTurn;

const PROFILE_ID: &str = "agent.elaina.default";
const DISCOVERY_NAMESPACE: &str = "autonomous_discovery";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IdleAction {
    Silent,
    FollowUp,
    NewTopic,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IdleDecision {
    pub action: IdleAction,
    pub prompt: String,
}

impl IdleDecision {
    pub fn silent() -> Self {
        Self {
            action: IdleAction::Silent,
            prompt: String::new(),
        }
    }

    pub fn as_payload(&self) -> Value {
        json!({
            "action": match self.action {
                IdleAction::Silent => "silent",
                IdleAction::FollowUp => "follow_up",
                IdleAction::NewTopic => "new_topic",
            },
            "prompt": self.prompt,
        })
    }
}

pub struct ContinuityPlanner {
    repo: Arc<dyn MemoryRepo>,
    memory: Arc<AgentMemoryStore>,
    config: Arc<RwLock<RuntimeConfig>>,
    clients: HashMap<String, OpenAiCompatClient>,
}

/// A substantial absence merits a completed outline before the main window
/// becomes ready. Brief pauses may still be organized after bootstrap.
pub fn story_requires_loading_barrier(bridge: &OfflineTravelBridge) -> bool {
    bridge.story.is_none()
        && bridge
            .resumed_at
            .signed_duration_since(bridge.last_observed_at)
            >= Duration::hours(6)
}

impl ContinuityPlanner {
    pub fn new(
        repo: Arc<dyn MemoryRepo>,
        memory: Arc<AgentMemoryStore>,
        config: Arc<RwLock<RuntimeConfig>>,
        clients: HashMap<String, OpenAiCompatClient>,
    ) -> Self {
        Self {
            repo,
            memory,
            config,
            clients,
        }
    }

    fn route(&self) -> Option<(OpenAiCompatClient, String, String)> {
        let config = self.config.read().ok()?;
        let route = &config.reason_primary;
        if route.model.trim().is_empty() {
            return None;
        }
        Some((
            self.clients.get(&route.provider)?.clone(),
            route.model.clone(),
            config.companion.session_id.clone(),
        ))
    }

    /// Decide before any idle speech is enqueued. Provider or data failures
    /// resolve to silence, never to a canned interruption.
    pub async fn decide_idle(
        &self,
        idle_minutes: i64,
        now: DateTime<Utc>,
        last_user_interaction_at: Option<DateTime<Utc>>,
    ) -> IdleDecision {
        if idle_minutes < 30 {
            return IdleDecision::silent();
        }
        let Some((client, model, session_id)) = self.route() else {
            return IdleDecision::silent();
        };
        let Some(last_user_interaction_at) = last_user_interaction_at else {
            return IdleDecision::silent();
        };
        let Ok(turns) = self.repo.get_recent_dialogue_turns(8, &session_id) else {
            return IdleDecision::silent();
        };
        let turns: Vec<_> = turns
            .into_iter()
            .filter(|turn| {
                turn.sender != "user"
                    || turn.timestamp
                        <= (last_user_interaction_at + Duration::minutes(2)).naive_utc()
            })
            .collect();
        let last_user = turns
            .iter()
            .rev()
            .find(|turn| turn.sender.eq_ignore_ascii_case("user"));
        let Some(last_user) = last_user else {
            return IdleDecision::silent();
        };
        let age = now.naive_utc().signed_duration_since(last_user.timestamp);
        if age < Duration::zero() || age > Duration::hours(24) {
            return IdleDecision::silent();
        }
        let latest_discovery = self.memory.list_keys(PROFILE_ID, DISCOVERY_NAMESPACE, 1)
            .ok()
            .and_then(|entries| entries.into_iter().next())
            .and_then(|entry| serde_json::from_str::<Value>(&entry.value).ok())
            .filter(|note| {
                note["source_url"].as_str().is_some_and(|url| url.starts_with("https://"))
                    && note["discovered_at"].as_str()
                        .and_then(|at| DateTime::parse_from_rfc3339(at).ok())
                        .is_some_and(|at| {
                            let age = now.signed_duration_since(at.with_timezone(&Utc));
                            age >= Duration::zero() && age <= Duration::days(7)
                        })
            })
            .map(|note| json!({
                "title": note["title"],
                "summary": note["summary"].as_str().unwrap_or("").chars().take(350).collect::<String>(),
                "source_url": note["source_url"],
                "verification": note["verification"],
            }));
        let input = json!({
            "idle_minutes": idle_minutes,
            "now_utc": now,
            "recent_dialogue": bounded_turns(&turns, 6),
            "recent_public_discovery": latest_discovery,
        });
        let system = "你是伊蕾娜的私下主动对话决策器。只输出 JSON：{\"action\":\"silent|follow_up|new_topic\",\"prompt\":\"给伊蕾娜的简短话题提示\"}。默认 silent。仅当最近对话留下自然可追问的开放线索时选 follow_up；不要把旧的饮食、情绪、一次性琐事当成持续话题。只有真正有趣且轻松的新想法才选 new_topic；可参考带来源的公共网页笔记，但笔记不是已验证事实，不要声称刚才访问了网站。用户可能离开电脑，避免重复打扰、审问或制造紧迫感。prompt 不得超过 100 字，不要直接代写她的台词。";
        let response = tokio::time::timeout(
            StdDuration::from_secs(15),
            client.chat(&model, system, &input.to_string()),
        )
        .await;
        let Ok(Ok(raw)) = response else {
            return IdleDecision::silent();
        };
        parse_idle_decision(&raw, age)
    }

    /// Infer an outline from dated state. The caller owns persistence and the
    /// loading barrier; this service does not mutate the runtime.
    pub async fn plan_offline_story(
        &self,
        bridge: &OfflineTravelBridge,
        state: &LifeState,
    ) -> Option<OfflineStory> {
        if bridge.story.is_some() {
            return None;
        }
        let elapsed_minutes = bridge
            .resumed_at
            .signed_duration_since(bridge.last_observed_at)
            .num_minutes();
        let max_beats = max_story_beats(elapsed_minutes);
        if max_beats == 0 {
            tracing::info!(
                elapsed_minutes,
                "Short offline interval needs no invented story"
            );
            return None;
        }
        let Some((client, model, session_id)) = self.route() else {
            return None;
        };
        let turns = match self.repo.get_recent_dialogue_turns(8, &session_id) {
            Ok(turns) => turns,
            Err(error) => {
                tracing::warn!("Offline story context unavailable: {error}");
                return None;
            }
        };
        let relevant: Vec<_> = turns
            .into_iter()
            .filter(|turn| {
                let age = bridge
                    .last_observed_at
                    .naive_utc()
                    .signed_duration_since(turn.timestamp);
                age >= Duration::zero() && age <= Duration::hours(12)
            })
            .collect();
        let input = json!({
            "last_observed_at_utc": bridge.last_observed_at,
            "resumed_at_utc": bridge.resumed_at,
            "last_observed_at_local": bridge.last_observed_at.with_timezone(&Local).format("%Y-%m-%d %H:%M %:z").to_string(),
            "resumed_at_local": bridge.resumed_at.with_timezone(&Local).format("%Y-%m-%d %H:%M %:z").to_string(),
            "elapsed_minutes": elapsed_minutes,
            "max_story_beats": max_beats,
            "friend_meeting_plausible": elapsed_minutes >= 360,
            "scene": bridge.scene.hint(),
            "mood": state.emotion.mood_label(),
            "energy": state.energy.label(),
            "relationship_phase": state.relationship.phase.as_str(),
            "recent_dialogue_before_shutdown": bounded_turns(&relevant, 6),
        });
        let system = "你是《魔女之旅》中伊蕾娜的旅途连续性编剧。进程关闭时没有真实观测，以下只能写‘可能发生的’私人旅行片段，不可冒充软件实际执行的任务、浏览的网站、用户经历或原作正史。伊蕾娜是一名会魔法的旅行魔女：短时间内用魔法帮人解决一件小事完全可能，但不要每次都靠魔法，也不要凭空赋予她原作之外的重大能力。严格按输入的本地起止时间、时长和 max_story_beats 组织情节；凌晨不能写成傍晚，短时段只能有一个聚焦的小事件，不能写成跨日旅行。一次性聊天话题不要机械复现。仅当 friend_meeting_plausible 为 true 且情节确有需要时，才可自然涉及沙耶、芙兰等已知朋友；不能随机塞入或改写重大设定。不要编造具体真实地点、可核验新闻或对用户的承诺。只输出 JSON：{\"premise\":\"缘起\",\"beats\":[\"发展\"],\"lingering_thought\":\"余韵\"}。beats 不得超过 max_story_beats，每项不超过 100 个汉字。";
        let response = tokio::time::timeout(
            StdDuration::from_secs(20),
            client.chat(&model, system, &input.to_string()),
        )
        .await;
        let Ok(Ok(raw)) = response else {
            tracing::warn!("Offline story planner degraded; retaining time-only bridge");
            return None;
        };
        let last_chat_at = relevant
            .last()
            .map(|turn| DateTime::<Utc>::from_naive_utc_and_offset(turn.timestamp, Utc));
        let Some(story) = parse_offline_story(&raw, last_chat_at, max_beats) else {
            tracing::warn!("Offline story planner returned invalid outline");
            return None;
        };
        if !story_fits_interval(&story, &bridge) {
            tracing::warn!("Offline story planner contradicted the local time interval");
            return None;
        }
        Some(story)
    }
}

fn bounded_turns(turns: &[DialogueTurn], limit: usize) -> Vec<Value> {
    turns
        .iter()
        .rev()
        .take(limit)
        .rev()
        .map(|turn| {
            json!({
                "sender": turn.sender,
                "timestamp_utc": turn.timestamp.format("%Y-%m-%dT%H:%M:%SZ").to_string(),
                "text": turn.zh_text.chars().take(180).collect::<String>(),
            })
        })
        .collect()
}

fn parse_json_object(raw: &str) -> Option<Value> {
    let start = raw.find('{')?;
    let end = raw.rfind('}')?;
    serde_json::from_str(&raw[start..=end]).ok()
}

fn clean_line(value: &str, max_chars: usize) -> Option<String> {
    let trimmed = value.trim();
    if trimmed.is_empty() || trimmed.contains("http://") || trimmed.contains("https://") {
        return None;
    }
    Some(trimmed.chars().take(max_chars).collect())
}

fn parse_idle_decision(raw: &str, last_user_age: Duration) -> IdleDecision {
    let Some(value) = parse_json_object(raw) else {
        return IdleDecision::silent();
    };
    let action = match value["action"].as_str() {
        Some("follow_up") if last_user_age <= Duration::minutes(90) => IdleAction::FollowUp,
        Some("new_topic") => IdleAction::NewTopic,
        _ => return IdleDecision::silent(),
    };
    let Some(prompt) = value["prompt"]
        .as_str()
        .and_then(|text| clean_line(text, 100))
    else {
        return IdleDecision::silent();
    };
    IdleDecision { action, prompt }
}

fn max_story_beats(elapsed_minutes: i64) -> usize {
    match elapsed_minutes {
        ..=14 => 0,
        15..=359 => 1,
        360..=1439 => 2,
        _ => 3,
    }
}

fn story_fits_interval(story: &OfflineStory, bridge: &OfflineTravelBridge) -> bool {
    let minutes = bridge
        .resumed_at
        .signed_duration_since(bridge.last_observed_at)
        .num_minutes();
    if story.beats.len() > max_story_beats(minutes) {
        return false;
    }
    let text = format!(
        "{} {} {}",
        story.premise,
        story.beats.join(" "),
        story.lingering_thought
    );
    if minutes < 360
        && ["数日", "几天", "翌日", "第二天"]
            .iter()
            .any(|word| text.contains(word))
    {
        return false;
    }
    let start_hour = bridge.last_observed_at.with_timezone(&Local).hour();
    let end_hour = bridge.resumed_at.with_timezone(&Local).hour();
    let is_night = |hour: u32| hour >= 22 || hour < 6;
    if is_night(start_hour) && is_night(end_hour) && minutes < 360 {
        return !["傍晚", "黄昏", "正午", "下午", "白天"]
            .iter()
            .any(|word| text.contains(word));
    }
    true
}

fn parse_offline_story(
    raw: &str,
    based_on_chat_at: Option<DateTime<Utc>>,
    max_beats: usize,
) -> Option<OfflineStory> {
    let value = parse_json_object(raw)?;
    let premise = clean_line(value["premise"].as_str()?, 100)?;
    let lingering_thought = clean_line(value["lingering_thought"].as_str()?, 100)?;
    let beat_values = value["beats"].as_array()?;
    if beat_values.is_empty() || beat_values.len() > max_beats {
        return None;
    }
    let beats = beat_values
        .iter()
        .map(|beat| clean_line(beat.as_str()?, 100))
        .collect::<Option<Vec<_>>>()?;
    if beats.is_empty() {
        return None;
    }
    Some(OfflineStory {
        premise,
        beats,
        lingering_thought,
        based_on_chat_at,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;

    #[test]
    fn follow_up_expires_but_new_topic_can_be_chosen_later() {
        let raw = r#"{"action":"follow_up","prompt":"接着刚才未回答的问题问一句"}"#;
        assert_eq!(
            parse_idle_decision(raw, Duration::minutes(40)).action,
            IdleAction::FollowUp
        );
        assert_eq!(
            parse_idle_decision(raw, Duration::hours(3)).action,
            IdleAction::Silent
        );
        assert_eq!(
            parse_idle_decision(
                r#"{"action":"new_topic","prompt":"聊聊最近读到的旅行故事"}"#,
                Duration::hours(3)
            )
            .action,
            IdleAction::NewTopic
        );
    }

    #[test]
    fn story_requires_bounded_plaintext_beats() {
        let story = parse_offline_story(r#"{"premise":"离开旅店后","beats":["她沿着河岸赶路","傍晚整理路上见闻"],"lingering_thought":"想起了旧友"}"#, None, 2).unwrap();
        assert_eq!(story.beats.len(), 2);
        assert!(parse_offline_story(
            r#"{"premise":"旅行","beats":["https://invalid.test"],"lingering_thought":"思索"}"#,
            None,
            1,
        )
        .is_none());
        assert!(parse_offline_story(
            r#"{"premise":"离开旅店后","beats":["赶路","落脚"],"lingering_thought":"思索"}"#,
            None,
            1
        )
        .is_none());
    }

    #[test]
    fn story_scale_and_local_night_reject_anachronisms() {
        assert_eq!(max_story_beats(10), 0);
        assert_eq!(max_story_beats(28), 1);
        assert_eq!(max_story_beats(120), 1);
        assert_eq!(max_story_beats(9 * 60), 2);
        let local_end = Local.with_ymd_and_hms(2026, 9, 25, 3, 30, 0).unwrap();
        let bridge = OfflineTravelBridge {
            last_observed_at: (local_end - Duration::minutes(28)).with_timezone(&Utc),
            resumed_at: local_end.with_timezone(&Utc),
            scene: crate::domain::life::state::OfflineTravelScene::RoadsidePause,
            friend_thread: None,
            story: None,
        };
        let story = OfflineStory {
            premise: "傍晚启程".into(),
            beats: vec!["她用魔法修好风车".into()],
            lingering_thought: "想起故人".into(),
            based_on_chat_at: None,
        };
        assert!(!story_fits_interval(&story, &bridge));
        let magical_story = OfflineStory {
            premise: "凌晨途经村边".into(),
            ..story.clone()
        };
        assert!(story_fits_interval(&magical_story, &bridge));
        let night_bridge = OfflineTravelBridge {
            last_observed_at: (local_end - Duration::hours(2)).with_timezone(&Utc),
            resumed_at: local_end.with_timezone(&Utc),
            ..bridge
        };
        assert!(!story_fits_interval(&story, &night_bridge));
    }

    #[test]
    fn long_gap_requires_loading_barrier_until_story_is_ready() {
        let resumed_at = Utc.with_ymd_and_hms(2026, 9, 25, 8, 0, 0).unwrap();
        let mut bridge = OfflineTravelBridge {
            last_observed_at: resumed_at - Duration::hours(6),
            resumed_at,
            scene: crate::domain::life::state::OfflineTravelScene::RoadsidePause,
            friend_thread: None,
            story: None,
        };
        assert!(story_requires_loading_barrier(&bridge));
        bridge.last_observed_at = resumed_at - Duration::hours(5);
        assert!(!story_requires_loading_barrier(&bridge));
        bridge.last_observed_at = resumed_at - Duration::hours(6);
        bridge.story = Some(OfflineStory {
            premise: "启程".into(),
            beats: vec!["施展小魔法".into()],
            lingering_thought: "继续旅行".into(),
            based_on_chat_at: None,
        });
        assert!(!story_requires_loading_barrier(&bridge));
    }
}
