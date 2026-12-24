//! Integrated Card Workshop ("写卡工坊") authoring, export, AI Copilot, cover generation, and workspace sync.

use super::*;

impl TheaterManager {
    // ── Integrated Card Authoring Workbench ("写卡工坊") ────────────────────

    pub fn save_authored_card(
        &self,
        mut card: CharacterCard,
        avatar_base64: Option<&str>,
    ) -> Result<CharacterCard> {
        card.name = card.name.trim().to_string();
        if card.name.is_empty() {
            return Err(AppError::Parse("角色卡名称不能为空。".into()));
        }
        if card.id.trim().is_empty() {
            let slug: String = card
                .name
                .to_lowercase()
                .chars()
                .map(|ch| if ch.is_ascii_alphanumeric() { ch } else { '_' })
                .take(24)
                .collect();
            let stamp = Utc::now().timestamp_millis();
            card.id = format!(
                "card_{}_{}",
                slug.trim_matches('_'),
                &crate::domain::memory::semantic::stable_text_hash(&format!(
                    "{}|{stamp}",
                    card.name
                ))[..8]
            );
        }

        if let Some(raw_b64) = avatar_base64.map(str::trim).filter(|s| !s.is_empty()) {
            let payload = raw_b64
                .split_once(',')
                .map(|(_, after)| after)
                .unwrap_or(raw_b64);
            let bytes = base64::engine::general_purpose::STANDARD
                .decode(payload)
                .map_err(|e| AppError::Parse(format!("Invalid avatar base64: {e}")))?;
            if bytes.len() > 24 * 1024 * 1024 {
                return Err(AppError::Parse("封面图片超过 24 MiB 上限。".into()));
            }
            let ext = if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
                "png"
            } else if bytes.starts_with(b"\xff\xd8") {
                "jpg"
            } else if bytes.starts_with(b"RIFF") && bytes.get(8..12) == Some(b"WEBP") {
                "webp"
            } else {
                "png"
            };
            let avatars_dir = self.theater_dir.join("Avatars");
            std::fs::create_dir_all(&avatars_dir)?;
            let avatar_file = avatars_dir.join(format!("{}.{ext}", card.id));
            std::fs::write(&avatar_file, &bytes)?;
            card.avatar_path = Some(avatar_file.to_string_lossy().to_string());
        }

        let mut catalog = self.lock_catalog();
        if let Some(existing) = catalog.cards.iter_mut().find(|c| c.id == card.id) {
            // Preserve existing avatar/sprites/voice binding if omitted by partial draft
            if card.avatar_path.is_none() {
                card.avatar_path = existing.avatar_path.clone();
            }
            if card.expression_sprites.is_empty() && !existing.expression_sprites.is_empty() {
                card.expression_sprites = existing.expression_sprites.clone();
            }
            if card.voice_binding.is_none() && existing.voice_binding.is_some() {
                card.voice_binding = existing.voice_binding.clone();
            }
            *existing = card.clone();
        } else {
            catalog.cards.push(card.clone());
        }
        self.save_catalog(&catalog)?;
        Ok(card)
    }

    pub fn duplicate_card(
        &self,
        source_card_id: &str,
        new_name: Option<&str>,
    ) -> Result<CharacterCard> {
        let mut catalog = self.lock_catalog();
        let source = catalog
            .cards
            .iter()
            .find(|c| c.id == source_card_id)
            .cloned()
            .ok_or_else(|| {
                AppError::NotFound(format!("Theater card '{source_card_id}' not found"))
            })?;

        let mut cloned = source.clone();
        let next_name = new_name
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(ToOwned::to_owned)
            .unwrap_or_else(|| format!("{} · 二创", source.name));
        let stamp = Utc::now().timestamp_millis();
        cloned.id = format!(
            "card_remix_{}",
            &crate::domain::memory::semantic::stable_text_hash(&format!(
                "{}|{next_name}|{stamp}",
                source.id
            ))[..10]
        );
        cloned.name = next_name;
        cloned.memory_scope = MemoryScope::Isolated;

        if let Some(src_avatar) = source.avatar_path.as_deref() {
            let src_path = Path::new(src_avatar);
            if src_path.is_file() {
                let ext = src_path
                    .extension()
                    .and_then(|e| e.to_str())
                    .unwrap_or("png");
                let avatars_dir = self.theater_dir.join("Avatars");
                let _ = std::fs::create_dir_all(&avatars_dir);
                let dst = avatars_dir.join(format!("{}.{ext}", cloned.id));
                if std::fs::copy(src_path, &dst).is_ok() {
                    cloned.avatar_path = Some(dst.to_string_lossy().to_string());
                }
            }
        }

        catalog.cards.push(cloned.clone());
        self.save_catalog(&catalog)?;
        Ok(cloned)
    }

    pub fn export_authored_card(&self, card: &CharacterCard, format: &str) -> Result<Value> {
        let safe_name: String = card
            .name
            .chars()
            .map(|c| {
                if c.is_alphanumeric() || matches!(c, '_' | '-' | '·') {
                    c
                } else {
                    '_'
                }
            })
            .take(40)
            .collect();
        let stem = safe_name.trim_matches('_');
        let stem = if stem.is_empty() { "character_card" } else { stem };

        match format.trim().to_ascii_lowercase().as_str() {
            "png" => {
                let cover_bytes = card
                    .avatar_path
                    .as_deref()
                    .and_then(|p| std::fs::read(p).ok());
                let png = encode_chara_card_png(card, cover_bytes.as_deref())?;
                let b64 = base64::engine::general_purpose::STANDARD.encode(&png);
                Ok(json!({
                    "format": "png",
                    "filename": format!("{stem}.png"),
                    "mimeType": "image/png",
                    "base64": b64,
                    "bytes": png.len(),
                }))
            }
            "json_v2" => {
                let text = export_chara_card_json(card, false)?;
                Ok(json!({
                    "format": "json_v2",
                    "filename": format!("{stem}_v2.json"),
                    "mimeType": "application/json",
                    "text": text,
                }))
            }
            _ => {
                let text = export_chara_card_json(card, true)?;
                Ok(json!({
                    "format": "json_v3",
                    "filename": format!("{stem}_v3.json"),
                    "mimeType": "application/json",
                    "text": text,
                }))
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub async fn card_copilot_chat(
        &self,
        card: &CharacterCard,
        history: &[(String, String)],
        user_message: &str,
        material_excerpt: Option<&str>,
        provider_override: Option<&str>,
        model_override: Option<&str>,
        config: &RuntimeConfig,
    ) -> Result<Value> {
        if user_message.trim().is_empty() {
            return Err(AppError::Parse("写卡助手指令不能为空。".into()));
        }
        let eff_provider = provider_override
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or(config.reason_primary.provider.as_str())
            .to_string();
        let eff_model = model_override
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or(config.reason_primary.model.as_str())
            .to_string();

        let clients = build_clients(config);
        let client = clients.get(&eff_provider).ok_or_else(|| {
            AppError::NotFound(format!("未找到已配置的模型供应商：{eff_provider}"))
        })?;

        let messages = build_card_copilot_messages(card, history, user_message, material_excerpt);
        let sampling = crate::domain::stage::SamplingParams {
            temperature: Some(0.7),
            max_tokens: Some(4096),
            ..Default::default()
        };
        let raw_reply = client
            .chat_raw_messages_once(&eff_model, &messages, Some(&sampling), None)
            .await?;
        let (cleaned, _) = extract_thinking_blocks(&raw_reply.content);
        let parsed = parse_card_copilot_reply(&cleaned);

        Ok(json!({
            "reply": parsed.reply,
            "proposals": parsed.proposals,
            "modelUsed": format!("{eff_provider} · {eff_model}"),
        }))
    }

    pub async fn generate_card_cover(
        &self,
        card_id: &str,
        prompt: &str,
        config: &RuntimeConfig,
    ) -> Result<Value> {
        let trimmed_prompt = prompt.trim();
        if trimmed_prompt.is_empty() {
            return Err(AppError::Parse("封面生图提示词不能为空。".into()));
        }
        let card = {
            let catalog = self.lock_catalog();
            catalog
                .cards
                .iter()
                .find(|c| c.id == card_id)
                .cloned()
                .ok_or_else(|| AppError::NotFound(format!("Theater card '{card_id}' not found")))?
        };

        let drawing_options = DrawingOptions {
            size: Some("1024x1536".into()),
            quality: None,
        };
        let cover_tag = format!("cover_{}_{}", card.id, Utc::now().timestamp_millis());
        let key = SceneCacheKey::new(
            SceneVisualKind::EventCg,
            &cover_tag,
            None,
            Some("character_portrait"),
        );
        let gen_params = SceneGenerationParams {
            route_override: None,
            use_elaina_settei: false,
            force_regenerate: true,
            extra_references: Vec::new(),
        };
        let resolution = self
            .scene_visuals
            .resolve_or_generate_with_params(
                config,
                &key,
                trimmed_prompt,
                &drawing_options,
                &gen_params,
            )
            .await?;
        let generated_path = resolution
            .image_path
            .ok_or_else(|| AppError::Other("生图接口未返回有效图片文件。".into()))?;

        let avatars_dir = self.theater_dir.join("Avatars");
        std::fs::create_dir_all(&avatars_dir)?;
        let ext = generated_path
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("png");
        let dst = avatars_dir.join(format!("{}.{ext}", card.id));
        std::fs::copy(&generated_path, &dst)?;
        let dst_str = dst.to_string_lossy().to_string();

        let updated = {
            let mut catalog = self.lock_catalog();
            let target = catalog
                .cards
                .iter_mut()
                .find(|c| c.id == card.id)
                .ok_or_else(|| AppError::NotFound("Theater card missing".into()))?;
            target.avatar_path = Some(dst_str.clone());
            let cloned = target.clone();
            self.save_catalog(&catalog)?;
            cloned
        };
        Ok(json!({
            "card": updated,
            "avatarPath": dst_str,
        }))
    }

    pub fn export_card_workspace(&self, card: &CharacterCard, directory: &str) -> Result<Value> {
        let trimmed = directory.trim();
        if trimmed.is_empty() {
            return Err(AppError::Parse("请先填写有效的本地工程目录路径。".into()));
        }
        let report = export_card_workspace_dir(card, Path::new(trimmed))?;
        serde_json::to_value(report).map_err(AppError::from)
    }

    pub fn import_card_workspace(
        &self,
        directory: &str,
        target_card_id: Option<&str>,
    ) -> Result<CharacterCard> {
        let trimmed = directory.trim();
        if trimmed.is_empty() {
            return Err(AppError::Parse("请先填写有效的本地工程目录路径。".into()));
        }
        let existing = target_card_id.and_then(|id| {
            let catalog = self.lock_catalog();
            catalog.cards.iter().find(|c| c.id == id).cloned()
        });
        let loaded = import_card_workspace_dir(Path::new(trimmed), existing.as_ref())?;
        self.save_authored_card(loaded, None)
    }

}
