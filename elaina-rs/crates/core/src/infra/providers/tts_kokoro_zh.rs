#[cfg(feature = "local-tts")]
use std::path::PathBuf;
#[cfg(feature = "local-tts")]
use std::sync::{Arc, OnceLock};

#[cfg(feature = "local-tts")]
use elaina_tts_native::{
    KokoroZhEngine, KOKORO_CURATED_PRESETS, KOKORO_DEFAULT_DIALOGUE_VOICE,
    KOKORO_DEFAULT_NARRATOR_VOICE, KOKORO_SPEAKER_NAMES,
};
use serde_json::{json, Value};

#[cfg(feature = "local-tts")]
use crate::infra::loader::paths::get_project_root;

pub const KOKORO_ZH_PROVIDER_ID: &str = "kokoro-zh-native";

#[cfg(not(feature = "local-tts"))]
pub const KOKORO_DEFAULT_NARRATOR_VOICE: &str = "zf_001";
#[cfg(not(feature = "local-tts"))]
pub const KOKORO_DEFAULT_DIALOGUE_VOICE: &str = "zf_001";

#[cfg(feature = "local-tts")]
static SHARED_KOKORO_ZH: OnceLock<Arc<KokoroZhEngine>> = OnceLock::new();

#[cfg(feature = "local-tts")]
pub fn shared_kokoro_zh_engine() -> &'static Arc<KokoroZhEngine> {
    SHARED_KOKORO_ZH.get_or_init(|| {
        let root = get_project_root();
        let custom_dir = std::env::var_os("ELAINA_KOKORO_ZH_DIR")
            .filter(|s| !s.is_empty())
            .map(PathBuf::from);
        Arc::new(KokoroZhEngine::new(root, custom_dir))
    })
}

pub fn unload_shared_kokoro_zh() -> bool {
    #[cfg(feature = "local-tts")]
    {
        SHARED_KOKORO_ZH
            .get()
            .is_some_and(|engine| engine.unload())
    }
    #[cfg(not(feature = "local-tts"))]
    {
        false
    }
}

pub fn kokoro_zh_voices_payload() -> Value {
    #[cfg(feature = "local-tts")]
    {
        let status = shared_kokoro_zh_engine().bundle_status();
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
        let error = if status.ready {
            Value::Null
        } else {
            json!(format!(
                "Kokoro-82M-v1.1-zh 本地中文语音包未就绪（缺少: {}）",
                status.missing_files.join(", ")
            ))
        };
        let presets: Vec<Value> = KOKORO_CURATED_PRESETS
            .iter()
            .map(|p| {
                json!({
                    "id": p.id,
                    "label": p.label,
                    "group": p.group,
                    "expr": p.expr,
                })
            })
            .collect();
        let voices: Vec<&str> = KOKORO_SPEAKER_NAMES.to_vec();

        json!({
            "ok": true,
            "providerId": KOKORO_ZH_PROVIDER_ID,
            "ready": status.ready,
            "bundleDir": bundle_dir,
            "error": error,
            "defaultNarratorVoice": KOKORO_DEFAULT_NARRATOR_VOICE,
            "defaultDialogueVoice": KOKORO_DEFAULT_DIALOGUE_VOICE,
            "curatedPresets": presets,
            "voices": voices,
        })
    }
    #[cfg(not(feature = "local-tts"))]
    {
        json!({
            "ok": true,
            "providerId": KOKORO_ZH_PROVIDER_ID,
            "ready": false,
            "bundleDir": Value::Null,
            "error": "Local TTS disabled on mobile build",
            "defaultNarratorVoice": KOKORO_DEFAULT_NARRATOR_VOICE,
            "defaultDialogueVoice": KOKORO_DEFAULT_DIALOGUE_VOICE,
            "curatedPresets": [],
            "voices": [],
        })
    }
}
