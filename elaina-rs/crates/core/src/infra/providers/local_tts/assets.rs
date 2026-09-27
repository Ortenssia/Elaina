use std::path::{Path, PathBuf};

pub fn reference_prompt(ref_audio: &Path) -> String {
    let transcript = ref_audio.with_file_name(format!(
        "{}_transcript.txt",
        ref_audio.file_stem().and_then(|s| s.to_str()).unwrap_or("")
    ));
    if let Ok(text) = std::fs::read_to_string(transcript) {
        let text = text.trim();
        if !text.is_empty() {
            return text.to_string();
        }
    }
    "他の受験生があまり幸いにも弱かったので".into()
}

pub fn resolve_ref_audio(mood: &str) -> PathBuf {
    let base = crate::infra::loader::paths::get_project_root().join("Characters/Elaina/Voice/ref");
    let mood_lower = mood.to_lowercase();
    let folder = if mood_lower.contains("happy") || mood_lower.contains("teasing") {
        "Happy"
    } else if mood_lower.contains("sulking") || mood_lower.contains("sad") {
        "Sad"
    } else if mood_lower.contains("angry") || mood_lower.contains("annoyed") {
        "Angry"
    } else if mood_lower.contains("proud") || mood_lower.contains("smug") {
        "Sumg"
    } else if mood_lower.contains("gentle") {
        "Gentle"
    } else if mood_lower.contains("confused") {
        "Confused"
    } else {
        "Neutral"
    };

    let folder_path = base.join(folder);
    let preferred = folder_path.join("Neutral_Soft_01.wav");
    if preferred.exists() {
        return preferred;
    }

    if let Ok(entries) = std::fs::read_dir(&folder_path) {
        for entry in entries.flatten() {
            let path = entry.path();
            if path.extension().and_then(|e| e.to_str()) == Some("wav") {
                return path;
            }
        }
    }

    base.join("Neutral/Neutral_Soft_01.wav")
}
