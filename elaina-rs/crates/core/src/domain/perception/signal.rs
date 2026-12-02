//! Cross-OS Tier 0 ambient signal contracts with explicit capability honesty.

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SensorSupport {
    Supported,
    Degraded,
    Unsupported,
    Unknown,
}

impl Default for SensorSupport {
    fn default() -> Self {
        Self::Unknown
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ActivityKind {
    Coding,
    Writing,
    Reading,
    Browsing,
    Gaming,
    MediaWatching,
    MusicListening,
    MeetingOrCall,
    CreativeWork,
    Chatting,
    Idle,
    Unknown,
}

impl ActivityKind {
    pub fn is_deep_focus(self) -> bool {
        matches!(
            self,
            Self::Coding | Self::Writing | Self::Reading | Self::CreativeWork
        )
    }

    /// Backwards-compatible coarse bucket for existing Lumos `EnvironmentState`.
    pub fn legacy_bucket(self) -> &'static str {
        match self {
            Self::Coding | Self::Writing | Self::CreativeWork => "Editor",
            Self::Gaming => "Game",
            Self::Browsing | Self::Reading | Self::MediaWatching => "Browser",
            Self::Idle | Self::Unknown => "Unknown",
            Self::MusicListening | Self::MeetingOrCall | Self::Chatting => "Other",
        }
    }

    pub fn label_zh(self) -> &'static str {
        match self {
            Self::Coding => "写代码/开发",
            Self::Writing => "写作/整理文档",
            Self::Reading => "阅读/查资料",
            Self::Browsing => "浏览网页",
            Self::Gaming => "玩游戏",
            Self::MediaWatching => "看视频/番剧",
            Self::MusicListening => "听音乐",
            Self::MeetingOrCall => "通话/会议中",
            Self::CreativeWork => "创作/设计",
            Self::Chatting => "聊天/社交",
            Self::Idle => "暂时离开/休息",
            Self::Unknown => "日常使用电脑",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MediaTrackInfo {
    pub title: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub artist: Option<String>,
    pub is_playing: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_app: Option<String>,
}

/// Unfiltered Tier 0 reading produced by an OS sensor before `PrivacyGuard` redacts it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RawEnvironmentSample {
    pub support: SensorSupport,
    pub idle_ms: u64,
    pub process_name: Option<String>,
    pub window_title: Option<String>,
    pub in_meeting_or_call: bool,
    pub media: Option<MediaTrackInfo>,
}

/// Privacy-sanitized ambient snapshot safe to feed into `MomentDetector`,
/// `SharedContextStream`, Presence engine, and dialogue prompts.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AmbientSignal {
    pub observed_at: DateTime<Utc>,
    pub support: SensorSupport,
    pub privacy_redacted: bool,
    pub close_eyes_active: bool,
    pub activity: ActivityKind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub app_label: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sanitized_topic: Option<String>,
    pub idle_ms: u64,
    pub in_meeting_or_call: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub media: Option<MediaTrackInfo>,
    pub local_hour: u8,
}
