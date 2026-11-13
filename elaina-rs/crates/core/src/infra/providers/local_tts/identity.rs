use crate::Result;

pub fn normalize_tts_provider(provider: &str) -> Result<&'static str> {
    let normalized = provider.trim().to_lowercase().replace('_', "-");
    let canonical = match normalized.as_str() {
        "gpt-sovits-v5dev" | "gpt-sovits-v5-dev" => "gpt-sovits-v5dev",
        "gpt-sovits-v5turbo" | "gpt-sovits-v5-turbo" => "gpt-sovits-v5turbo",
        "style-bert-vits2-jpextra"
        | "style-bert-vits2-extra"
        | "style-bert-vits2"
        | "style-bert-vits" => "style-bert-vits2-jpextra",
        _ => {
            return Err(crate::AppError::Config(format!(
                "Unsupported TTS provider '{}'. Allowed: GPT-SoVITS-V5Dev, GPT-SoVITS-V5Turbo, Style-Bert-VITS2-JPEXTRA",
                provider
            )));
        }
    };
    Ok(canonical)
}

pub fn is_style_bert_provider(provider: &str) -> bool {
    provider == "style-bert-vits2-jpextra"
}
