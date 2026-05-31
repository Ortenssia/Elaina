use std::path::Path;

use regex::Regex;
use serde::Deserialize;

#[derive(Debug, Deserialize)]
struct FastReplyConfig {
    fast_replies: Vec<FastReplyEntry>,
}

#[derive(Debug, Deserialize, Clone)]
struct FastReplyEntry {
    triggers: Vec<String>,
    reply_zh: String,
    reply_ja: String,
    #[serde(default)]
    audio_path: Option<String>,
}

pub struct FastReplyManager {
    entries: Vec<FastReplyEntry>,
}

impl FastReplyManager {
    pub fn load(config_path: &Path) -> Self {
        let entries = std::fs::read_to_string(config_path)
            .ok()
            .and_then(|s| serde_yaml::from_str::<FastReplyConfig>(&s).ok())
            .map(|c| c.fast_replies)
            .unwrap_or_default();
        Self { entries }
    }

    /// Check if user text matches any fast reply trigger. Returns (reply_zh, reply_ja, optional audio_path).
    pub fn get_fast_reply(&self, user_text: &str) -> Option<(String, String, Option<String>)> {
        if self.entries.is_empty() || user_text.trim().is_empty() {
            return None;
        }

        let re = Regex::new(r"[^\w\s]").unwrap();
        let clean = re.replace_all(user_text, "").to_lowercase();

        for entry in &self.entries {
            for trigger in &entry.triggers {
                if clean.contains(&trigger.to_lowercase()) {
                    return Some((
                        entry.reply_zh.clone(),
                        entry.reply_ja.clone(),
                        entry.audio_path.clone(),
                    ));
                }
            }
        }

        None
    }
}
