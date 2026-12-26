use std::path::{Path, PathBuf};
#[cfg(feature = "local-tts")]
use std::sync::{Arc, OnceLock};

#[cfg(feature = "local-tts")]
use elaina_tts_native::{IndexTts25Engine, INDEXTTS25_EMOTION_LABELS};
use serde_json::{json, Value};

use crate::infra::loader::paths::get_project_root;

pub const INDEXTTS25_PROVIDER_ID: &str = "indextts25-native";

#[cfg(not(feature = "local-tts"))]
const INDEXTTS25_EMOTION_LABELS: [&str; 8] = [
    "happy", "angry", "sad", "afraid", "disgusted", "melancholic", "surprised", "calm",
];

#[cfg(feature = "local-tts")]
static SHARED_INDEXTTS25: OnceLock<Arc<IndexTts25Engine>> = OnceLock::new();

#[cfg(feature = "local-tts")]
pub fn shared_indextts25_engine() -> &'static Arc<IndexTts25Engine> {
    SHARED_INDEXTTS25.get_or_init(|| {
        let root = get_project_root();
        let custom_dir = std::env::var_os("ELAINA_INDEXTTS25_DIR")
            .filter(|s| !s.is_empty())
            .map(PathBuf::from);
        Arc::new(IndexTts25Engine::new(root, custom_dir))
    })
}

pub fn unload_shared_indextts25() -> bool {
    #[cfg(feature = "local-tts")]
    {
        SHARED_INDEXTTS25
            .get()
            .is_some_and(|engine| engine.unload())
    }
    #[cfg(not(feature = "local-tts"))]
    {
        false
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SampleRefAudio {
    pub label: String,
    pub path: String,
}

fn to_project_relative_posix(root: &Path, path: &Path) -> Option<String> {
    let rel = path.strip_prefix(root).ok()?;
    let posix = rel
        .components()
        .map(|c| c.as_os_str().to_string_lossy().to_string())
        .collect::<Vec<_>>()
        .join("/");
    if posix.is_empty() {
        None
    } else {
        Some(posix)
    }
}

fn format_sample_label(prefix: &str, path: &Path) -> String {
    let stem = path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("voice");
    if prefix.is_empty() {
        stem.to_string()
    } else {
        format!("{prefix} · {stem}")
    }
}

fn collect_wavs_in_dir(dir: &Path) -> Vec<PathBuf> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut wavs: Vec<PathBuf> = entries
        .flatten()
        .map(|e| e.path())
        .filter(|p| {
            p.is_file()
                && p.extension()
                    .and_then(|ext| ext.to_str())
                    .is_some_and(|ext| ext.eq_ignore_ascii_case("wav"))
        })
        .collect();
    wavs.sort();
    wavs
}

/// Safely scan `Characters/*/Voice/*.wav`, `Characters/*/Voice/interactive/*.wav`,
/// and `Voice/Data/*.wav` (direct files only, excluding `tts_cache`), returning up to 16
/// project-relative sample reference audio paths.
pub fn scan_sample_ref_audios(root: &Path) -> Vec<SampleRefAudio> {
    let mut results: Vec<SampleRefAudio> = Vec::new();
    let mut seen: std::collections::HashSet<String> = std::collections::HashSet::new();

    let mut push_wav = |prefix: &str, file: &Path| {
        if results.len() >= 16 {
            return;
        }
        let Some(rel) = to_project_relative_posix(root, file) else {
            return;
        };
        if seen.insert(rel.clone()) {
            results.push(SampleRefAudio {
                label: format_sample_label(prefix, file),
                path: rel,
            });
        }
    };

    // Prioritize Elaina's curated default reference voice first when present.
    let elaina_voice = root.join("Characters").join("Elaina").join("Voice");
    for preferred in [
        elaina_voice.join("Normal.wav"),
        elaina_voice.join("interactive").join("badge_normal_2.wav"),
        elaina_voice.join("interactive").join("badge_normal_1.wav"),
        elaina_voice.join("interactive").join("badge_sweet_1.wav"),
        elaina_voice.join("interactive").join("badge_friendly_1.wav"),
        elaina_voice.join("interactive").join("badge_cold_1.wav"),
    ] {
        if preferred.is_file() {
            push_wav("Elaina", &preferred);
        }
    }

    // Scan `Characters/*/Voice/*.wav` and `Characters/*/Voice/interactive/*.wav`.
    if let Ok(chars) = std::fs::read_dir(root.join("Characters")) {
        let mut char_dirs: Vec<PathBuf> = chars
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.is_dir())
            .collect();
        char_dirs.sort();
        for char_dir in char_dirs {
            let char_name = char_dir
                .file_name()
                .and_then(|s| s.to_str())
                .unwrap_or("Character");
            let voice_dir = char_dir.join("Voice");
            for wav in collect_wavs_in_dir(&voice_dir) {
                push_wav(char_name, &wav);
            }
            for wav in collect_wavs_in_dir(&voice_dir.join("interactive")) {
                push_wav(char_name, &wav);
            }
        }
    }

    // Scan direct `.wav` files in `Voice/Data/*.wav` (skip subdirectories like `Process/tts_cache`).
    for wav in collect_wavs_in_dir(&root.join("Voice").join("Data")) {
        push_wav("Voice", &wav);
    }

    results
}

pub fn default_indextts25_ref_audio(root: &Path) -> Option<String> {
    let elaina_normal = root
        .join("Characters")
        .join("Elaina")
        .join("Voice")
        .join("Normal.wav");
    if elaina_normal.is_file() {
        return to_project_relative_posix(root, &elaina_normal);
    }
    scan_sample_ref_audios(root)
        .into_iter()
        .next()
        .map(|item| item.path)
}

pub fn indextts25_voices_section_for_root(root: &Path, ready: bool, bundle_dir: Option<String>) -> Value {
    let samples = scan_sample_ref_audios(root);
    let default_ref = default_indextts25_ref_audio(root);
    let sample_values: Vec<Value> = samples
        .into_iter()
        .map(|s| json!({ "label": s.label, "path": s.path }))
        .collect();

    json!({
        "providerId": INDEXTTS25_PROVIDER_ID,
        "ready": ready,
        "bundleDir": bundle_dir,
        "defaultRefAudioPath": default_ref,
        "sampleRefAudios": sample_values,
        "emotionLabels": INDEXTTS25_EMOTION_LABELS,
        "emotionPresets": [
            { "id": "neutral", "label": "自然原声", "emoAlpha": 0.0, "emoVector": [0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0] },
            { "id": "gentle", "label": "温柔轻语", "emoAlpha": 0.65, "emoVector": [0.15, 0.0, 0.0, 0.0, 0.0, 0.10, 0.0, 0.65] },
            { "id": "teasing", "label": "俏皮挑逗", "emoAlpha": 0.70, "emoVector": [0.55, 0.0, 0.0, 0.0, 0.0, 0.0, 0.25, 0.0] },
            { "id": "shy_flustered", "label": "羞怯微颤", "emoAlpha": 0.70, "emoVector": [0.15, 0.0, 0.0, 0.25, 0.0, 0.0, 0.45, 0.0] },
            { "id": "melancholy", "label": "低落委屈", "emoAlpha": 0.70, "emoVector": [0.0, 0.0, 0.45, 0.0, 0.0, 0.50, 0.0, 0.0] },
            { "id": "intense", "label": "冷厉压迫", "emoAlpha": 0.70, "emoVector": [0.0, 0.65, 0.0, 0.0, 0.20, 0.0, 0.0, 0.0] }
        ]
    })
}

pub fn indextts25_voices_section() -> Value {
    let root = get_project_root();
    #[cfg(feature = "local-tts")]
    {
        let status = shared_indextts25_engine().bundle_status();
        let bundle_dir = status
            .paths
            .as_ref()
            .map(|p| p.root_dir.to_string_lossy().to_string())
            .or_else(|| {
                status
                    .searched_dirs
                    .first()
                    .map(|p| p.to_string_lossy().to_string())
            });
        indextts25_voices_section_for_root(&root, status.ready, bundle_dir)
    }
    #[cfg(not(feature = "local-tts"))]
    {
        let mut val = indextts25_voices_section_for_root(&root, false, None);
        if let Some(obj) = val.as_object_mut() {
            obj.insert(
                "error".into(),
                json!("Local TTS disabled on mobile build"),
            );
        }
        val
    }
}
