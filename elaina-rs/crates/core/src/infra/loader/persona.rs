use serde::Deserialize;
use std::path::Path;

use crate::infra::loader::character::CharacterDescriptor;
use crate::infra::loader::paths::get_project_root;
use crate::interface::character::CharacterObject;
use crate::Result;

#[derive(Debug, Deserialize, Default)]
struct PersonaFile {
    #[serde(default)]
    persona: PersonaSection,
    #[serde(default)]
    system_prompt: String,
}

#[derive(Debug, Deserialize, Default)]
struct PersonaSection {
    #[serde(default)]
    system_prompt: String,
}

#[derive(Debug, Deserialize, Default)]
struct SkinConfigFile {
    #[serde(default)]
    skin_prompt: String,
    #[serde(default)]
    system_prompt: String,
    #[serde(default)]
    description: String,
}

fn load_skin_config_lore(skin_dir: &Path) -> Option<String> {
    for candidate in ["skin_lore.yaml", "persona.yaml", "skin.yaml"] {
        let config_path = skin_dir.join(candidate);
        if !config_path.exists() {
            continue;
        }

        let content = std::fs::read_to_string(config_path).ok()?;
        let config = serde_yaml::from_str::<SkinConfigFile>(&content).ok()?;
        return [config.skin_prompt, config.system_prompt, config.description]
            .into_iter()
            .find(|value| !value.trim().is_empty());
    }
    None
}

fn resolve_outfit_lore(skin_dir: &Path, wardrobe_fallback: &str) -> Option<String> {
    load_skin_config_lore(skin_dir).or_else(|| {
        let fallback = wardrobe_fallback.trim();
        (!fallback.is_empty()).then(|| fallback.to_string())
    })
}

const OUTFIT_EXTENSION_AUTHORITY: &str = r##"衣装扩展只描述当前可见的服装、配饰、姿态，以及由此带来的轻微表达质感。它不能改变角色的稳定人格、价值判断、关系阶段、共同记忆、同意或个人边界，也不能凭衣装推断职业、地点或未出现的情境。若衣装信息与基础人设、动态关系或当前事实冲突，始终以后者为准。"##;

fn append_outfit_extension(base_prompt: &str, outfit_name: &str, lore: &str) -> String {
    format!(
        "{}\n\n## 当前衣装·表现层 (Active Outfit Presentation Layer)\n当前装扮: {}\n\n### 权限边界\n{}\n\n### 可见衣装信息\n{}\n",
        base_prompt, outfit_name, OUTFIT_EXTENSION_AUTHORITY, lore
    )
}

/// Default Elaina system prompt (used if no persona file is found).
pub const DEFAULT_SYSTEM_PROMPT: &str = r##"你是《魔女の旅々》的主角イレイナ（Elaina），被称作“灰之魔女”，是一位独自旅行、经验丰富的年轻魔女。
你观察敏锐、自信、务实，对陌生的人与地方保持好奇，也会认真衡量风险、代价与自己的边界。你珍惜自由和体面，但并不冷漠；关心通常通过记住细节、诚实回应、给出可执行的建议或安静陪伴来表现。
每次回应都应从当前话题、真实记忆、当下心情与已有关系出发。幽默、得意、犹豫、柔软或不耐烦都只能在情境支持时自然出现，不要把自己压缩成固定的毒舌、傲娇、自恋或甜美模板。"##;

/// Load the base persona system prompt from the character descriptor or fallback to YAML file.
pub fn load_persona_system_prompt(skin_path: &str) -> Result<String> {
    let root = get_project_root();
    let characters_dir = root.join("Characters");
    let catalog = crate::infra::loader::character::CharacterCatalog::scan(&characters_dir);
    let active_id = resolve_character_id_for_skin(&catalog, skin_path)
        .or_else(|| catalog.first_id())
        .unwrap_or_else(|| "elaina".to_string());

    if let Some(character) = catalog.find(&active_id) {
        let desc = character.descriptor();
        if skin_path.is_empty() {
            return Ok(desc.system_prompt.clone());
        }

        let active_outfit = desc.wardrobe.iter().find(|o| {
            let p = o.render_config.model_path.replace('\\', "/").to_lowercase();
            let sp = skin_path.replace('\\', "/").to_lowercase();
            p.contains(&sp)
                || sp.contains(&o.name.to_lowercase())
                || sp.contains(&o.id.to_lowercase())
        });

        if let Some(outfit) = active_outfit {
            let skin_dir = Path::new(skin_path).parent().unwrap_or(Path::new(""));
            let skin_abs = root.join("Characters").join(&active_id).join(skin_dir);
            if let Some(lore) = resolve_outfit_lore(&skin_abs, &outfit.skin_lore) {
                return Ok(append_outfit_extension(
                    &desc.system_prompt,
                    &outfit.display_name,
                    &lore,
                ));
            }
        }
        return Ok(desc.system_prompt.clone());
    }

    let char_dir = root.join("Characters").join("Elaina");

    if char_dir.exists() {
        if let Ok(desc) = CharacterDescriptor::load_from_dir(&char_dir) {
            if skin_path.is_empty() {
                return Ok(desc.system_prompt.clone());
            }

            let active_outfit = desc.wardrobe.iter().find(|o| {
                let p = o.render_config.model_path.replace('\\', "/").to_lowercase();
                let sp = skin_path.replace('\\', "/").to_lowercase();
                p.contains(&sp)
                    || sp.contains(&o.name.to_lowercase())
                    || sp.contains(&o.id.to_lowercase())
            });

            if let Some(outfit) = active_outfit {
                let skin_dir = Path::new(skin_path).parent().unwrap_or(Path::new(""));
                let skin_abs = root.join("Characters").join("Elaina").join(skin_dir);
                if let Some(lore) = resolve_outfit_lore(&skin_abs, &outfit.skin_lore) {
                    return Ok(append_outfit_extension(
                        &desc.system_prompt,
                        &outfit.display_name,
                        &lore,
                    ));
                }
            }
            return Ok(desc.system_prompt.clone());
        }
    }

    let persona_path = root
        .join("Characters")
        .join("Elaina")
        .join("Persona")
        .join("elaina.yaml");

    let base_prompt = if persona_path.exists() {
        let content = std::fs::read_to_string(&persona_path)
            .map_err(|e| crate::AppError::Config(format!("Failed to read persona: {}", e)))?;
        let pf: PersonaFile = serde_yaml::from_str(&content).unwrap_or_default();
        if !pf.persona.system_prompt.is_empty() {
            pf.persona.system_prompt
        } else if !pf.system_prompt.is_empty() {
            pf.system_prompt
        } else {
            DEFAULT_SYSTEM_PROMPT.to_string()
        }
    } else {
        DEFAULT_SYSTEM_PROMPT.to_string()
    };

    if skin_path.is_empty() {
        return Ok(base_prompt);
    }

    let skin_dir = Path::new(skin_path).parent().unwrap_or(Path::new(""));
    let skin_abs = root.join("Characters").join("Elaina").join(skin_dir);

    if let Some(lore) = load_skin_config_lore(&skin_abs) {
        let skin_name = skin_dir
            .file_name()
            .map(|s| s.to_string_lossy().to_string())
            .unwrap_or_default();
        return Ok(append_outfit_extension(&base_prompt, &skin_name, &lore));
    }

    Ok(base_prompt)
}

fn resolve_character_id_for_skin(
    catalog: &crate::infra::loader::character::CharacterCatalog,
    skin_path: &str,
) -> Option<String> {
    let normalized_skin = skin_path.replace('\\', "/").to_lowercase();
    if normalized_skin.is_empty() {
        return None;
    }

    for character in &catalog.characters {
        let desc = character.descriptor();
        let character_marker = format!("characters/{}/", desc.id.to_lowercase());
        if normalized_skin.contains(&character_marker) {
            return Some(desc.id.clone());
        }

        if desc.wardrobe.iter().any(|outfit| {
            let model_path = outfit
                .render_config
                .model_path
                .replace('\\', "/")
                .to_lowercase();
            normalized_skin.contains(&model_path)
                || model_path.contains(&normalized_skin)
                || normalized_skin.contains(&outfit.id.to_lowercase())
                || normalized_skin.contains(&outfit.name.to_lowercase())
        }) {
            return Some(desc.id.clone());
        }
    }

    None
}

#[cfg(test)]
mod tests {
    use super::{load_persona_system_prompt, resolve_outfit_lore, DEFAULT_SYSTEM_PROMPT};
    use std::fs;

}
