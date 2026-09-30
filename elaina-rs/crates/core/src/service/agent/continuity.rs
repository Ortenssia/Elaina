//! Contextual decisions for lived (idle) and unobserved (offline) time.

use std::sync::{Arc, RwLock};
use std::time::Duration as StdDuration;

use chrono::{DateTime, Duration, FixedOffset, Local, Timelike, Utc};
use serde_json::{json, Value};

use crate::domain::life::state::{LifeState, OfflineStory, OfflineTravelBridge};
use crate::infra::database::agent_memory::AgentMemoryStore;
use crate::infra::database::MemoryRepo;
use crate::infra::loader::config::{ModelRole, RuntimeConfig};
use crate::infra::providers::client_factory::build_client_for_provider;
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
    ) -> Self {
        Self {
            repo,
            memory,
            config,
        }
    }

    /// Idle decisions are conversational initiative (Chat); offline stories
    /// are Elaina's own writing (Narrative).
    fn route(&self, role: ModelRole) -> Option<(OpenAiCompatClient, String, String)> {
        let config = self.config.read().ok()?;
        let route = config.route_for(role);
        if route.model.trim().is_empty() {
            return None;
        }
        Some((
            build_client_for_provider(&config, &route.provider)?,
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
        let Some((client, model, session_id)) = self.route(ModelRole::Chat) else {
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
        let Some((client, model, session_id)) = self.route(ModelRole::Narrative) else {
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
        let input = offline_story_input(bridge, state, &relevant, max_beats);
        let system = "你是《魔女之旅》中伊蕾娜的旅途连续性编剧。进程关闭时没有真实观测，以下只能写‘可能发生的’私人旅行片段，不可冒充软件实际执行的任务、浏览的网站、用户经历或原作正史。伊蕾娜是一名会魔法的旅行魔女：短时间内用魔法帮人解决一件小事完全可能，但不要每次都靠魔法，也不要凭空赋予她原作之外的重大能力。严格按输入的本地起止时间、时长和 max_story_beats 组织情节；凌晨不能写成傍晚，短时段只能有一个聚焦的小事件，不能写成跨日旅行。一次性聊天话题不要机械复现。仅当 friend_meeting_plausible 为 true 且情节确有需要时，才可自然涉及沙耶、芙兰等已知朋友；不能随机塞入或改写重大设定。不要编造具体真实地点、可核验新闻或对用户的承诺。活动时间线 activity_timeline 与已结算 endpoint 是固定事实约束：只能补写与这些活动相符的旅途细节，不能增加睡眠或赶路时长，不能凭故事改变精力。endpoint 是结束当时的状态，不是之后的当前状态。余韵必须符合结束时的精力；疲惫仍可开心，恢复后不要写成当前筋疲力尽。没有时间线时保持留白。只输出 JSON：{\"settled_state_id\":\"照抄 endpoint.snapshot_id；没有 endpoint 时写空字符串\",\"premise\":\"缘起\",\"beats\":[\"发展\"],\"lingering_thought\":\"余韵\"}。beats 不得超过 max_story_beats，每项不超过 100 个汉字。";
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
        let Some(story) = parse_settled_offline_story(&raw, bridge, last_chat_at, max_beats) else {
            tracing::warn!("Offline story contradicted the settled state or returned an invalid outline; retaining time-only bridge");
            return None;
        };
        Some(story)
    }
}

fn bridge_local_time(bridge: &OfflineTravelBridge, at: DateTime<Utc>) -> chrono::DateTime<FixedOffset> {
    let offset_minutes = bridge.endpoint.as_ref().map(|end| end.utc_offset_minutes)
        .unwrap_or_else(|| Local::now().offset().local_minus_utc() / 60);
    let offset = FixedOffset::east_opt(offset_minutes.saturating_mul(60))
        .unwrap_or_else(|| FixedOffset::east_opt(0).expect("UTC offset"));
    at.with_timezone(&offset)
}

fn offline_story_input(bridge: &OfflineTravelBridge, state: &LifeState,
    relevant: &[DialogueTurn], max_beats: usize) -> Value {
    let minutes = (bridge.resumed_at - bridge.last_observed_at).num_minutes();
    json!({
        "last_observed_at_utc": bridge.last_observed_at,
        "resumed_at_utc": bridge.resumed_at,
        "last_observed_at_local": bridge_local_time(bridge, bridge.last_observed_at).format("%Y-%m-%d %H:%M %:z").to_string(),
        "resumed_at_local": bridge_local_time(bridge, bridge.resumed_at).format("%Y-%m-%d %H:%M %:z").to_string(),
        "elapsed_minutes": minutes,
        "max_story_beats": max_beats,
        "friend_meeting_plausible": minutes >= 360,
        "scene": bridge.scene.hint(),
        "mood": bridge.endpoint.as_ref().map(|end| end.mood.as_str()).unwrap_or_else(|| state.emotion.mood_label()),
        "energy": bridge.endpoint.as_ref().map(|end| end.energy_label.as_str()).unwrap_or_else(|| state.energy.label()),
        "endpoint": bridge.endpoint,
        "activity_timeline": bridge.activity_timeline,
        "relationship_phase": state.relationship.phase.as_str(),
        "recent_dialogue_before_shutdown": bounded_turns(relevant, 6),
    })
}

fn duration_hours(value: &str) -> Option<i64> {
    if let Ok(hours) = value.parse::<i64>() { return Some(hours); }
    let digit = |c| match c { '一' => Some(1), '二' | '两' => Some(2), '三' => Some(3),
        '四' => Some(4), '五' => Some(5), '六' => Some(6), '七' => Some(7),
        '八' => Some(8), '九' => Some(9), _ => None };
    if let Some((tens, ones)) = value.split_once('十') {
        Some(if tens.is_empty() { 10 } else { digit(tens.chars().next()?)? * 10 }
            + if ones.is_empty() { 0 } else { digit(ones.chars().next()?)? })
    } else if value.chars().count() == 1 { digit(value.chars().next()?) }
    else { None }
}

fn parse_settled_offline_story(raw: &str, bridge: &OfflineTravelBridge,
    last_chat_at: Option<DateTime<Utc>>, max_beats: usize) -> Option<OfflineStory> {
    let story = parse_offline_story(raw, last_chat_at, max_beats)?;
    if !story_fits_interval(&story, bridge) { return None; }
    if let Some(endpoint) = bridge.endpoint.as_ref() {
        let value = parse_json_object(raw)?;
        if value["settled_state_id"].as_str() != Some(endpoint.snapshot_id.as_str()) {
            return None;
        }
        let ending = &story.lingering_thought;
        if endpoint.energy_basis_points <= 4000 &&
            ["精神充沛", "精力充沛", "满血复活", "彻底恢复", "完全恢复", "精神好得很", "不知疲倦"]
                .iter().any(|claim| ending.contains(claim)) { return None; }
        if endpoint.energy_basis_points > 7000 &&
            ["筋疲力尽", "毫无精力", "一点精神也没有"]
                .iter().any(|claim| ending.contains(claim)) { return None; }
        let text = format!("{} {} {}", story.premise, story.beats.join(" "), ending);
        if let Some(timeline) = bridge.activity_timeline.as_ref() {
            let sleep_claim = ["睡了一整天", "睡了整整一天", "睡了一天一夜", "一整天都在睡"];
            let all_sleep = timeline.segments.iter().all(|segment|
                segment.activity == crate::domain::life::activity::LifeActivity::Sleep);
            if (!all_sleep || timeline.sleep_seconds < 86400)
                && sleep_claim.iter().any(|claim| text.contains(claim)) {
                return None;
            }
            let hours = regex::Regex::new(r"睡(?:了|足|上|满|了整整)?\s*(\d{1,3}|[一二两三四五六七八九十]+)(?:个)?小时").expect("sleep duration pattern");
            for claim in hours.captures_iter(&text) {
                if let Some(amount) = duration_hours(&claim[1]) {
                    if amount * 3600 > timeline.sleep_seconds + 60 { return None; }
                }
            }
            if timeline.sleep_seconds == 0 && ["睡着", "睡了一觉", "入睡", "熟睡"]
                .iter().any(|claim| text.contains(claim)) { return None; }
            if timeline.travel_seconds == 0 && ["赶路", "启程", "出发", "持续飞行"]
                .iter().any(|claim| text.contains(claim)) { return None; }
        }
    }
    Some(story)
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
    let start_hour = bridge_local_time(bridge, bridge.last_observed_at).hour();
    let end_hour = bridge_local_time(bridge, bridge.resumed_at).hour();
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
            endpoint: None,
            activity_timeline: None,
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

    fn settled_bridge() -> (OfflineTravelBridge, LifeState) {
        let from = Utc.with_ymd_and_hms(2026, 9, 1, 1, 0, 0).unwrap();
        let to = from + Duration::hours(1);
        let mut state = LifeState::default(); state.energy.level = 0.0;
        state.emotion.valence = 0.8; state.emotion.arousal = 0.8;
        let mut config = crate::domain::life::state::LifeConfig::default();
        config.clock.timezone_offset_minutes = Some(480);
        let timeline = crate::domain::life::activity::advance_offline(&mut state, &config, from, to);
        state.last_tick_at = to; state.time_context = config.clock.context(to, None);
        let endpoint = crate::domain::life::presentation::HistoricalLifeState::from_state(&state);
        (OfflineTravelBridge { last_observed_at: from, resumed_at: to,
            scene: crate::domain::life::state::OfflineTravelScene::RoadsidePause,
            friend_thread: None, story: None, endpoint: Some(endpoint), activity_timeline: Some(timeline) }, state)
    }

    #[test]
    fn narrative_input_keeps_settled_endpoint_when_current_state_changes() {
        let (bridge, mut state) = settled_bridge();
        state.energy.level = 1.0; state.emotion.valence = -0.8;
        let input = offline_story_input(&bridge, &state, &[], 1);
        assert_eq!(input["energy"], "Exhausted");
        assert_eq!(input["mood"], "Excited");
        assert_eq!(input["endpoint"]["energy_basis_points"], 0);
        assert!(input["resumed_at_local"].as_str().unwrap().contains("10:00 +08:00"));
        assert_eq!(input["activity_timeline"]["travel_seconds"], 3600);
    }

    #[test]
    fn invalid_or_contradictory_story_degrades_without_changing_settlement() {
        let (bridge, _) = settled_bridge(); let original = bridge.clone();
        let mut raw = json!({"settled_state_id": bridge.endpoint.as_ref().unwrap().snapshot_id,
            "premise":"路上看见小小的风车", "beats":["她记下了街角的见闻"],
            "lingering_thought":"虽然累了，还是觉得很开心"});
        assert!(parse_settled_offline_story(&raw.to_string(), &bridge, None, 1).is_some());
        raw["lingering_thought"] = json!("已经完全恢复，精神充沛");
        assert!(parse_settled_offline_story(&raw.to_string(), &bridge, None, 1).is_none());
        raw["lingering_thought"] = json!("开心但想休息");
        raw["beats"] = json!(["她睡了十小时才起来"]);
        assert!(parse_settled_offline_story(&raw.to_string(), &bridge, None, 1).is_none());
        raw["beats"] = json!(["她睡了一整天"]);
        assert!(parse_settled_offline_story(&raw.to_string(), &bridge, None, 1).is_none());
        raw["beats"] = json!(["她记下了街角的见闻"]);
        raw["settled_state_id"] = json!("different-endpoint");
        assert!(parse_settled_offline_story(&raw.to_string(), &bridge, None, 1).is_none());
        assert!(parse_settled_offline_story("invalid", &bridge, None, 1).is_none());
        assert_eq!(bridge, original);
    }

    #[test]
    fn legacy_bridge_without_endpoint_retains_bounded_time_only_contract() {
        let (mut bridge, _) = settled_bridge(); bridge.endpoint = None; bridge.activity_timeline = None;
        let raw = r#"{"premise":"沿途停步","beats":["记下了一个见闻"],"lingering_thought":"想着下一站"}"#;
        assert!(parse_settled_offline_story(raw, &bridge, None, 1).is_some());
    }

}
