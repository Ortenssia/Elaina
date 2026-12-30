//! Integrated Card Workshop ("写卡工坊") authoring, export, AI Copilot, cover generation, and workspace sync.

use super::*;
use crate::service::performance::card_workshop::ensure_png_cover_bytes;

impl TheaterManager {
    // ── Integrated Card Authoring Workbench ("写卡工坊") ────────────────────

    pub fn save_authored_card(
        &self,
        mut card: CharacterCard,
        avatar_base64: Option<&str>,
    ) -> Result<CharacterCard> {
        if card.is_summary {
            return Err(AppError::Parse(
                "角色卡仍在按需加载中（摘要状态），已拒绝保存以防覆盖完整设定。".into(),
            ));
        }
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
            let png_bytes = ensure_png_cover_bytes(&bytes)?;
            let avatars_dir = self.theater_dir.join("Avatars");
            std::fs::create_dir_all(&avatars_dir)?;
            let safe_file = safe_entity_filename(&card.id);
            let safe_stem = safe_file.strip_suffix(".json").unwrap_or(&safe_file);
            let avatar_file = avatars_dir.join(format!("{safe_stem}.png"));
            std::fs::write(&avatar_file, &png_bytes)?;
            card.avatar_path = Some(avatar_file.to_string_lossy().to_string());
        }

        let mut catalog = self.lock_catalog();
        if let Some(existing) = catalog.cards.get_mut(&card.id) {
            // Preserve existing avatar/sprites/voice binding/helper scripts/ruby analyzer if omitted by partial draft
            if card.avatar_path.is_none() {
                card.avatar_path = existing.avatar_path.clone();
            }
            if card.expression_sprites.is_empty() && !existing.expression_sprites.is_empty() {
                card.expression_sprites = existing.expression_sprites.clone();
            }
            if card.voice_binding.is_none() && existing.voice_binding.is_some() {
                card.voice_binding = existing.voice_binding.clone();
            }
            if card.tavern_helper_scripts.is_empty() && !existing.tavern_helper_scripts.is_empty() {
                card.tavern_helper_scripts = existing.tavern_helper_scripts.clone();
            }
            if card.ruby_analyzer_config.is_none() && existing.ruby_analyzer_config.is_some() {
                card.ruby_analyzer_config = existing.ruby_analyzer_config.clone();
            }
            if card.creator.is_none() && existing.creator.is_some() {
                card.creator = existing.creator.clone();
            }
            if card.depth_prompt.is_none() && existing.depth_prompt.is_some() {
                card.depth_prompt = existing.depth_prompt.clone();
            }
            if card.extensions.is_none() && existing.extensions.is_some() {
                card.extensions = existing.extensions.clone();
            }
            *existing = card.clone();
        } else {
            catalog.cards.push(card.clone());
        }
        self.invalidate_catgod_ledger_for_card(&mut catalog, &card.id)?;
        self.save_catalog(&mut catalog)?;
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
            .get_cloned(source_card_id)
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
                let safe_file = safe_entity_filename(&cloned.id);
                let safe_stem = safe_file.strip_suffix(".json").unwrap_or(&safe_file);
                let dst = avatars_dir.join(format!("{safe_stem}.{ext}"));
                if std::fs::copy(src_path, &dst).is_ok() {
                    cloned.avatar_path = Some(dst.to_string_lossy().to_string());
                }
            }
        }

        catalog.cards.push(cloned.clone());
        self.save_catalog(&mut catalog)?;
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
                let cover_bytes = match card
                    .avatar_path
                    .as_deref()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                {
                    Some(p) if Path::new(p).is_file() => Some(std::fs::read(p)?),
                    _ => None,
                };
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
        let (default_provider, default_model) = resolve_theater_default_route(config);
        let eff_provider = provider_override
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or(default_provider)
            .to_string();
        let eff_model = model_override
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or(default_model)
            .to_string();

        let clients = build_clients(config);
        let client = clients.get(&eff_provider).ok_or_else(|| {
            AppError::NotFound(format!("未找到已配置的模型供应商：{eff_provider}"))
        })?;

        let preset_framing = {
            let catalog = self.lock_catalog();
            let persona = resolve_effective_persona(&catalog, None);
            resolve_sidecar_preset_framing_for_card(&catalog, card, &persona)
        };
        let mut messages =
            build_card_copilot_messages(card, history, user_message, material_excerpt);
        apply_sidecar_preset_framing(&mut messages, &preset_framing);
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

    #[allow(clippy::too_many_arguments)]
    pub async fn generate_card_cover(
        &self,
        card_id: &str,
        prompt: &str,
        config: &RuntimeConfig,
        provider_override: Option<&str>,
        model_override: Option<&str>,
        comfy_workflow_id_override: Option<&str>,
        session_id: Option<&str>,
    ) -> Result<Value> {
        let trimmed_prompt = prompt.trim();
        if trimmed_prompt.is_empty() {
            return Err(AppError::Parse("封面生图提示词不能为空。".into()));
        }
        let (card, fallback_drawing) = {
            let mut catalog = self.lock_catalog();
            let card = catalog
                .cards
                .get_cloned(card_id)
                .ok_or_else(|| AppError::NotFound(format!("Theater card '{card_id}' not found")))?;
            let fallback_sid = session_id
                .map(ToOwned::to_owned)
                .filter(|sid| catalog.sessions.contains_id(sid))
                .or_else(|| {
                    catalog
                        .sessions
                        .summaries_in_order()
                        .filter(|s| s.has_drawing_provider)
                        .max_by(|a, b| a.updated_at.cmp(&b.updated_at))
                        .map(|s| s.id.clone())
                });
            let drawing = fallback_sid
                .and_then(|sid| catalog.sessions.get(&sid))
                .map(|s| s.drawing.clone());
            (card, drawing)
        };

        let colab_ready = self.colab_comfy.snapshot().phase == "ready";
        let explicit_provider = provider_override
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(ToOwned::to_owned)
            .or_else(|| {
                fallback_drawing
                    .as_ref()
                    .and_then(|d| d.provider.clone())
                    .filter(|s| !s.trim().is_empty())
            })
            .or_else(|| {
                (!config.image_primary.is_enabled() && colab_ready)
                    .then(|| MANAGED_COLAB_PROVIDER_ID.to_string())
            });
        let explicit_workflow_id = comfy_workflow_id_override
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(ToOwned::to_owned)
            .or_else(|| {
                fallback_drawing
                    .as_ref()
                    .and_then(|d| d.comfy_workflow_id.clone())
                    .filter(|s| !s.trim().is_empty())
            });
        let explicit_model = model_override
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(ToOwned::to_owned)
            .or_else(|| {
                fallback_drawing
                    .as_ref()
                    .and_then(|d| d.model.clone())
                    .filter(|s| !s.trim().is_empty())
            })
            .or_else(|| explicit_workflow_id.clone())
            .or_else(|| {
                (explicit_provider.as_deref() == Some(MANAGED_COLAB_PROVIDER_ID))
                    .then(|| MANAGED_COLAB_WORKFLOW_ID.to_string())
            });

        let effective_provider = explicit_provider
            .as_deref()
            .or_else(|| {
                config
                    .image_primary
                    .is_enabled()
                    .then_some(config.image_primary.provider.as_str())
            });
        let is_managed_colab = effective_provider == Some(MANAGED_COLAB_PROVIDER_ID);
        let is_comfy = is_managed_colab
            || effective_provider
                .and_then(|p| config.providers.get(p))
                .is_some_and(|c| c.api_type == ProviderApiType::ComfyUi);

        // If routing to a non-Colab ComfyUI provider without an explicit workflow ID, fall back
        // to the first imported ComfyUI workflow so cover generation works out of the box.
        let resolved_wf_id = if is_comfy && explicit_workflow_id.is_none() && !is_managed_colab {
            comfyui_image::list_comfy_workflows(&self.project_root)
                .ok()
                .and_then(|list| list.into_iter().next().map(|w| w.id))
        } else {
            explicit_workflow_id.clone()
        };

        let effective_model = explicit_model
            .or_else(|| resolved_wf_id.clone())
            .or_else(|| {
                config
                    .image_primary
                    .is_enabled()
                    .then(|| config.image_primary.model.clone())
            });

        let route_override = match (explicit_provider.as_deref(), effective_model.as_deref()) {
            (Some(p), Some(m)) if !p.trim().is_empty() && !m.trim().is_empty() => {
                Some(DrawingRoute {
                    provider: p.to_string(),
                    model: m.to_string(),
                })
            }
            _ => None,
        };

        let comfy_workflow_json = self.resolve_comfy_workflow_json(
            config,
            effective_provider,
            resolved_wf_id.as_deref(),
            fallback_drawing
                .as_ref()
                .and_then(|d| d.comfy_workflow_id.as_deref()),
            effective_model.as_deref(),
        )?;

        let effective_negative_prompt = fallback_drawing
            .as_ref()
            .map(|d| d.negative_prompt.trim())
            .filter(|s| !s.is_empty())
            .map(ToOwned::to_owned);

        let drawing_options = DrawingOptions {
            size: Some(if is_comfy {
                "832x1216".into()
            } else {
                "1024x1536".into()
            }),
            quality: None,
            negative_prompt: effective_negative_prompt,
            comfy_workflow_json,
            seed: None,
        };
        let cover_tag = format!("cover_{}_{}", card.id, Utc::now().timestamp_millis());
        let key = SceneCacheKey::new(
            SceneVisualKind::EventCg,
            &cover_tag,
            None,
            Some("character_portrait"),
        );
        let gen_params = SceneGenerationParams {
            route_override,
            use_elaina_settei: false,
            force_regenerate: true,
            extra_references: Vec::new(),
        };
        let effective_config =
            self.runtime_config_with_managed_colab(config, effective_provider);
        let resolution = self
            .scene_visuals
            .resolve_or_generate_with_params(
                &effective_config,
                &key,
                trimmed_prompt,
                &drawing_options,
                &gen_params,
            )
            .await?;
        let generated_path = resolution.image_path.ok_or_else(|| {
            AppError::Other(
                resolution
                    .detail
                    .unwrap_or_else(|| "生图接口未返回有效图片文件。".into()),
            )
        })?;

        let raw_generated = std::fs::read(&generated_path)?;
        let png_bytes = ensure_png_cover_bytes(&raw_generated)?;
        let avatars_dir = self.theater_dir.join("Avatars");
        std::fs::create_dir_all(&avatars_dir)?;
        let safe_file = safe_entity_filename(&card.id);
        let safe_stem = safe_file.strip_suffix(".json").unwrap_or(&safe_file);
        let dst = avatars_dir.join(format!("{safe_stem}.png"));
        std::fs::write(&dst, &png_bytes)?;
        let dst_str = dst.to_string_lossy().to_string();

        let updated = {
            let mut catalog = self.lock_catalog();
            let cloned = {
                let target = catalog
                    .cards
                    .get_mut(&card.id)
                    .ok_or_else(|| AppError::NotFound("Theater card missing".into()))?;
                target.avatar_path = Some(dst_str.clone());
                target.clone()
            };
            self.save_catalog(&mut catalog)?;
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
            let mut catalog = self.lock_catalog();
            catalog.cards.get_cloned(id)
        });
        let loaded = import_card_workspace_dir(Path::new(trimmed), existing.as_ref())?;
        self.save_authored_card(loaded, None)
    }

}

#[cfg(test)]
mod workshop_security_tests {
    use super::*;

    #[test]
    fn save_authored_card_sanitizes_path_traversal_card_id_for_avatar_png() {
        let root = std::env::temp_dir().join(format!(
            "elaina_workshop_traversal_{}",
            new_protocol_id("t")
        ));
        let mgr = TheaterManager::new(&root);
        let png_1x1_b64 = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mP8/x8AAwMCAO+a0R8AAAAASUVORK5CYII=";
        let card: CharacterCard = serde_json::from_value(json!({
            "id": "../../evil_escape",
            "name": "恶意路径测试卡",
            "description": "desc",
            "firstMes": "hi"
        }))
        .unwrap();

        let saved = mgr.save_authored_card(card, Some(png_1x1_b64)).unwrap();
        let avatar_path = PathBuf::from(saved.avatar_path.expect("avatar_path set"));
        let avatars_dir = root.join("Data").join("Theater").join("Avatars");
        assert!(avatar_path.is_file(), "sanitized avatar PNG must exist");
        assert_eq!(
            avatar_path.parent(),
            Some(avatars_dir.as_path()),
            "avatar PNG must stay strictly inside Data/Theater/Avatars, got {:?}",
            avatar_path
        );
        assert!(
            !root.join("Data").join("evil_escape.png").exists(),
            "traversal target outside Avatars must never be created"
        );
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn save_authored_card_preserves_helper_scripts_ruby_config_and_invalidates_catgod_ledger() {
        let root = std::env::temp_dir().join(format!(
            "elaina_workshop_preserve_{}",
            new_protocol_id("t")
        ));
        let mgr = TheaterManager::new(&root);

        let full_card: CharacterCard = serde_json::from_value(json!({
            "id": "card_preserve_test",
            "name": "保存保护测试卡",
            "description": "original description",
            "firstMes": "hello",
            "tavernHelperScripts": [{
                "id": "th_keep",
                "name": "Keep Script",
                "content": "console.log('keep');",
                "enabled": true
            }],
            "rubyAnalyzerConfig": {
                "enabled": true,
                "prompt": "analyze"
            }
        }))
        .unwrap();
        mgr.save_authored_card(full_card, None).unwrap();

        // Create a session referencing this card and seed a CatGod ledger in its chat_metadata
        let session = mgr
            .create_session("card_preserve_test", None, None)
            .unwrap();
        {
            let mut catalog = mgr.lock_catalog();
            let s = catalog.sessions.get_mut(&session.id).unwrap();
            s.chat_metadata
                .insert("catgod_oracle".into(), json!({"ledger": {"schema": 4}}));
            mgr.save_catalog(&mut catalog).unwrap();
        }

        // Partial update omitting tavernHelperScripts & rubyAnalyzerConfig
        let partial_card: CharacterCard = serde_json::from_value(json!({
            "id": "card_preserve_test",
            "name": "保存保护测试卡（已编辑）",
            "description": "updated description",
            "firstMes": "hello again"
        }))
        .unwrap();
        let saved = mgr.save_authored_card(partial_card, None).unwrap();
        assert_eq!(saved.tavern_helper_scripts.len(), 1);
        assert_eq!(saved.tavern_helper_scripts[0].id, "th_keep");
        assert!(saved.ruby_analyzer_config.is_some());

        // Verify CatGod ledger was invalidated for the session referencing this card
        let reloaded_session = mgr.get_session(&session.id).unwrap();
        assert!(
            reloaded_session
                .chat_metadata
                .get("catgod_oracle")
                .and_then(|v| v.get("ledger"))
                .is_none(),
            "save_authored_card must invalidate catgod_oracle.ledger for referencing sessions"
        );

        // Slim summary payload (`isSummary: true`) MUST be rejected without overwriting full card
        let slim_card: CharacterCard = serde_json::from_value(json!({
            "id": "card_preserve_test",
            "name": "保存保护测试卡（摘要）",
            "description": "",
            "firstMes": "",
            "isSummary": true
        }))
        .unwrap();
        let err = mgr
            .save_authored_card(slim_card, None)
            .expect_err("must reject slim summary card save");
        assert!(err.to_string().contains("摘要状态"));

        let untouched = mgr
            .lock_catalog()
            .cards
            .get_cloned("card_preserve_test")
            .unwrap();
        assert_eq!(untouched.description, "updated description");
        assert_eq!(untouched.first_mes, "hello again");
        let _ = std::fs::remove_dir_all(&root);
    }
}
