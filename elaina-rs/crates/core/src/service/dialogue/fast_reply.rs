use super::intent_policy::normalized_command;
use serde::Deserialize;
use std::path::Path;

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
    /// Canonical configuration wins, even when invalid. Legacy data is read
    /// only when canonical configuration is absent; loading never migrates files.
    pub fn load_from_root(root: &Path) -> Self {
        let canonical = root.join("Config").join("fast_replies.yaml");
        match std::fs::metadata(&canonical) {
            Ok(_) => Self::load(&canonical),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                Self::load(&root.join("Data").join("fast_replies.yaml"))
            }
            Err(error) => {
                tracing::warn!(%error, "Quick reply configuration unavailable");
                Self { entries: vec![] }
            }
        }
    }
    pub fn load(config_path: &Path) -> Self {
        let entries = match std::fs::read_to_string(config_path) {
            Ok(text) => match serde_yaml::from_str::<FastReplyConfig>(&text) {
                Ok(config) => {
                    tracing::debug!(path = %config_path.display(), "Quick reply source selected");
                    config.fast_replies
                }
                Err(error) => {
                    tracing::warn!(%error, path = %config_path.display(), "Invalid quick reply configuration; disabled");
                    vec![]
                }
            },
            Err(error) => {
                if error.kind() != std::io::ErrorKind::NotFound {
                    tracing::warn!(%error, "Quick replies unavailable");
                }
                vec![]
            }
        };
        Self { entries }
    }
    pub(crate) fn is_candidate(user_text: &str) -> bool {
        let clean = normalized_command(user_text);
        matches!(
            clean.as_str(),
            "你好"
                | "早上好"
                | "早啊"
                | "晚上好"
                | "下午好"
                | "哈喽"
                | "嗨"
                | "谢谢"
                | "多谢"
                | "谢谢你"
                | "辛苦了"
                | "hello"
                | "hi"
                | "thank you"
                | "thanks"
        )
    }
    pub fn get_fast_reply(&self, user_text: &str) -> Option<(String, String, Option<String>)> {
        let clean = normalized_command(user_text);
        if !Self::is_candidate(user_text) {
            return None;
        }
        self.entries
            .iter()
            .find(|entry| {
                entry
                    .triggers
                    .iter()
                    .any(|trigger| normalized_command(trigger) == clean)
                    && !entry.reply_zh.trim().is_empty()
                    && !entry.reply_ja.trim().is_empty()
            })
            .map(|entry| {
                (
                    entry.reply_zh.clone(),
                    entry.reply_ja.clone(),
                    entry.audio_path.clone(),
                )
            })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn exact_greetings_do_not_swallow_requests_or_quoted_text() {
        let manager = FastReplyManager {
            entries: vec![FastReplyEntry {
                triggers: vec!["你好".into(), "唱歌".into()],
                reply_zh: "你好".into(),
                reply_ja: "こんにちは".into(),
                audio_path: None,
            }],
        };
        assert!(manager.get_fast_reply("你好！").is_some());
        for input in [
            "你好，帮我查一下天气",
            "不要说你好",
            "“你好”",
            "你好？",
            "唱歌",
            "你好 😊",
        ] {
            assert!(manager.get_fast_reply(input).is_none(), "{input}");
        }
    }
    #[test]
    fn canonical_precedence_and_invalid_configuration_never_activate_legacy() {
        let root = std::env::temp_dir().join(format!(
            "elaina-quick-reply-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir_all(root.join("Config")).unwrap();
        std::fs::create_dir_all(root.join("Data")).unwrap();
        let fixture = |reply: &str| {
            format!("fast_replies:\n  - triggers: [你好]\n    reply_zh: {reply}\n    reply_ja: こんにちは\n")
        };
        std::fs::write(root.join("Data/fast_replies.yaml"), fixture("旧配置")).unwrap();
        assert_eq!(
            FastReplyManager::load_from_root(&root)
                .get_fast_reply("你好")
                .unwrap()
                .0,
            "旧配置"
        );
        std::fs::write(root.join("Config/fast_replies.yaml"), fixture("新配置")).unwrap();
        assert_eq!(
            FastReplyManager::load_from_root(&root)
                .get_fast_reply("你好")
                .unwrap()
                .0,
            "新配置"
        );
        std::fs::write(root.join("Config/fast_replies.yaml"), "[invalid").unwrap();
        assert!(FastReplyManager::load_from_root(&root)
            .get_fast_reply("你好")
            .is_none());
        assert!(root.join("Data/fast_replies.yaml").exists());
        std::fs::remove_dir_all(root).unwrap();
    }
}
