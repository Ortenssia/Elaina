//! Small whole-input grammars. A miss always returns to contextual dialogue.
use super::turn_policy::{DialogueTurnContext, DialogueTurnOrigin};
use regex::Regex;
use std::sync::OnceLock;

pub(crate) fn direct_routes_allowed(context: &DialogueTurnContext) -> bool {
    context.origin == DialogueTurnOrigin::Direct
        && context.tool_policy.is_none()
        && context
            .rp
            .as_ref()
            .is_none_or(|rp| rp.mode == crate::domain::rp::RpMode::Companion)
}

pub(crate) fn normalized_command(input: &str) -> String {
    input
        .trim()
        .trim_end_matches(['。', '.', '!', '！'])
        .trim()
        .to_lowercase()
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) enum VolumeIntent {
    Set(i32),
    Adjust(i32),
    Mute,
    Unmute,
}

pub(crate) fn parse_volume_intent(input: &str) -> Option<VolumeIntent> {
    let text = normalized_command(input);
    match text.as_str() {
        "系统静音" | "将系统静音" | "把系统静音" | "mute system volume" => {
            return Some(VolumeIntent::Mute)
        }
        "取消系统静音" | "恢复系统音量" | "unmute system volume" => {
            return Some(VolumeIntent::Unmute)
        }
        "调大系统音量" | "系统音量调大一点" | "increase system volume" => {
            return Some(VolumeIntent::Adjust(10))
        }
        "调小系统音量" | "系统音量调小一点" | "decrease system volume" => {
            return Some(VolumeIntent::Adjust(-10))
        }
        _ => {}
    }
    static SET: OnceLock<Regex> = OnceLock::new();
    let pattern = SET.get_or_init(|| {
        Regex::new(r"^(?:请)?(?:把|将)?系统音量\s*(?:调到|设为|设置为|调至)\s*([0-9]{1,3})\s*%?$")
            .unwrap()
    });
    static EN_SET: OnceLock<Regex> = OnceLock::new();
    let english = EN_SET.get_or_init(|| {
        Regex::new(r"^(?:please )?set system volume to ([0-9]{1,3})\s*%$").unwrap()
    });
    let captures = pattern
        .captures(&text)
        .or_else(|| english.captures(&text))?;
    let value = captures[1].parse::<i32>().ok()?;
    (value <= 100).then_some(VolumeIntent::Set(value))
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) enum WardrobeIntent {
    ChangeTo(String),
}
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct WardrobeCatalogEntry {
    pub canonical_name: String,
    pub aliases: Vec<String>,
}

pub(crate) fn parse_wardrobe_intent(
    input: &str,
    catalog: &[WardrobeCatalogEntry],
) -> Option<WardrobeIntent> {
    let text = normalized_command(input);
    let action = text.strip_prefix("请").unwrap_or(&text);
    let target = ["换上", "换成", "穿上", "更换为"]
        .iter()
        .find_map(|verb| action.strip_prefix(verb))?
        .trim();
    let mut matches = catalog.iter().filter(|entry| {
        entry
            .aliases
            .iter()
            .chain(std::iter::once(&entry.canonical_name))
            .any(|alias| alias.to_lowercase() == target)
    });
    let matched = matches.next()?;
    if matches.any(|other| other.canonical_name != matched.canonical_name) {
        return None;
    }
    Some(WardrobeIntent::ChangeTo(matched.canonical_name.clone()))
}

pub(crate) fn detect_language_override(input: &str) -> Option<&'static str> {
    // Quotes, conditionals and questions are never parsed as directives. A
    // language clause may be followed by another request, which stays intact.
    if input.contains(['“', '”', '「', '」', '『', '』', '"', '\'', '?', '？'])
        || ["如果", "假如", "当我", "if ", "when "]
            .iter()
            .any(|s| input.to_lowercase().contains(s))
    {
        return None;
    }
    let mut selected = None;
    for clause in input.split(['，', ',', '。', ';', '；', '\n']) {
        let normalized = normalized_command(clause);
        let clause = normalized.strip_prefix("请").unwrap_or(&normalized);
        let candidate = match clause {
            "说中文" | "用中文说" | "中文回复" | "说中国话" | "用中文" | "speak chinese"
            | "reply in chinese" | "talk in chinese" | "use chinese" => Some("zh"),
            "说日语"
            | "用日语说"
            | "日语回复"
            | "日本語で話して"
            | "日本語で"
            | "にほんごで"
            | "日本語で話す"
            | "日本語しゃべって"
            | "speak japanese"
            | "reply in japanese"
            | "talk in japanese"
            | "use japanese" => Some("ja"),
            "说英语" | "用英语说" | "用英文说" | "英语回复" | "英文回复" | "说英文"
            | "speak english" | "reply in english" | "talk in english" | "use english" => {
                Some("en")
            }
            _ => None,
        };
        if let Some(language) = candidate {
            if selected.is_some_and(|previous| previous != language) {
                return None;
            }
            selected = Some(language);
        }
    }
    selected
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn volume_requires_a_complete_explicit_system_command() {
        for input in [
            "不要静音",
            "别把系统音量调低",
            "为什么没声音？",
            "静音",
            "声音小一点",
            "把系统音量设为30%，再换衣服",
            "如果把系统音量设为30%",
            "把系统音量设为130%",
            "系统静音吗",
            "把系统音量设为30% 😊",
        ] {
            assert_eq!(parse_volume_intent(input), None, "{input}");
        }
        assert_eq!(
            parse_volume_intent("把系统音量设为 30%！"),
            Some(VolumeIntent::Set(30))
        );
        assert_eq!(
            parse_volume_intent("Set system volume to 0%"),
            Some(VolumeIntent::Set(0))
        );
        assert_eq!(
            parse_volume_intent("取消系统静音"),
            Some(VolumeIntent::Unmute)
        );
    }
    #[test]
    fn language_clauses_preserve_negation_and_ambiguity() {
        for input in [
            "不要说中文",
            "说英语是什么意思",
            "如果我说中文",
            "“说中文”",
            "说中文，说英语",
            "can you speak english?",
        ] {
            assert_eq!(detect_language_override(input), None, "{input}");
        }
        assert_eq!(detect_language_override("不要说中文，日本語で"), Some("ja"));
        assert_eq!(
            detect_language_override("请说中文，然后查一下天气"),
            Some("zh")
        );
    }
    #[test]
    fn restricted_turns_never_use_local_action_routes() {
        assert!(direct_routes_allowed(&DialogueTurnContext::direct()));
        assert!(!direct_routes_allowed(&DialogueTurnContext::timed_roast()));
        let mut turn = DialogueTurnContext::direct();
        turn.tool_policy = Some(super::super::turn_policy::DialogueTurnToolPolicy::no_tools());
        assert!(!direct_routes_allowed(&turn));
    }
    #[test]
    fn wardrobe_requires_unique_complete_name() {
        let mut catalog = vec![WardrobeCatalogEntry {
            canonical_name: "私服".into(),
            aliases: vec!["便服".into()],
        }];
        assert_eq!(
            parse_wardrobe_intent("请换上便服！", &catalog),
            Some(WardrobeIntent::ChangeTo("私服".into()))
        );
        for input in [
            "不要换上便服",
            "换上便服然后静音",
            "为什么换上便服",
            "换回刚才那套",
            "换一套",
            "换上便服吗？",
        ] {
            assert_eq!(parse_wardrobe_intent(input, &catalog), None);
        }
        catalog.push(WardrobeCatalogEntry {
            canonical_name: "另一套".into(),
            aliases: vec!["便服".into()],
        });
        assert_eq!(parse_wardrobe_intent("换上便服", &catalog), None);
    }
}
