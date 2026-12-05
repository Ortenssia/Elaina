//! Empty-stage visual novel scene compiler, environment transition probe,
//! 0 ms weather/atmosphere inference, and opening greeting speech cleanup.

use crate::domain::stage::StageBeat;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SceneTransitionSpec {
    pub scene_tag: String,
    pub lighting: Option<String>,
    pub bgm_mood: Option<String>,
    pub weather: String,
    pub prompt_hint: String,
    pub tag_changed: bool,
}

/// Infer lightweight particle weather (`rain | snow | embers | sakura | dust | none`)
/// from scene tags, lighting, BGM mood, and narrative text.
pub fn infer_weather_from_context(
    scene_tag: Option<&str>,
    lighting: Option<&str>,
    bgm_mood: Option<&str>,
    narrative_text: &str,
) -> &'static str {
    let haystack = format!(
        "{} {} {} {}",
        scene_tag.unwrap_or(""),
        lighting.unwrap_or(""),
        bgm_mood.unwrap_or(""),
        narrative_text
    )
    .to_ascii_lowercase();
    let combined_raw = format!(
        "{} {} {} {}",
        scene_tag.unwrap_or(""),
        lighting.unwrap_or(""),
        bgm_mood.unwrap_or(""),
        narrative_text
    );

    if haystack.contains("snow")
        || haystack.contains("blizzard")
        || combined_raw.contains("雪")
        || combined_raw.contains("风霜")
        || combined_raw.contains("暴风雪")
    {
        return "snow";
    }
    if haystack.contains("rain")
        || haystack.contains("storm")
        || haystack.contains("drizzle")
        || combined_raw.contains("雨")
        || combined_raw.contains("暴雨")
    {
        return "rain";
    }
    if haystack.contains("hearth")
        || haystack.contains("fireplace")
        || haystack.contains("campfire")
        || haystack.contains("ember")
        || combined_raw.contains("炉火")
        || combined_raw.contains("篝火")
        || combined_raw.contains("壁炉")
        || combined_raw.contains("火星")
    {
        return "embers";
    }
    if haystack.contains("sakura")
        || haystack.contains("cherry")
        || haystack.contains("petal")
        || combined_raw.contains("樱")
        || combined_raw.contains("花瓣")
    {
        return "sakura";
    }
    if haystack.contains("library")
        || haystack.contains("sunset")
        || haystack.contains("dusk")
        || haystack.contains("morning")
        || combined_raw.contains("黄昏")
        || combined_raw.contains("书店")
        || combined_raw.contains("图书馆")
        || combined_raw.contains("晨光")
    {
        return "dust";
    }
    "none"
}

/// Resolve whether the active beat (or player action) warrants an immediate
/// atmosphere update and/or asynchronous background plate generation.
pub fn resolve_scene_transition(
    user_text: &str,
    beat: &StageBeat,
    current_scene_tag: Option<&str>,
    current_lighting: Option<&str>,
    current_bgm_mood: Option<&str>,
    has_background: bool,
) -> Option<SceneTransitionSpec> {
    if let Some(directive) = beat.scene_directive.as_ref() {
        let next_tag = sanitize_scene_tag(&directive.scene_tag);
        let tag_changed = current_scene_tag != Some(next_tag.as_str());
        let lighting = directive
            .lighting
            .clone()
            .filter(|s| !s.trim().is_empty())
            .or_else(|| current_lighting.map(ToOwned::to_owned));
        let bgm_mood = directive
            .bgm_mood
            .clone()
            .filter(|s| !s.trim().is_empty())
            .or_else(|| current_bgm_mood.map(ToOwned::to_owned));
        let lighting_changed = lighting.as_deref() != current_lighting;
        if tag_changed || lighting_changed || !has_background {
            let hint = directive
                .prompt_hint
                .clone()
                .filter(|p| !p.trim().is_empty())
                .unwrap_or_else(|| next_tag.replace('_', " "));
            let weather = infer_weather_from_context(
                Some(&next_tag),
                lighting.as_deref(),
                bgm_mood.as_deref(),
                &format!("{user_text} {}", beat.display_text),
            )
            .to_string();
            return Some(SceneTransitionSpec {
                scene_tag: next_tag,
                lighting,
                bgm_mood,
                weather,
                prompt_hint: hint,
                tag_changed,
            });
        }
        return None;
    }

    // Fallback probe: inspect player `*...*` stage actions and beat narration
    // for explicit environment/weather transitions when `sceneDirective` was omitted.
    let probe_text = format!("{user_text}\n{}", beat.display_text);
    if let Some((probed_tag, probed_lighting, probed_bgm, probed_hint)) =
        probe_environment_cue(&probe_text)
    {
        let tag_changed = current_scene_tag != Some(probed_tag);
        let lighting_changed = current_lighting != Some(probed_lighting);
        if tag_changed || lighting_changed || !has_background {
            let weather = infer_weather_from_context(
                Some(probed_tag),
                Some(probed_lighting),
                Some(probed_bgm),
                &probe_text,
            )
            .to_string();
            return Some(SceneTransitionSpec {
                scene_tag: probed_tag.to_string(),
                lighting: Some(probed_lighting.to_string()),
                bgm_mood: Some(probed_bgm.to_string()),
                weather,
                prompt_hint: probed_hint.to_string(),
                tag_changed,
            });
        }
    }

    None
}

/// Strip character names and inject strict uninhabited empty-stage constraints so
/// backdrop generation never paints a duplicate character behind foreground sprites.
pub fn compile_empty_stage_backdrop_prompt(
    scene_tag: &str,
    lighting: Option<&str>,
    prompt_hint: Option<&str>,
    forbidden_names: &[&str],
) -> String {
    let raw_hint = prompt_hint
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToOwned::to_owned)
        .unwrap_or_else(|| scene_tag.replace('_', " "));

    let mut clean_hint = raw_hint;
    for name in forbidden_names {
        let token = name.trim();
        if token.chars().count() < 2 {
            continue;
        }
        clean_hint = strip_case_insensitive_ascii(&clean_hint, token);
    }
    let clean_hint = clean_hint.split_whitespace().collect::<Vec<_>>().join(" ");
    let clean_hint = if clean_hint.is_empty() {
        scene_tag.replace('_', " ")
    } else {
        clean_hint
    };
    let light = lighting
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("cinematic");

    format!(
        "Anime visual novel background art, Makoto Shinkai and Violet Evergarden painterly aesthetic, empty environment, uninhabited, no humans, no characters, no people, wide architectural establishing shot, {clean_hint}, {light} lighting, detailed atmosphere"
    )
}

/// Strip `*action*` and stage parentheticals from a card's opening greeting so
/// TTS speaks natural dialogue lines rather than narration markers.
pub fn clean_opening_speech_text(first_mes: &str) -> String {
    let mut out = String::with_capacity(first_mes.len());
    let mut in_asterisk = false;
    let mut paren_depth = 0usize;
    let mut bracket_depth = 0usize;

    for ch in first_mes.chars() {
        match ch {
            '*' => {
                in_asterisk = !in_asterisk;
            }
            '(' | '（' => {
                paren_depth = paren_depth.saturating_add(1);
            }
            ')' | '）' => {
                paren_depth = paren_depth.saturating_sub(1);
            }
            '[' | '【' => {
                bracket_depth = bracket_depth.saturating_add(1);
            }
            ']' | '】' => {
                bracket_depth = bracket_depth.saturating_sub(1);
            }
            _ if !in_asterisk && paren_depth == 0 && bracket_depth == 0 => {
                out.push(ch);
            }
            _ => {}
        }
    }

    let cleaned = out.split_whitespace().collect::<Vec<_>>().join(" ");
    let trimmed = cleaned.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    trimmed.chars().take(220).collect()
}

fn sanitize_scene_tag(raw: &str) -> String {
    let cleaned: String = raw
        .trim()
        .to_ascii_lowercase()
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
        .collect();
    let collapsed = cleaned
        .split('_')
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join("_");
    if collapsed.is_empty() {
        "story_scene".into()
    } else {
        collapsed
    }
}

fn strip_case_insensitive_ascii(text: &str, needle: &str) -> String {
    if needle.is_ascii() && text.is_ascii() {
        let lower_text = text.to_ascii_lowercase();
        let lower_needle = needle.to_ascii_lowercase();
        let mut out = String::with_capacity(text.len());
        let mut idx = 0usize;
        while let Some(found) = lower_text[idx..].find(&lower_needle) {
            out.push_str(&text[idx..idx + found]);
            idx += found + lower_needle.len();
        }
        out.push_str(&text[idx..]);
        out
    } else {
        text.replace(needle, "")
    }
}

fn probe_environment_cue(
    text: &str,
) -> Option<(&'static str, &'static str, &'static str, &'static str)> {
    let lower = text.to_ascii_lowercase();
    let cues: &[(&[&str], &str, &str, &str, &str)] = &[
        (
            &["暴雨", "下雪", "飘雪", "暴风雪", "snow", "blizzard"],
            "snowy_town_street",
            "cold_moonlight",
            "snow_wind",
            "cobblestone European street under falling snow at night, warm lantern glow on empty stone facades",
        ),
        (
            &["雨夜", "下雨", "推开酒馆木门", "暴雨夜", "rainy street", "rainstorm"],
            "rainy_cobbled_street",
            "cool_rain_night",
            "soft_rain",
            "wet cobblestone alleyway under steady night rain, glowing tavern windows, puddles reflecting lanterns",
        ),
        (
            &["炉火", "壁炉", "酒馆", "红茶", "tavern", "fireplace", "hearth"],
            "warm_tavern_hearth",
            "warm_fireplace",
            "crackling_hearth",
            "cozy timber inn interior with glowing stone fireplace, wooden booth, teacups, rainy windowpane",
        ),
        (
            &["森林", "林间", "林道", "forest", "woods", "clearing"],
            "emerald_forest_path",
            "dappled_sunlight",
            "forest_breeze",
            "sunlit enchanted forest clearing with tall moss trees and mist-veiled dirt trail",
        ),
        (
            &["海港", "码头", "甲板", "船舱", "harbor", "port", "deck"],
            "misty_harbor_pier",
            "warm_dusk",
            "ocean_waves",
            "wooden harbor pier and sailing masts silhouetted against amber twilight sea",
        ),
        (
            &["图书馆", "书店", "书架", "library", "bookstore"],
            "candlelit_old_library",
            "warm_candlelight",
            "quiet_strings",
            "vaulted vintage wooden library lined with towering bookshelves and reading desk lamp",
        ),
        (
            &["樱花", "sakura", "cherry blossom"],
            "sakura_hill_promenade",
            "soft_morning",
            "gentle_breeze",
            "stone promenade lined with blooming cherry trees and drifting pink petals",
        ),
    ];

    for (keywords, tag, lighting, bgm, hint) in cues {
        if keywords
            .iter()
            .any(|kw| text.contains(kw) || lower.contains(kw))
        {
            return Some((tag, lighting, bgm, hint));
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::stage::{PresenceLevel, SceneDirective, StageSurface, STAGE_BEAT_SCHEMA_ID};

    fn sample_beat(display: &str, directive: Option<SceneDirective>) -> StageBeat {
        StageBeat {
            schema_id: STAGE_BEAT_SCHEMA_ID.into(),
            sequence: 1,
            surface: StageSurface::Theater,
            speaker_id: "伊蕾娜".into(),
            display_text: display.into(),
            speech_text: "hello".into(),
            speech_language: "ja".into(),
            emotion: "gentle".into(),
            motion: "none".into(),
            posture: None,
            pause_after_ms: 250,
            presence_level: PresenceLevel::L3Dialogue,
            camera: None,
            scene_directive: directive,
            final_beat: true,
        }
    }

    #[test]
    fn empty_stage_compiler_strips_character_names_and_enforces_uninhabited_template() {
        let prompt = compile_empty_stage_backdrop_prompt(
            "inn_hearth",
            Some("warm_candle"),
            Some("Elaina sitting by a cozy hearth inside the wooden tavern"),
            &["Elaina", "伊蕾娜"],
        );
        assert!(!prompt.to_ascii_lowercase().contains("elaina"));
        assert!(prompt.contains("uninhabited"));
        assert!(prompt.contains("no characters"));
        assert!(prompt.contains("warm_candle lighting"));
    }

    #[test]
    fn probes_environment_changes_when_scene_directive_is_omitted() {
        let beat = sample_beat("门外冷风卷着雪片吹了进来。", None);
        let transition = resolve_scene_transition(
            "*推开旅店的木门，走进飘雪的夜街*",
            &beat,
            Some("opening_scene"),
            Some("warm_dusk"),
            Some("gentle_ambient"),
            false,
        )
        .expect("environment probe should detect snowy street");
        assert_eq!(transition.scene_tag, "snowy_town_street");
        assert_eq!(transition.weather, "snow");

        let explicit = sample_beat(
            "抵达码头。",
            Some(SceneDirective {
                scene_tag: "harbor_pier".into(),
                lighting: Some("rain_night".into()),
                bgm_mood: Some("soft_rain".into()),
                prompt_hint: Some("rainy stone pier with lanterns".into()),
                generate_cg: false,
            }),
        );
        let spec = resolve_scene_transition(
            "继续往前走",
            &explicit,
            Some("opening_scene"),
            Some("warm_dusk"),
            Some("gentle_ambient"),
            true,
        )
        .unwrap();
        assert_eq!(spec.scene_tag, "harbor_pier");
        assert_eq!(spec.weather, "rain");
    }

    #[test]
    fn cleans_stage_actions_from_opening_speech_text() {
        let cleaned = clean_opening_speech_text(
            "*轻轻合上手中的笔记本* 外面的雨看来一时半会儿停不了呢。（微笑看着你）",
        );
        assert_eq!(cleaned, "外面的雨看来一时半会儿停不了呢。");
    }
}
