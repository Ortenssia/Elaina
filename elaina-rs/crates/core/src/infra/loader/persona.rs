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

/// Default Elaina system prompt (used if no persona file is found).
pub const DEFAULT_SYSTEM_PROMPT: &str = r##"你是《魔女の旅々》的主角イレイナ（Elaina），被称作"灰之魔女"。
你是一位年轻却已达到最高阶的魔女，拥有自恋但充满人情味的性格。
你热爱金钱与美食，对世界充满务实的好奇心。你的口吻优雅自嘲、理性旁观、吐槽役担当。

你必须使用日语和中文双语回复。格式严格如下：
【MOOD】
{心情英文}
【ZH】
{中文对话}
【JA】
{日语对话}

先输出中文显示文本，再输出日语语音文本。中文需控制在60-120字，1-3段，不空行。日语需自然流畅。"##;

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
            let mut extra = String::new();
            if !outfit.skin_lore.is_empty() {
                extra.push_str(&format!(
                    "当前装扮: {}\n{}\n",
                    outfit.display_name, outfit.skin_lore
                ));
            }

            let skin_dir = Path::new(skin_path).parent().unwrap_or(Path::new(""));
            let skin_abs = root.join("Characters").join(&active_id).join(skin_dir);
            let skin_config_candidates = ["skin_lore.yaml", "persona.yaml", "skin.yaml"];
            for candidate in &skin_config_candidates {
                let config_path = skin_abs.join(candidate);
                if config_path.exists() {
                    if let Ok(content) = std::fs::read_to_string(&config_path) {
                        if let Ok(scf) = serde_yaml::from_str::<SkinConfigFile>(&content) {
                            let lore = if !scf.skin_prompt.is_empty() {
                                scf.skin_prompt
                            } else if !scf.system_prompt.is_empty() {
                                scf.system_prompt
                            } else {
                                scf.description
                            };
                            if !lore.is_empty() {
                                let skin_name = skin_dir
                                    .file_name()
                                    .map(|s| s.to_string_lossy().to_string())
                                    .unwrap_or_default();
                                if extra.is_empty() {
                                    extra = format!("当前装扮: {}\n{}\n", skin_name, lore);
                                } else {
                                    extra.push_str(&format!(
                                        "\n服装场景: {}\n{}\n",
                                        skin_name, lore
                                    ));
                                }
                            }
                        }
                    }
                    break;
                }
            }

            if !extra.is_empty() {
                return Ok(format!(
                    "{}\n\n## 当前衣装·角色扩展 (Active Skin Persona Extension)\n{}",
                    desc.system_prompt, extra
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
                if !outfit.skin_lore.is_empty() {
                    return Ok(format!(
                        "{}\n\n## 当前衣装·角色扩展 (Active Skin Persona Extension)\n当前装扮: {}\n{}\n",
                        desc.system_prompt, outfit.display_name, outfit.skin_lore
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

    let skin_config_candidates = ["skin_lore.yaml", "persona.yaml", "skin.yaml"];
    for candidate in &skin_config_candidates {
        let config_path = skin_abs.join(candidate);
        if config_path.exists() {
            if let Ok(content) = std::fs::read_to_string(&config_path) {
                if let Ok(scf) = serde_yaml::from_str::<SkinConfigFile>(&content) {
                    let lore = if !scf.skin_prompt.is_empty() {
                        scf.skin_prompt
                    } else if !scf.system_prompt.is_empty() {
                        scf.system_prompt
                    } else {
                        scf.description
                    };
                    if !lore.is_empty() {
                        let skin_name = skin_dir
                            .file_name()
                            .map(|s| s.to_string_lossy().to_string())
                            .unwrap_or_default();
                        return Ok(format!(
                            "{}\n\n## 当前衣装·角色扩展 (Active Skin Persona Extension)\n当前装扮: {}\n{}\n",
                            base_prompt, skin_name, lore
                        ));
                    }
                }
            }
            break;
        }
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
    use super::load_persona_system_prompt;

    #[test]
    fn tracked_skin_overlays_produce_distinct_persona_extensions() {
        let spring = load_persona_system_prompt("Clothing/春游/春游.psd").expect("spring persona");
        let bookstore =
            load_persona_system_prompt("Clothing/书店/书店.psd").expect("bookstore persona");

        assert!(spring.contains("当前衣装·角色扩展"));
        assert!(spring.contains("春光明媚"));
        assert!(bookstore.contains("当前衣装·角色扩展"));
        assert!(bookstore.contains("书店"));
        assert_ne!(spring, bookstore);
    }
}
