//! Hard privacy guard & semantic classifier for Tier 0 OS signals.
//!
//! Runs BEFORE any signal enters `MomentDetector`, `SharedContextStream`, or LLM prompts.

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

use super::signal::{ActivityKind, AmbientSignal, RawEnvironmentSample, SensorSupport};

const BUILTIN_SENSITIVE_PATTERNS: &[&str] = &[
    // Password managers & authenticators
    "1password",
    "bitwarden",
    "keepass",
    "lastpass",
    "dashlane",
    "enpass",
    "authenticator",
    "authy",
    // Banking & payments
    "alipay",
    "wechat pay",
    "paypal",
    "stripe",
    "online banking",
    "internet banking",
    "网银",
    "支付宝",
    "银行",
    "付款",
    "收银台",
    "安全验证",
    // Incognito / private browsing
    "inprivate",
    "incognito",
    "private browsing",
    "无痕",
    "隐私浏览",
    "隐身模式",
    // Crypto / secrets
    "metamask",
    "phantom wallet",
    "ledger live",
    "助记词",
    "私钥",
];

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PrivacyGuard {
    /// One-key "close eyes / DND": masks all desktop and media observation immediately.
    pub close_eyes: bool,
    /// User-added process names or window title substrings to redact completely.
    #[serde(default)]
    pub custom_blacklist: Vec<String>,
}

impl PrivacyGuard {
    pub fn is_sensitive(&self, process_name: Option<&str>, window_title: Option<&str>) -> bool {
        let proc_lower = process_name.unwrap_or("").to_lowercase();
        let title_lower = window_title.unwrap_or("").to_lowercase();
        if BUILTIN_SENSITIVE_PATTERNS
            .iter()
            .any(|pat| proc_lower.contains(pat) || title_lower.contains(pat))
        {
            return true;
        }
        self.custom_blacklist
            .iter()
            .map(|p| p.trim().to_lowercase())
            .filter(|p| !p.is_empty())
            .any(|pat| proc_lower.contains(&pat) || title_lower.contains(&pat))
    }
}

/// Convert a raw OS reading into a privacy-safe `AmbientSignal`.
pub fn sanitize_sample(
    sample: &RawEnvironmentSample,
    guard: &PrivacyGuard,
    observed_at: DateTime<Utc>,
    local_hour: u8,
) -> AmbientSignal {
    if guard.close_eyes {
        return AmbientSignal {
            observed_at,
            support: sample.support,
            privacy_redacted: true,
            close_eyes_active: true,
            activity: ActivityKind::Unknown,
            app_label: None,
            sanitized_topic: None,
            idle_ms: sample.idle_ms,
            in_meeting_or_call: false,
            media: None,
            local_hour,
        };
    }

    if sample.idle_ms >= 300_000 {
        return AmbientSignal {
            observed_at,
            support: sample.support,
            privacy_redacted: false,
            close_eyes_active: false,
            activity: ActivityKind::Idle,
            app_label: None,
            sanitized_topic: None,
            idle_ms: sample.idle_ms,
            in_meeting_or_call: false,
            media: sample.media.clone(),
            local_hour,
        };
    }

    if guard.is_sensitive(
        sample.process_name.as_deref(),
        sample.window_title.as_deref(),
    ) {
        return AmbientSignal {
            observed_at,
            support: sample.support,
            privacy_redacted: true,
            close_eyes_active: false,
            activity: ActivityKind::Unknown,
            app_label: None,
            sanitized_topic: None,
            idle_ms: sample.idle_ms,
            in_meeting_or_call: false,
            media: None,
            local_hour,
        };
    }

    let proc_lower = sample
        .process_name
        .as_deref()
        .unwrap_or("")
        .to_lowercase();
    let title_raw = sample.window_title.as_deref().unwrap_or("").trim();
    let title_lower = title_raw.to_lowercase();

    let (activity, app_label) = classify_activity(
        &proc_lower,
        &title_lower,
        sample.in_meeting_or_call,
        sample.media.as_ref().is_some_and(|m| m.is_playing),
    );
    let sanitized_topic = sanitize_topic(title_raw, activity);

    AmbientSignal {
        observed_at,
        support: if sample.support == SensorSupport::Unknown && sample.window_title.is_some() {
            SensorSupport::Supported
        } else {
            sample.support
        },
        privacy_redacted: false,
        close_eyes_active: false,
        activity,
        app_label,
        sanitized_topic,
        idle_ms: sample.idle_ms,
        in_meeting_or_call: sample.in_meeting_or_call || activity == ActivityKind::MeetingOrCall,
        media: sample.media.clone(),
        local_hour,
    }
}

fn classify_activity(
    proc_lower: &str,
    title_lower: &str,
    in_meeting: bool,
    music_playing: bool,
) -> (ActivityKind, Option<String>) {
    if in_meeting
        || contains_any(
            proc_lower,
            &["zoom", "teams", "wemeet", "tencentmeeting", "feishu_meeting"],
        )
        || contains_any(title_lower, &["腾讯会议", "zoom meeting", "microsoft teams", "语音通话"])
    {
        return (ActivityKind::MeetingOrCall, Some("会议/通话".into()));
    }
    if contains_any(
        proc_lower,
        &[
            "code.exe",
            "cursor.exe",
            "windsurf.exe",
            "rustrover",
            "clion",
            "idea64",
            "pycharm",
            "devenv.exe",
            "zed",
            "nvim",
            "windowsterminal",
            "alacritty",
            "wezterm",
        ],
    ) || contains_any(
        title_lower,
        &[
            "visual studio code",
            "visual studio",
            "rustrover",
            "clion",
            "rider",
            "intellij",
            "cursor",
            "powershell",
            "cargo",
        ],
    ) {
        let label = if proc_lower.contains("code") || title_lower.contains("visual studio code") {
            "VS Code"
        } else if proc_lower.contains("cursor") || title_lower.contains("cursor") {
            "Cursor"
        } else if proc_lower.contains("rustrover") || title_lower.contains("rustrover") {
            "RustRover"
        } else if proc_lower.contains("terminal") || title_lower.contains("powershell") {
            "终端"
        } else {
            "代码编辑器"
        };
        return (ActivityKind::Coding, Some(label.into()));
    }
    if contains_any(
        proc_lower,
        &[
            "obsidian",
            "notion",
            "typora",
            "winword",
            "wps",
            "scrivener",
            "logseq",
        ],
    ) || contains_any(title_lower, &["obsidian", "notion", "typora", "word"])
    {
        return (ActivityKind::Writing, Some("文档/笔记".into()));
    }
    if contains_any(
        proc_lower,
        &["photoshop", "blender", "clipstudiopaint", "figma", "aseprite", "davinci", "premiere"],
    ) || contains_any(title_lower, &["photoshop", "blender", "figma", "clip studio"])
    {
        return (ActivityKind::CreativeWork, Some("创作软件".into()));
    }
    if contains_any(
        proc_lower,
        &["steam", "genshin", "starrail", "zenless", "minecraft", "cyberpunk", "eldenring", "league"],
    ) || contains_any(
        title_lower,
        &["steam", "genshin", "原神", "星穹铁道", "minecraft", "cyberpunk", "elden ring"],
    ) {
        return (ActivityKind::Gaming, Some("游戏".into()));
    }
    if contains_any(
        proc_lower,
        &["cloudmusic", "qqmusic", "spotify", "foobar2000", "applemusic", "lx-music"],
    ) || contains_any(title_lower, &["网易云音乐", "qq音乐", "spotify"])
    {
        return (ActivityKind::MusicListening, Some("音乐播放器".into()));
    }
    if contains_any(
        title_lower,
        &["bilibili", "哔哩哔哩", "youtube", "netflix", "twitch", "爱奇艺", "腾讯视频"],
    ) || contains_any(proc_lower, &["mpv", "vlc", "potplayer"])
    {
        return (ActivityKind::MediaWatching, Some("视频/番剧".into()));
    }
    if contains_any(
        proc_lower,
        &["wechat", "qq.exe", "discord", "telegram", "slack", "dingtalk"],
    ) || contains_any(title_lower, &["微信", "discord", "telegram", "slack"])
    {
        return (ActivityKind::Chatting, Some("聊天应用".into()));
    }
    if contains_any(
        proc_lower,
        &["chrome", "msedge", "firefox", "brave", "opera", "vivaldi", "arc"],
    ) || contains_any(title_lower, &["chrome", "edge", "firefox", "browser"])
    {
        if contains_any(title_lower, &["docs", "documentation", "arxiv", "github", "wikipedia", "pdf"]) {
            return (ActivityKind::Reading, Some("浏览器阅读".into()));
        }
        return (ActivityKind::Browsing, Some("浏览器".into()));
    }
    if music_playing {
        return (ActivityKind::MusicListening, None);
    }
    (ActivityKind::Unknown, None)
}

fn contains_any(haystack: &str, needles: &[&str]) -> bool {
    needles.iter().any(|needle| haystack.contains(needle))
}

/// Strip URLs, file paths, emails, and overly specific tokens while keeping a brief high-level topic.
fn sanitize_topic(raw_title: &str, activity: ActivityKind) -> Option<String> {
    if raw_title.is_empty()
        || matches!(
            activity,
            ActivityKind::Chatting | ActivityKind::MeetingOrCall | ActivityKind::Idle | ActivityKind::Unknown
        )
    {
        return None;
    }
    let cleaned: Vec<&str> = raw_title
        .split_whitespace()
        .filter(|token| {
            let lower = token.to_lowercase();
            !lower.starts_with("http://")
                && !lower.starts_with("https://")
                && !token.contains('@')
                && !token.contains(":\\")
                && !token.starts_with('/')
                && !lower.contains("token=")
                && !lower.contains("secret")
        })
        .collect();
    let joined = cleaned.join(" ");
    let trimmed: String = joined.chars().take(48).collect();
    let trimmed = trimmed.trim().to_string();
    if trimmed.is_empty() {
        None
    } else {
        Some(trimmed)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn redacts_password_managers_banking_and_incognito_completely() {
        let guard = PrivacyGuard::default();
        let now = Utc::now();
        for (proc_name, title) in [
            (Some("1Password.exe"), Some("Vault - Personal")),
            (Some("msedge.exe"), Some("招商银行网银 - 登录")),
            (Some("chrome.exe"), Some("Some Page - Incognito")),
            (Some("chrome.exe"), Some("搜索 - 无痕浏览")),
        ] {
            let sample = RawEnvironmentSample {
                support: SensorSupport::Supported,
                idle_ms: 1000,
                process_name: proc_name.map(Into::into),
                window_title: title.map(Into::into),
                in_meeting_or_call: false,
                media: None,
            };
            let sig = sanitize_sample(&sample, &guard, now, 14);
            assert!(sig.privacy_redacted, "expected redaction for {:?}", title);
            assert!(sig.app_label.is_none());
            assert!(sig.sanitized_topic.is_none());
            assert_eq!(sig.activity, ActivityKind::Unknown);
        }
    }

    #[test]
    fn close_eyes_masks_all_observation_and_media() {
        let guard = PrivacyGuard {
            close_eyes: true,
            custom_blacklist: Vec::new(),
        };
        let sample = RawEnvironmentSample {
            support: SensorSupport::Supported,
            idle_ms: 500,
            process_name: Some("Code.exe".into()),
            window_title: Some("elaina-rs - Visual Studio Code".into()),
            in_meeting_or_call: false,
            media: Some(super::super::MediaTrackInfo {
                title: "Song".into(),
                artist: Some("Artist".into()),
                is_playing: true,
                source_app: None,
            }),
        };
        let sig = sanitize_sample(&sample, &guard, Utc::now(), 21);
        assert!(sig.close_eyes_active);
        assert!(sig.privacy_redacted);
        assert!(sig.media.is_none());
        assert_eq!(sig.activity, ActivityKind::Unknown);
    }

    #[test]
    fn classifies_editor_and_strips_paths_from_topic() {
        let guard = PrivacyGuard::default();
        let sample = RawEnvironmentSample {
            support: SensorSupport::Supported,
            idle_ms: 0,
            process_name: Some("Code.exe".into()),
            window_title: Some("main.rs - C:\\Users\\secret\\proj - Visual Studio Code".into()),
            in_meeting_or_call: false,
            media: None,
        };
        let sig = sanitize_sample(&sample, &guard, Utc::now(), 16);
        assert!(!sig.privacy_redacted);
        assert_eq!(sig.activity, ActivityKind::Coding);
        assert_eq!(sig.activity.legacy_bucket(), "Editor");
        let topic = sig.sanitized_topic.unwrap();
        assert!(!topic.contains("C:\\"));
    }
}
