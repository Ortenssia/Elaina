//! Per-card World Laws distillation, cache lookup, and director save operations.
//!
//! Runs at most 1 dedicated sidecar LLM call per card source-fingerprint version
//! (and 0 LLM calls on cache hit or during per-turn narrative generation).

use super::*;
use crate::domain::stage::world_laws::{
    build_world_laws_distillation_request_with_budget, compute_world_laws_source_fingerprint,
    merge_user_edited_world_laws, parse_world_laws_distillation_json, sanitize_world_law_items,
    TheaterCardWorldLawsCache, WorldLawItem, WORLD_LAWS_SCHEMA_VERSION,
};
use crate::service::performance::prompt_assembler::preset_allows_lorebook_hit;

struct CardWorldLawsSourceSnapshot {
    card: CharacterCard,
    session: Option<TheaterSession>,
    preset_framing: SidecarPresetFraming,
    source_fingerprint: String,
    eligible_snippets: Vec<(String, String, String)>,
    valid_source_ids: Vec<String>,
}

fn resolve_optional_preset_for_card<'a>(
    catalog: &'a TheaterCatalog,
    card: &CharacterCard,
    session: Option<&TheaterSession>,
) -> Option<&'a TheaterPreset> {
    if let Some(pid) = session
        .and_then(|s| s.preset_id.as_deref())
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        if pid.eq_ignore_ascii_case("none") {
            return None;
        }
        return catalog.presets.iter().find(|p| p.id == pid);
    }
    if let Some(card_pid) = catalog
        .card_preset_prefs
        .get(&card.id)
        .map(String::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        if card_pid.eq_ignore_ascii_case("none") {
            return None;
        }
        return catalog.presets.iter().find(|p| p.id == card_pid);
    }
    if let Some(active_id) = catalog
        .active_preset_id
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        if active_id.eq_ignore_ascii_case("none") {
            return None;
        }
        return catalog.presets.iter().find(|p| p.id == active_id);
    }
    None
}

fn collect_worldbooks_for_card_and_session(
    catalog: &TheaterCatalog,
    card: &CharacterCard,
    session: Option<&TheaterSession>,
) -> Vec<Worldbook> {
    let pref_ids = catalog.card_worldbook_prefs.get(&card.id);
    catalog
        .worldbooks
        .iter()
        .filter(|wb| {
            wb.enabled_globally
                || worldbook_matches_card_links(wb, card)
                || pref_ids.is_some_and(|ids| ids.iter().any(|id| id == &wb.id))
                || session.is_some_and(|s| s.worldbook_ids.iter().any(|id| id == &wb.id))
        })
        .cloned()
        .collect()
}

fn collect_card_world_laws_snapshot(
    catalog: &mut TheaterCatalog,
    card_id: &str,
    session_id: Option<&str>,
) -> Result<CardWorldLawsSourceSnapshot> {
    let card = catalog
        .cards
        .get_cloned(card_id)
        .ok_or_else(|| AppError::NotFound(format!("Theater card '{card_id}' not found")))?;

    let session = session_id
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .and_then(|sid| catalog.sessions.get_cloned(sid));

    let persona = resolve_effective_persona(catalog, session.as_ref());
    let active_preset = resolve_optional_preset_for_card(catalog, &card, session.as_ref());
    let preset_framing = if let Some(ref s) = session {
        resolve_sidecar_preset_framing(catalog, s, &card, &persona)
    } else if let Some(preset) = active_preset {
        extract_sidecar_preset_framing(preset, &card.name, &persona.name)
    } else {
        SidecarPresetFraming::default()
    };

    let active_worldbooks =
        collect_worldbooks_for_card_and_session(catalog, &card, session.as_ref());

    let mut owned_eligible: Vec<(String, LorebookEntry)> = Vec::new();
    let mut seen_source_ids = std::collections::HashSet::new();

    let mut push_entry = |entry: &LorebookEntry, fallback_idx: usize| {
        if !entry.enabled {
            return;
        }
        let eid = entry.id.trim();
        if eid.starts_with("__elaina_") || entry.content.trim().is_empty() {
            return;
        }
        if let Some(preset) = active_preset {
            if !preset_allows_lorebook_hit(preset, entry) {
                return;
            }
        }
        let source_id = if eid.is_empty() {
            format!("lore:entry_{fallback_idx}")
        } else {
            format!("lore:{eid}")
        };
        if seen_source_ids.insert(source_id.to_ascii_lowercase()) {
            owned_eligible.push((source_id, entry.clone()));
        }
    };

    let mut idx = 0usize;
    for entry in &card.lorebook {
        idx += 1;
        push_entry(entry, idx);
    }
    for wb in &active_worldbooks {
        for entry in &wb.entries {
            idx += 1;
            push_entry(entry, idx);
        }
    }

    let eligible_refs: Vec<(String, &LorebookEntry)> = owned_eligible
        .iter()
        .map(|(sid, entry)| (sid.clone(), entry))
        .collect();
    let source_fingerprint = compute_world_laws_source_fingerprint(&card, &eligible_refs);

    let card_source_id = if card.id.trim().is_empty() {
        "card:default".to_string()
    } else {
        format!("card:{}", card.id.trim())
    };
    let mut valid_source_ids = vec![card_source_id];
    let mut eligible_snippets = Vec::with_capacity(owned_eligible.len());
    for (source_id, entry) in owned_eligible {
        valid_source_ids.push(source_id.clone());
        eligible_snippets.push((source_id, entry.name, entry.content));
    }

    Ok(CardWorldLawsSourceSnapshot {
        card,
        session,
        preset_framing,
        source_fingerprint,
        eligible_snippets,
        valid_source_ids,
    })
}

pub(super) fn resolve_card_only_sidecar_client_and_model(
    config: &RuntimeConfig,
) -> Result<(
    crate::infra::providers::openai_compat_client::OpenAiCompatClient,
    String,
    String,
)> {
    let clients = build_clients(config);

    if config.memory_primary.is_enabled() {
        let p = config.memory_primary.provider.trim();
        let m = config.memory_primary.model.trim();
        if let Some(client) = clients.get(p).cloned() {
            return Ok((client, p.to_string(), m.to_string()));
        }
    }

    let (default_prov, default_model) = resolve_theater_default_route(config);
    let client = clients
        .get(default_prov)
        .cloned()
        .ok_or_else(|| AppError::Config("请先在设置中配置可用推理模型或专用副模型。".into()))?;
    Ok((client, default_prov.to_string(), default_model.to_string()))
}

pub(super) fn resolve_card_only_fallback_sidecar_client_and_model(
    config: &RuntimeConfig,
    failed_provider: &str,
    failed_model: &str,
) -> Option<(
    crate::infra::providers::openai_compat_client::OpenAiCompatClient,
    String,
    String,
)> {
    let clients = build_clients(config);
    if config.reason_backup.is_enabled() {
        let p = config.reason_backup.provider.trim();
        let m = config.reason_backup.model.trim();
        if !p.is_empty() && !m.is_empty() && !(p == failed_provider && m == failed_model) {
            if let Some(client) = clients.get(p).cloned() {
                return Some((client, p.to_string(), m.to_string()));
            }
        }
    }
    None
}

impl TheaterManager {
    /// Inspect cached World Laws for `card_id` along with the live source fingerprint,
    /// staleness flag, and zero-cost token/coverage distillation preview (0 LLM calls).
    pub fn get_card_world_laws(&self, card_id: &str) -> Result<Value> {
        self.get_card_world_laws_with_options(card_id, None, None)
    }

    pub fn get_card_world_laws_with_options(
        &self,
        card_id: &str,
        session_id: Option<&str>,
        budget_tier: Option<TheaterBudgetTier>,
    ) -> Result<Value> {
        let card_id = card_id.trim();
        if card_id.is_empty() {
            return Err(AppError::Parse(
                "get_card_world_laws requires non-empty 'cardId'".into(),
            ));
        }

        let mut catalog = self.lock_catalog();
        let snapshot = collect_card_world_laws_snapshot(&mut catalog, card_id, session_id)?;
        let effective_tier = budget_tier
            .or_else(|| snapshot.session.as_ref().map(|s| s.budget_tier))
            .or_else(|| catalog.card_budget_tier_prefs.get(card_id).copied())
            .unwrap_or(TheaterBudgetTier::Standard);
        let (_, preview) = build_world_laws_distillation_request_with_budget(
            &snapshot.card,
            &snapshot.eligible_snippets,
            effective_tier.profile(),
        );
        let cache = catalog.card_world_laws.get(card_id).cloned();
        let is_stale = cache
            .as_ref()
            .is_some_and(|c| c.source_fingerprint != snapshot.source_fingerprint);

        Ok(json!({
            "cardId": card_id,
            "cache": cache,
            "currentFingerprint": snapshot.source_fingerprint,
            "isStale": is_stale,
            "preview": preview,
            "budgetTier": effective_tier,
        }))
    }

    /// Persist director-edited World Laws for `card_id` into `catalog.card_world_laws`
    /// via `save_meta_only`, sanitizing items and marking user-modified entries cleanly.
    pub fn save_card_world_laws(&self, card_id: &str, laws: Vec<WorldLawItem>) -> Result<Value> {
        let card_id = card_id.trim();
        if card_id.is_empty() {
            return Err(AppError::Parse(
                "save_card_world_laws requires non-empty 'cardId'".into(),
            ));
        }

        let mut catalog = self.lock_catalog();
        let snapshot = collect_card_world_laws_snapshot(&mut catalog, card_id, None)?;
        let existing_cache = catalog.card_world_laws.get(card_id).cloned();
        let existing_by_id: std::collections::HashMap<String, &WorldLawItem> = existing_cache
            .as_ref()
            .map(|c| {
                c.laws
                    .iter()
                    .map(|l| (l.id.trim().to_ascii_lowercase(), l))
                    .collect()
            })
            .unwrap_or_default();

        let mut sanitized = sanitize_world_law_items(laws);
        for item in &mut sanitized {
            let key = item.id.trim().to_ascii_lowercase();
            let modified_or_new = match existing_by_id.get(&key) {
                Some(prev) => {
                    prev.title != item.title
                        || prev.premise != item.premise
                        || prev.consequence_pattern != item.consequence_pattern
                        || prev.trigger_keywords != item.trigger_keywords
                        || prev.audience != item.audience
                        || prev.source_ids != item.source_ids
                        || prev.enabled != item.enabled
                }
                None => true,
            };
            if modified_or_new {
                item.user_edited = true;
            } else if let Some(prev) = existing_by_id.get(&key) {
                item.user_edited = item.user_edited || prev.user_edited;
            }
        }

        let cache = TheaterCardWorldLawsCache {
            schema_version: WORLD_LAWS_SCHEMA_VERSION,
            card_id: card_id.to_string(),
            source_fingerprint: snapshot.source_fingerprint,
            generated_at: Utc::now().timestamp().max(0) as u64,
            model_used: existing_cache.as_ref().and_then(|c| c.model_used.clone()),
            laws: sanitized,
            eligible_entry_count: existing_cache.as_ref().and_then(|c| c.eligible_entry_count),
            included_entry_count: existing_cache.as_ref().and_then(|c| c.included_entry_count),
            estimated_input_tokens: existing_cache.as_ref().and_then(|c| c.estimated_input_tokens),
        };

        catalog
            .card_world_laws
            .insert(card_id.to_string(), cache.clone());
        self.save_meta_only(&mut catalog)?;

        Ok(json!({
            "cardId": card_id,
            "cache": cache,
        }))
    }

    /// Distill and cache per-card structural World Laws using the dedicated sidecar model.
    ///
    /// - Returns cached laws immediately (`"cached": true`, 0 LLM calls) when `!force_refresh`
    ///   and the existing cache matches `source_fingerprint` with non-empty `laws`.
    /// - Filters card/worldbook lorebook entries through `preset_allows_lorebook_hit` so
    ///   disabled or unconsumed lorebook slots are never distilled.
    /// - Runs sidecar output through `sanitize_output(..., SanitizeProfile::SidecarStructured)`
    ///   (triggering the Safety Refusal Firewall on proxy/refusal errors) and preserves
    ///   existing `user_edited` entries via `merge_user_edited_world_laws`.
    pub async fn distill_card_world_laws(
        &self,
        card_id: &str,
        session_id: Option<&str>,
        force_refresh: bool,
        config: &RuntimeConfig,
    ) -> Result<Value> {
        self.distill_card_world_laws_with_tier(card_id, session_id, force_refresh, None, config)
            .await
    }

    pub async fn distill_card_world_laws_with_tier(
        &self,
        card_id: &str,
        session_id: Option<&str>,
        force_refresh: bool,
        budget_tier: Option<TheaterBudgetTier>,
        config: &RuntimeConfig,
    ) -> Result<Value> {
        let card_id = card_id.trim();
        if card_id.is_empty() {
            return Err(AppError::Parse(
                "distill_card_world_laws requires non-empty 'cardId'".into(),
            ));
        }

        let (snapshot, effective_tier) = {
            let mut catalog = self.lock_catalog();
            let snapshot = collect_card_world_laws_snapshot(&mut catalog, card_id, session_id)?;
            let effective_tier = budget_tier
                .or_else(|| snapshot.session.as_ref().map(|s| s.budget_tier))
                .or_else(|| catalog.card_budget_tier_prefs.get(card_id).copied())
                .unwrap_or(TheaterBudgetTier::Standard);
            if !force_refresh {
                if let Some(existing) = catalog.card_world_laws.get(card_id) {
                    if existing.source_fingerprint == snapshot.source_fingerprint
                        && !existing.laws.is_empty()
                    {
                        let count = existing.laws.len();
                        let (_, preview) = build_world_laws_distillation_request_with_budget(
                            &snapshot.card,
                            &snapshot.eligible_snippets,
                            effective_tier.profile(),
                        );
                        return Ok(json!({
                            "cardId": card_id,
                            "cache": existing,
                            "cached": true,
                            "generatedCount": count,
                            "preview": preview,
                            "budgetTier": effective_tier,
                        }));
                    }
                }
            }
            (snapshot, effective_tier)
        };

        let profile = effective_tier.profile();
        let (mut messages, preview) = build_world_laws_distillation_request_with_budget(
            &snapshot.card,
            &snapshot.eligible_snippets,
            profile,
        );
        apply_sidecar_preset_framing(&mut messages, &snapshot.preset_framing);

        let sampling = crate::domain::stage::SamplingParams {
            temperature: Some(0.2),
            max_tokens: Some(profile.world_distill_output_tokens),
            ..Default::default()
        };

        let (cleaned_reply, provider_name, model_name) = Self::chat_sidecar_once_with_failover(
            snapshot.session.as_ref(),
            config,
            None,
            &messages,
            &sampling,
            SanitizeProfile::SidecarStructured,
            "世界规律提炼",
            true,
        )
        .await?;

        let parsed_laws =
            parse_world_laws_distillation_json(&cleaned_reply, &snapshot.valid_source_ids)
                .map_err(|err| AppError::Parse(format!("世界规律提炼结果解析失败：{err}")))?;
        let generated_count = parsed_laws.len();

        let cache = {
            let mut catalog = self.lock_catalog();
            if !catalog.cards.contains_id(card_id) {
                return Err(AppError::NotFound(format!(
                    "Theater card '{card_id}' not found"
                )));
            }
            let existing_laws = catalog
                .card_world_laws
                .get(card_id)
                .map(|c| c.laws.as_slice())
                .unwrap_or(&[]);
            let merged_laws = merge_user_edited_world_laws(existing_laws, parsed_laws);

            let cache = TheaterCardWorldLawsCache {
                schema_version: WORLD_LAWS_SCHEMA_VERSION,
                card_id: card_id.to_string(),
                source_fingerprint: snapshot.source_fingerprint,
                generated_at: Utc::now().timestamp().max(0) as u64,
                model_used: Some(format!("{provider_name} · {model_name}")),
                laws: merged_laws,
                eligible_entry_count: Some(preview.eligible_entry_count),
                included_entry_count: Some(preview.included_entry_count),
                estimated_input_tokens: Some(preview.estimated_input_tokens),
            };
            catalog
                .card_world_laws
                .insert(card_id.to_string(), cache.clone());
            self.save_meta_only(&mut catalog)?;
            cache
        };

        Ok(json!({
            "cardId": card_id,
            "cache": cache,
            "cached": false,
            "generatedCount": generated_count,
            "preview": preview,
            "budgetTier": effective_tier,
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn card_only_sidecar_route_follows_default_primary_and_reserves_reason_backup_for_failover() {
        let mut cfg = RuntimeConfig::default();
        for (name, url, key, models) in [
            ("Ortensia", "https://primary.example/v1", "k1", vec!["gemini-4-hydrogen"]),
            ("DeepSeek", "https://api.deepseek.com", "k2", vec!["deepseek-v4-pro"]),
        ] {
            let pcfg: crate::infra::loader::config::ProviderConfig = serde_json::from_value(json!({
                "base_url": url,
                "api_key": key,
                "enabled_models": models
            }))
            .unwrap();
            cfg.providers.insert(name.into(), pcfg);
        }
        cfg.reason_primary.provider = "Ortensia".into();
        cfg.reason_primary.model = "gemini-4-hydrogen".into();
        cfg.reason_backup.provider = "DeepSeek".into();
        cfg.reason_backup.model = "deepseek-v4-pro".into();

        // Without memory_primary, card-only sidecar follows theater default primary (NOT reason_backup).
        let (_, prov, model) = resolve_card_only_sidecar_client_and_model(&cfg).unwrap();
        assert_eq!(prov, "Ortensia");
        assert_eq!(model, "gemini-4-hydrogen");

        // On primary failure, card-only failover yields reason_backup.
        let (_, fb_prov, fb_model) = resolve_card_only_fallback_sidecar_client_and_model(
            &cfg,
            "Ortensia",
            "gemini-4-hydrogen",
        )
        .expect("reason_backup should act as card-only failover");
        assert_eq!(fb_prov, "DeepSeek");
        assert_eq!(fb_model, "deepseek-v4-pro");
    }
}
