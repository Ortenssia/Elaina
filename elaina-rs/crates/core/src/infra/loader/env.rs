use std::path::Path;

/// Load a .env file. Does not overwrite existing env vars (Python-compatible).
pub fn load_dotenv(path: &Path) {
    if let Ok(content) = std::fs::read_to_string(path) {
        for line in content.lines() {
            let trimmed = line.trim();
            if trimmed.is_empty() || trimmed.starts_with('#') {
                continue;
            }
            if let Some(eq_pos) = trimmed.find('=') {
                let key = trimmed[..eq_pos].trim();
                let value = trimmed[eq_pos + 1..]
                    .trim()
                    .trim_matches('"')
                    .trim_matches('\'');
                if std::env::var(key).unwrap_or_default().is_empty() {
                    std::env::set_var(key, value);
                }
            }
        }
    }
    // .env variables loaded via direct parsing above
}

/// Expand ${ENV_VAR} placeholders. If value starts with `${` and ends with `}`,
/// lookup the env var. Special case: if the key looks like a URL or API key, return it directly.
pub fn env_expand(value: &str) -> String {
    if value.starts_with("${") && value.ends_with('}') {
        let key = &value[2..value.len() - 1];
        if key.contains("://") || key.starts_with("sk-") {
            return key.to_string();
        }
        return std::env::var(key).unwrap_or_default();
    }
    value.to_string()
}
