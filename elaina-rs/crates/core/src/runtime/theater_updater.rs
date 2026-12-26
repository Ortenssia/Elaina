//! Runtime subscription management, SSRF-safe update check/apply, and 1-click rollback
//! for RP Theater cards, worldbooks, presets, and combined bundles.

use chrono::Utc;
use serde_json::{json, Value};

use crate::domain::stage::{CharacterCard, CharacterVisualKind, TheaterPreset, Worldbook};
use crate::interface::new_protocol_id;
use crate::runtime::theater::TheaterManager;
use crate::service::performance::asset_updater::{
    discover_updatable_assets, resolve_manifest_asset_url, DiscoveredUpdateSource,
};
use crate::service::performance::{
    apply_mirror_prefix, fetch_remote_bytes_ssrf_safe, import_sillytavern_preset_json,
    import_worldbook_or_gvu_bundle_json, list_asset_backups, merge_card_in_place,
    merge_preset_in_place, merge_worldbook_in_place, parse_asset_manifest_json,
    parse_github_release_assets, parse_imported_card_bytes, read_asset_backup_payload,
    read_local_source_bytes, validate_public_http_url, write_asset_backup, AssetBackupEntry,
    AssetKind, AssetUpdateCheckResult, BundleUpdatePreviewItem, PresetMergePolicy,
    TheaterAssetSubscription, UpdateSourceKind, MAX_REMOTE_CARD_BYTES, MAX_REMOTE_JSON_BYTES,
};
use crate::{AppError, Result};

impl TheaterManager {
    pub fn save_subscription(
        &self,
        mut sub: TheaterAssetSubscription,
    ) -> Result<TheaterAssetSubscription> {
        sub.name = sub.name.trim().to_string();
        sub.source = sub.source.trim().to_string();
        sub.target_id = sub.target_id.trim().to_string();
        sub.mirror_prefix = sub
            .mirror_prefix
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty());
        sub.asset_pattern = sub
            .asset_pattern
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty());

        if sub.source.is_empty() {
            return Err(AppError::Parse("更新源地址/仓库/路径不能为空".into()));
        }
        if sub.target_id.is_empty() {
            return Err(AppError::Parse("必须指定一个本地关联目标资产".into()));
        }
        match sub.source_kind {
            UpdateSourceKind::ManifestJson | UpdateSourceKind::DirectUrl => {
                let effective = apply_mirror_prefix(&sub.source, sub.mirror_prefix.as_deref());
                validate_public_http_url(&effective)?;
            }
            UpdateSourceKind::GithubRelease => {
                let cleaned = normalize_github_repo(&sub.source)?;
                sub.source = cleaned;
            }
            UpdateSourceKind::LocalPath => {}
        }

        let mut catalog = self.lock_catalog();
        // Verify target exists locally and seed name / version if omitted.
        match sub.asset_kind {
            AssetKind::Card | AssetKind::Bundle => {
                let card = catalog
                    .cards
                    .summary(&sub.target_id)
                    .ok_or_else(|| {
                        AppError::NotFound(format!("未找到目标角色卡 '{}'", sub.target_id))
                    })?;
                if sub.name.is_empty() {
                    sub.name = card.name.clone();
                }
                if sub.installed_version.trim().is_empty() && !card.character_version.is_empty() {
                    sub.installed_version = card.character_version.clone();
                }
            }
            AssetKind::Worldbook => {
                let wb = catalog
                    .worldbooks
                    .iter()
                    .find(|w| w.id == sub.target_id)
                    .ok_or_else(|| {
                        AppError::NotFound(format!("未找到目标世界书 '{}'", sub.target_id))
                    })?;
                if sub.name.is_empty() {
                    sub.name = wb.name.clone();
                }
            }
            AssetKind::Preset => {
                let preset = catalog
                    .presets
                    .iter()
                    .find(|p| p.id == sub.target_id)
                    .ok_or_else(|| {
                        AppError::NotFound(format!("未找到目标预设 '{}'", sub.target_id))
                    })?;
                if preset.builtin {
                    return Err(AppError::PermissionDenied(
                        "内置预设不可绑定远端自动覆盖，请先复制或导入一份自定义预设。".into(),
                    ));
                }
                if sub.name.is_empty() {
                    sub.name = preset.name.clone();
                }
                if sub.installed_version.trim().is_empty() && !preset.version.trim().is_empty() {
                    sub.installed_version = preset.version.trim().to_string();
                }
            }
        }

        if sub.id.trim().is_empty() {
            sub.id = new_protocol_id("sub");
        }
        if let Some(existing) = catalog.subscriptions.iter_mut().find(|s| s.id == sub.id) {
            *existing = sub.clone();
        } else {
            catalog.subscriptions.push(sub.clone());
        }
        self.save_catalog(&mut catalog)?;
        Ok(sub)
    }

    pub fn delete_subscription(&self, subscription_id: &str) -> Result<bool> {
        let mut catalog = self.lock_catalog();
        let before = catalog.subscriptions.len();
        catalog.subscriptions.retain(|s| s.id != subscription_id);
        let removed = catalog.subscriptions.len() < before;
        if removed {
            self.save_catalog(&mut catalog)?;
        }
        Ok(removed)
    }

    /// Read-only scan of all currently installed cards, worldbooks & presets for directly
    /// subscribable auto-update sources and reference/companion links (no re-import required).
    pub fn discover_update_sources(&self) -> Vec<DiscoveredUpdateSource> {
        let catalog = self.lock_catalog();
        let all_cards: Vec<CharacterCard> = catalog
            .cards
            .order()
            .iter()
            .filter_map(|id| catalog.cards.read_transient(id))
            .collect();
        discover_updatable_assets(
            &all_cards,
            &catalog.worldbooks,
            &catalog.presets,
            &catalog.subscriptions,
        )
    }

    pub async fn check_subscriptions(
        &self,
        subscription_id: Option<&str>,
    ) -> Result<Vec<AssetUpdateCheckResult>> {
        let targets: Vec<TheaterAssetSubscription> = {
            let catalog = self.lock_catalog();
            match subscription_id.map(str::trim).filter(|s| !s.is_empty()) {
                Some(id) => catalog
                    .subscriptions
                    .iter()
                    .filter(|s| s.id == id)
                    .cloned()
                    .collect(),
                None => catalog.subscriptions.clone(),
            }
        };
        if let Some(id) = subscription_id.map(str::trim).filter(|s| !s.is_empty()) {
            if targets.is_empty() {
                return Err(AppError::NotFound(format!("未找到更新订阅 '{id}'")));
            }
        }

        let mut results = Vec::with_capacity(targets.len());
        for sub in targets {
            let res = self.check_single_subscription(&sub).await;
            let now = Utc::now().to_rfc3339();
            {
                let mut catalog = self.lock_catalog();
                if let Some(slot) = catalog.subscriptions.iter_mut().find(|s| s.id == sub.id) {
                    slot.last_checked_at = Some(now);
                    slot.has_update = res.has_update;
                    if !res.latest_version.is_empty() {
                        slot.latest_version = Some(res.latest_version.clone());
                    }
                    if !res.changelog.is_empty() {
                        slot.latest_changelog = Some(res.changelog.clone());
                    }
                    slot.last_error = res.error.clone();
                }
                let _ = self.save_catalog(&mut catalog);
            }
            results.push(res);
        }
        Ok(results)
    }

    async fn check_single_subscription(
        &self,
        sub: &TheaterAssetSubscription,
    ) -> AssetUpdateCheckResult {
        match self.probe_subscription_source(sub).await {
            Ok(ok) => ok,
            Err(err) => AssetUpdateCheckResult {
                subscription_id: sub.id.clone(),
                name: sub.name.clone(),
                asset_kind: sub.asset_kind,
                has_update: false,
                current_version: sub.installed_version.clone(),
                latest_version: sub.latest_version.clone().unwrap_or_default(),
                changelog: String::new(),
                remote_sha256: None,
                etag: sub.etag.clone(),
                last_modified: sub.last_modified.clone(),
                summary_lines: Vec::new(),
                bundle_items: Vec::new(),
                error: Some(err.to_string()),
            },
        }
    }

    async fn probe_subscription_source(
        &self,
        sub: &TheaterAssetSubscription,
    ) -> Result<AssetUpdateCheckResult> {
        match sub.source_kind {
            UpdateSourceKind::ManifestJson => {
                let url = apply_mirror_prefix(&sub.source, sub.mirror_prefix.as_deref());
                let fetched = fetch_remote_bytes_ssrf_safe(
                    &url,
                    MAX_REMOTE_JSON_BYTES,
                    None,
                    None,
                    Some("application/json"),
                )
                .await?;
                let raw = String::from_utf8(fetched.bytes)
                    .map_err(|e| AppError::Parse(format!("Manifest 非 UTF-8 编码: {e}")))?;
                let manifest = parse_asset_manifest_json(&raw)?;
                let mut items = Vec::new();
                if let Some(card) = &manifest.card {
                    if let Some(resolved) = resolve_manifest_asset_url(
                        &sub.source,
                        Some(&card.url),
                        card.file.as_deref(),
                    ) {
                        items.push(BundleUpdatePreviewItem {
                            kind: AssetKind::Card,
                            name: if card.name.is_empty() {
                                format!("{}（角色卡）", sub.name)
                            } else {
                                card.name.clone()
                            },
                            source_url: apply_mirror_prefix(
                                &resolved,
                                sub.mirror_prefix.as_deref(),
                            ),
                            sha256: card.sha256.clone(),
                            selected: true,
                        });
                    }
                }
                for wb in &manifest.worldbooks {
                    if let Some(resolved) =
                        resolve_manifest_asset_url(&sub.source, Some(&wb.url), wb.file.as_deref())
                    {
                        items.push(BundleUpdatePreviewItem {
                            kind: AssetKind::Worldbook,
                            name: if wb.name.is_empty() {
                                "关联世界书".into()
                            } else {
                                wb.name.clone()
                            },
                            source_url: apply_mirror_prefix(
                                &resolved,
                                sub.mirror_prefix.as_deref(),
                            ),
                            sha256: wb.sha256.clone(),
                            selected: true,
                        });
                    }
                }
                if let Some(preset) = &manifest.preset {
                    if let Some(resolved) = resolve_manifest_asset_url(
                        &sub.source,
                        Some(&preset.url),
                        preset.file.as_deref(),
                    ) {
                        items.push(BundleUpdatePreviewItem {
                            kind: AssetKind::Preset,
                            name: if preset.name.is_empty() {
                                "配套预设".into()
                            } else {
                                preset.name.clone()
                            },
                            source_url: apply_mirror_prefix(
                                &resolved,
                                sub.mirror_prefix.as_deref(),
                            ),
                            sha256: preset.sha256.clone(),
                            selected: true,
                        });
                    }
                }
                if items.is_empty() {
                    if let Some(resolved) = resolve_manifest_asset_url(
                        &sub.source,
                        manifest.url.as_deref(),
                        manifest.file.as_deref(),
                    ) {
                        items.push(BundleUpdatePreviewItem {
                            kind: if sub.asset_kind == AssetKind::Bundle {
                                AssetKind::Card
                            } else {
                                sub.asset_kind
                            },
                            name: if !manifest.name.trim().is_empty() {
                                manifest.name.trim().to_string()
                            } else {
                                sub.name.clone()
                            },
                            source_url: apply_mirror_prefix(
                                &resolved,
                                sub.mirror_prefix.as_deref(),
                            ),
                            sha256: manifest.sha256.clone(),
                            selected: true,
                        });
                    }
                }
                let latest_ver = if !manifest.version.trim().is_empty() {
                    manifest.version.trim().to_string()
                } else {
                    fetched.sha256[..12.min(fetched.sha256.len())].to_string()
                };
                let norm_installed = sub
                    .installed_version
                    .trim()
                    .trim_start_matches(['v', 'V']);
                let norm_manifest = manifest.version.trim().trim_start_matches(['v', 'V']);
                let has_update = if !norm_installed.is_empty() && !norm_manifest.is_empty() {
                    norm_installed != norm_manifest
                } else {
                    sub.installed_sha256 != fetched.sha256
                };
                let mut summary_lines = vec![format!(
                    "清单包含 {} 项资产（{}）",
                    items.len(),
                    items
                        .iter()
                        .map(|i| i.name.as_str())
                        .collect::<Vec<_>>()
                        .join(" / ")
                )];
                if has_update {
                    summary_lines.push(format!(
                        "检测到新版本：{} → {}",
                        if sub.installed_version.is_empty() {
                            "未记录"
                        } else {
                            &sub.installed_version
                        },
                        latest_ver
                    ));
                }
                Ok(AssetUpdateCheckResult {
                    subscription_id: sub.id.clone(),
                    name: sub.name.clone(),
                    asset_kind: sub.asset_kind,
                    has_update,
                    current_version: sub.installed_version.clone(),
                    latest_version: latest_ver,
                    changelog: manifest.changelog,
                    remote_sha256: Some(fetched.sha256),
                    etag: fetched.etag,
                    last_modified: fetched.last_modified,
                    summary_lines,
                    bundle_items: items,
                    error: None,
                })
            }
            UpdateSourceKind::GithubRelease => {
                let repo = normalize_github_repo(&sub.source)?;
                let api_url = format!("https://api.github.com/repos/{repo}/releases/latest");
                let fetched = fetch_remote_bytes_ssrf_safe(
                    &api_url,
                    MAX_REMOTE_JSON_BYTES,
                    None,
                    None,
                    Some("application/vnd.github+json"),
                )
                .await?;
                let release_json: Value = serde_json::from_slice(&fetched.bytes)
                    .map_err(|e| AppError::Parse(format!("GitHub Release JSON 解析失败: {e}")))?;
                let pick = parse_github_release_assets(
                    &release_json,
                    sub.asset_kind,
                    sub.asset_pattern.as_deref(),
                )?;
                let items: Vec<BundleUpdatePreviewItem> = pick
                    .items
                    .into_iter()
                    .map(|(kind, name, url)| BundleUpdatePreviewItem {
                        kind,
                        name,
                        source_url: apply_mirror_prefix(&url, sub.mirror_prefix.as_deref()),
                        sha256: None,
                        selected: true,
                    })
                    .collect();
                let has_update = sub.installed_version.trim() != pick.tag.trim() && !items.is_empty();
                let mut summary_lines = Vec::new();
                if items.is_empty() {
                    summary_lines.push("Release 中未匹配到对应类型文件（可检查文件名过滤规则）".into());
                } else {
                    summary_lines.push(format!(
                        "Release {} 匹配到 {} 个资产：{}",
                        pick.tag,
                        items.len(),
                        items
                            .iter()
                            .map(|i| i.name.as_str())
                            .collect::<Vec<_>>()
                            .join("、")
                    ));
                }
                Ok(AssetUpdateCheckResult {
                    subscription_id: sub.id.clone(),
                    name: sub.name.clone(),
                    asset_kind: sub.asset_kind,
                    has_update,
                    current_version: sub.installed_version.clone(),
                    latest_version: pick.tag,
                    changelog: pick.changelog,
                    remote_sha256: None,
                    etag: fetched.etag,
                    last_modified: fetched.last_modified,
                    summary_lines,
                    bundle_items: items,
                    error: None,
                })
            }
            UpdateSourceKind::DirectUrl => {
                let url = apply_mirror_prefix(&sub.source, sub.mirror_prefix.as_deref());
                let max_bytes = if sub.asset_kind == AssetKind::Card {
                    MAX_REMOTE_CARD_BYTES
                } else {
                    MAX_REMOTE_JSON_BYTES
                };
                let fetched = fetch_remote_bytes_ssrf_safe(
                    &url,
                    max_bytes,
                    sub.etag.as_deref(),
                    sub.last_modified.as_deref(),
                    None,
                )
                .await?;
                if fetched.not_modified {
                    return Ok(AssetUpdateCheckResult {
                        subscription_id: sub.id.clone(),
                        name: sub.name.clone(),
                        asset_kind: sub.asset_kind,
                        has_update: false,
                        current_version: sub.installed_version.clone(),
                        latest_version: sub.installed_version.clone(),
                        changelog: String::new(),
                        remote_sha256: Some(sub.installed_sha256.clone()),
                        etag: fetched.etag,
                        last_modified: fetched.last_modified,
                        summary_lines: vec!["远端返回 304 Not Modified，已是最新。".into()],
                        bundle_items: Vec::new(),
                        error: None,
                    });
                }
                let has_update = sub.installed_sha256 != fetched.sha256;
                let summary_lines = self.preview_diff_for_bytes(sub, &fetched.bytes);
                let short_sha = fetched.sha256[..10.min(fetched.sha256.len())].to_string();
                Ok(AssetUpdateCheckResult {
                    subscription_id: sub.id.clone(),
                    name: sub.name.clone(),
                    asset_kind: sub.asset_kind,
                    has_update,
                    current_version: sub.installed_version.clone(),
                    latest_version: format!("sha:{short_sha}"),
                    changelog: String::new(),
                    remote_sha256: Some(fetched.sha256),
                    etag: fetched.etag,
                    last_modified: fetched.last_modified,
                    summary_lines,
                    bundle_items: vec![BundleUpdatePreviewItem {
                        kind: sub.asset_kind,
                        name: sub.name.clone(),
                        source_url: url,
                        sha256: None,
                        selected: true,
                    }],
                    error: None,
                })
            }
            UpdateSourceKind::LocalPath => {
                let max_bytes = if sub.asset_kind == AssetKind::Card {
                    MAX_REMOTE_CARD_BYTES
                } else {
                    MAX_REMOTE_JSON_BYTES
                };
                let (resolved_path, bytes, sha) = read_local_source_bytes(
                    &sub.source,
                    sub.asset_kind,
                    sub.asset_pattern.as_deref(),
                    max_bytes,
                )?;
                if sub.asset_kind == AssetKind::Bundle {
                    let raw = String::from_utf8(bytes)
                        .map_err(|e| AppError::Parse(format!("本地清单非 UTF-8 编码: {e}")))?;
                    let manifest = parse_asset_manifest_json(&raw)?;
                    let base_dir = resolved_path
                        .parent()
                        .unwrap_or_else(|| std::path::Path::new("."));
                    let resolve_local_ref = |raw_ref: &str| -> String {
                        let p = std::path::Path::new(raw_ref.trim());
                        if p.is_absolute() {
                            p.to_string_lossy().to_string()
                        } else {
                            base_dir.join(p).to_string_lossy().to_string()
                        }
                    };
                    let mut items = Vec::new();
                    if let Some(card) = &manifest.card {
                        let raw_ref = if !card.url.trim().is_empty() {
                            Some(card.url.as_str())
                        } else {
                            card.file.as_deref()
                        };
                        if let Some(r) = raw_ref.filter(|s| !s.trim().is_empty()) {
                            items.push(BundleUpdatePreviewItem {
                                kind: AssetKind::Card,
                                name: if card.name.is_empty() {
                                    format!("{}（角色卡）", sub.name)
                                } else {
                                    card.name.clone()
                                },
                                source_url: resolve_local_ref(r),
                                sha256: card.sha256.clone(),
                                selected: true,
                            });
                        }
                    }
                    for wb in &manifest.worldbooks {
                        let raw_ref = if !wb.url.trim().is_empty() {
                            Some(wb.url.as_str())
                        } else {
                            wb.file.as_deref()
                        };
                        if let Some(r) = raw_ref.filter(|s| !s.trim().is_empty()) {
                            items.push(BundleUpdatePreviewItem {
                                kind: AssetKind::Worldbook,
                                name: if wb.name.is_empty() {
                                    "关联世界书".into()
                                } else {
                                    wb.name.clone()
                                },
                                source_url: resolve_local_ref(r),
                                sha256: wb.sha256.clone(),
                                selected: true,
                            });
                        }
                    }
                    if let Some(preset) = &manifest.preset {
                        let raw_ref = if !preset.url.trim().is_empty() {
                            Some(preset.url.as_str())
                        } else {
                            preset.file.as_deref()
                        };
                        if let Some(r) = raw_ref.filter(|s| !s.trim().is_empty()) {
                            items.push(BundleUpdatePreviewItem {
                                kind: AssetKind::Preset,
                                name: if preset.name.is_empty() {
                                    "配套预设".into()
                                } else {
                                    preset.name.clone()
                                },
                                source_url: resolve_local_ref(r),
                                sha256: preset.sha256.clone(),
                                selected: true,
                            });
                        }
                    }
                    if items.is_empty() {
                        let raw_ref = manifest
                            .url
                            .as_deref()
                            .filter(|s| !s.trim().is_empty())
                            .or_else(|| manifest.file.as_deref().filter(|s| !s.trim().is_empty()));
                        if let Some(r) = raw_ref {
                            items.push(BundleUpdatePreviewItem {
                                kind: AssetKind::Card,
                                name: if !manifest.name.trim().is_empty() {
                                    manifest.name.trim().to_string()
                                } else {
                                    sub.name.clone()
                                },
                                source_url: resolve_local_ref(r),
                                sha256: manifest.sha256.clone(),
                                selected: true,
                            });
                        }
                    }
                    let latest_ver = if !manifest.version.trim().is_empty() {
                        manifest.version.trim().to_string()
                    } else {
                        format!("local:{}", &sha[..10.min(sha.len())])
                    };
                    let has_update = if !sub.installed_version.trim().is_empty()
                        && !manifest.version.trim().is_empty()
                    {
                        sub.installed_version.trim() != manifest.version.trim()
                    } else {
                        sub.installed_sha256 != sha
                    };
                    let summary_lines = vec![
                        format!("本地清单：{}", resolved_path.display()),
                        format!("清单包含 {} 项资产", items.len()),
                    ];
                    return Ok(AssetUpdateCheckResult {
                        subscription_id: sub.id.clone(),
                        name: sub.name.clone(),
                        asset_kind: sub.asset_kind,
                        has_update,
                        current_version: sub.installed_version.clone(),
                        latest_version: latest_ver,
                        changelog: manifest.changelog,
                        remote_sha256: Some(sha),
                        etag: None,
                        last_modified: None,
                        summary_lines,
                        bundle_items: items,
                        error: None,
                    });
                }
                let has_update = sub.installed_sha256 != sha;
                let mut summary_lines = vec![format!("本地源文件：{}", resolved_path.display())];
                summary_lines.extend(self.preview_diff_for_bytes(sub, &bytes));
                let short_sha = sha[..10.min(sha.len())].to_string();
                Ok(AssetUpdateCheckResult {
                    subscription_id: sub.id.clone(),
                    name: sub.name.clone(),
                    asset_kind: sub.asset_kind,
                    has_update,
                    current_version: sub.installed_version.clone(),
                    latest_version: format!("local:{short_sha}"),
                    changelog: String::new(),
                    remote_sha256: Some(sha),
                    etag: None,
                    last_modified: None,
                    summary_lines,
                    bundle_items: vec![BundleUpdatePreviewItem {
                        kind: sub.asset_kind,
                        name: sub.name.clone(),
                        source_url: resolved_path.to_string_lossy().to_string(),
                        sha256: None,
                        selected: true,
                    }],
                    error: None,
                })
            }
        }
    }

    fn preview_diff_for_bytes(&self, sub: &TheaterAssetSubscription, bytes: &[u8]) -> Vec<String> {
        let mut catalog = self.lock_catalog();
        match sub.asset_kind {
            AssetKind::Card => {
                let Some(existing) = catalog.cards.get(&sub.target_id) else {
                    return Vec::new();
                };
                match parse_imported_card_bytes(bytes) {
                    Ok(parsed) => merge_card_in_place(existing, parsed.card).1,
                    Err(e) => vec![format!("预览解析提示：{e}")],
                }
            }
            AssetKind::Worldbook => {
                let Some(existing) = catalog.worldbooks.iter().find(|w| w.id == sub.target_id) else {
                    return Vec::new();
                };
                match std::str::from_utf8(bytes)
                    .ok()
                    .and_then(|s| import_worldbook_or_gvu_bundle_json(s, Some(&existing.name)).ok())
                    .and_then(|b| b.worldbooks.into_iter().next())
                {
                    Some(incoming) => merge_worldbook_in_place(existing, incoming).1,
                    None => vec!["世界书预览解析失败（请检查 JSON 格式）".into()],
                }
            }
            AssetKind::Preset => {
                let Some(existing) = catalog.presets.iter().find(|p| p.id == sub.target_id) else {
                    return Vec::new();
                };
                match std::str::from_utf8(bytes)
                    .ok()
                    .and_then(|s| import_sillytavern_preset_json(s, Some(&existing.name)).ok())
                {
                    Some(incoming) => {
                        merge_preset_in_place(existing, incoming, sub.preset_merge_policy).1
                    }
                    None => vec!["预设预览解析失败（请检查 JSON 格式）".into()],
                }
            }
            AssetKind::Bundle => Vec::new(),
        }
    }

    /// Explicitly apply a checked subscription update:
    /// 1) Writes automatic timestamped backups under `Data/Theater/Backups/` before mutating.
    /// 2) Performs ID-preserving in-place merges so sessions, voice bindings & toggles survive.
    pub async fn apply_subscription(
        &self,
        subscription_id: &str,
        selected_kinds: Option<Vec<AssetKind>>,
        merge_policy_override: Option<PresetMergePolicy>,
    ) -> Result<Value> {
        let sub = {
            let catalog = self.lock_catalog();
            catalog
                .subscriptions
                .iter()
                .find(|s| s.id == subscription_id)
                .cloned()
                .ok_or_else(|| AppError::NotFound(format!("未找到更新订阅 '{subscription_id}'")))?
        };
        let policy = merge_policy_override.unwrap_or(sub.preset_merge_policy);
        let check = self.probe_subscription_source(&sub).await?;
        let filter_set: Option<std::collections::HashSet<AssetKind>> =
            selected_kinds.map(|v| v.into_iter().collect());

        // Phase 1: Prefetch and verify ALL selected items before mutating catalog so a mid-flight
        // network failure or SHA-256 mismatch cannot leave a half-upgraded bundle.
        let mut prefetched: Vec<(&BundleUpdatePreviewItem, Vec<u8>, String)> = Vec::new();
        for item in &check.bundle_items {
            if let Some(set) = &filter_set {
                if !set.contains(&item.kind) {
                    continue;
                }
            }
            if item.kind == AssetKind::Bundle {
                continue;
            }
            let max_bytes = if item.kind == AssetKind::Card {
                MAX_REMOTE_CARD_BYTES
            } else {
                MAX_REMOTE_JSON_BYTES
            };
            let (bytes, sha) = if sub.source_kind == UpdateSourceKind::LocalPath {
                let (_, b, s) =
                    read_local_source_bytes(&item.source_url, item.kind, None, max_bytes)?;
                if let Some(expected) = item
                    .sha256
                    .as_deref()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                {
                    if !expected.eq_ignore_ascii_case(&s) {
                        return Err(AppError::Parse(format!(
                            "安全校验失败：「{}」SHA-256 不匹配（预期 {expected}，实际 {s}）",
                            item.name
                        )));
                    }
                }
                (b, s)
            } else {
                let fetched =
                    fetch_remote_bytes_ssrf_safe(&item.source_url, max_bytes, None, None, None)
                        .await?;
                if let Some(expected) = item
                    .sha256
                    .as_deref()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                {
                    if !expected.eq_ignore_ascii_case(&fetched.sha256) {
                        return Err(AppError::Parse(format!(
                            "安全校验失败：「{}」SHA-256 不匹配（预期 {expected}，实际 {}）",
                            item.name, fetched.sha256
                        )));
                    }
                }
                (fetched.bytes, fetched.sha256)
            };
            if matches!(item.kind, AssetKind::Worldbook | AssetKind::Preset) {
                std::str::from_utf8(&bytes).map_err(|e| {
                    AppError::Parse(format!("「{}」非有效 UTF-8 编码: {e}", item.name))
                })?;
            }
            prefetched.push((item, bytes, sha));
        }

        if prefetched.is_empty() {
            return Err(AppError::Parse("没有可应用的更新项（请先勾选至少一项资产）".into()));
        }

        // Phase 2: Apply verified assets in place and collect linked worldbook / preset IDs
        // so future Bundle updates always merge in place instead of duplicating assets.
        let mut applied_summary: Vec<String> = Vec::new();
        let mut backup_ids: Vec<String> = Vec::new();
        let mut updated_sha = check.remote_sha256.clone().unwrap_or_default();
        let mut resolved_linked_wb_ids: Vec<String> = sub.linked_worldbook_ids.clone();
        let mut resolved_linked_preset_id: Option<String> = sub.linked_preset_id.clone();

        for (item, bytes, sha) in prefetched {
            if updated_sha.is_empty() {
                updated_sha = sha;
            }
            match item.kind {
                AssetKind::Card => {
                    let (summary, bak_id) =
                        self.apply_card_bytes_in_place(&sub.target_id, &bytes)?;
                    applied_summary.extend(summary);
                    backup_ids.push(bak_id);
                }
                AssetKind::Worldbook => {
                    let raw = String::from_utf8(bytes)
                        .map_err(|e| AppError::Parse(format!("世界书非 UTF-8 编码: {e}")))?;
                    let target_wb_id = if sub.asset_kind == AssetKind::Worldbook {
                        Some(sub.target_id.clone())
                    } else {
                        self.find_matching_linked_worldbook(&sub, &item.name)
                    };
                    let (summary, bak_opt, applied_wb_id) = self.apply_worldbook_json_in_place(
                        target_wb_id.as_deref(),
                        &raw,
                        Some(&item.name),
                    )?;
                    applied_summary.extend(summary);
                    if let Some(bid) = bak_opt {
                        backup_ids.push(bid);
                    }
                    if sub.asset_kind == AssetKind::Bundle
                        && !resolved_linked_wb_ids.contains(&applied_wb_id)
                    {
                        resolved_linked_wb_ids.push(applied_wb_id);
                    }
                }
                AssetKind::Preset => {
                    let raw = String::from_utf8(bytes)
                        .map_err(|e| AppError::Parse(format!("预设非 UTF-8 编码: {e}")))?;
                    let target_preset_id = if sub.asset_kind == AssetKind::Preset {
                        Some(sub.target_id.clone())
                    } else {
                        resolved_linked_preset_id.clone()
                    };
                    let (summary, bak_opt, applied_preset_id) = self.apply_preset_json_in_place(
                        target_preset_id.as_deref(),
                        &raw,
                        Some(&item.name),
                        policy,
                    )?;
                    applied_summary.extend(summary);
                    if let Some(bid) = bak_opt {
                        backup_ids.push(bid);
                    }
                    if sub.asset_kind == AssetKind::Bundle {
                        resolved_linked_preset_id = Some(applied_preset_id);
                    }
                }
                AssetKind::Bundle => {}
            }
        }

        if applied_summary.is_empty() {
            return Err(AppError::Parse("没有可应用的更新项（请先勾选至少一项资产）".into()));
        }

        let now = Utc::now().to_rfc3339();
        let updated_sub = {
            let mut catalog = self.lock_catalog();
            let slot = catalog
                .subscriptions
                .iter_mut()
                .find(|s| s.id == subscription_id)
                .ok_or_else(|| AppError::NotFound(format!("未找到更新订阅 '{subscription_id}'")))?;
            if slot.asset_kind == AssetKind::Bundle {
                for wb_id in resolved_linked_wb_ids {
                    if !slot.linked_worldbook_ids.contains(&wb_id) {
                        slot.linked_worldbook_ids.push(wb_id);
                    }
                }
                if let Some(pid) = resolved_linked_preset_id {
                    slot.linked_preset_id = Some(pid);
                }
            }
            if !check.latest_version.is_empty() {
                slot.installed_version = check.latest_version.clone();
                slot.latest_version = Some(check.latest_version.clone());
            }
            if !updated_sha.is_empty() {
                slot.installed_sha256 = updated_sha;
            }
            slot.etag = check.etag;
            slot.last_modified = check.last_modified;
            slot.has_update = false;
            slot.last_checked_at = Some(now.clone());
            slot.last_updated_at = Some(now);
            slot.last_error = None;
            let cloned = slot.clone();
            self.save_catalog(&mut catalog)?;
            cloned
        };

        Ok(json!({
            "subscription": updated_sub,
            "appliedSummary": applied_summary,
            "backupIds": backup_ids,
            "snapshot": self.snapshot()?,
        }))
    }

    fn find_matching_linked_worldbook(
        &self,
        sub: &TheaterAssetSubscription,
        incoming_name: &str,
    ) -> Option<String> {
        let catalog = self.lock_catalog();
        if sub.linked_worldbook_ids.len() == 1 {
            return Some(sub.linked_worldbook_ids[0].clone());
        }
        let norm = incoming_name
            .trim()
            .trim_end_matches(".json")
            .to_lowercase();
        for wb_id in &sub.linked_worldbook_ids {
            if let Some(wb) = catalog.worldbooks.iter().find(|w| w.id == *wb_id) {
                if wb.name.trim().to_lowercase() == norm {
                    return Some(wb.id.clone());
                }
            }
        }
        catalog
            .worldbooks
            .iter()
            .find(|w| w.name.trim().to_lowercase() == norm)
            .map(|w| w.id.clone())
    }

    fn apply_card_bytes_in_place(
        &self,
        target_card_id: &str,
        bytes: &[u8],
    ) -> Result<(Vec<String>, String)> {
        let parsed = parse_imported_card_bytes(bytes)?;
        let mut incoming = parsed.card;
        if let Some((ext, avatar_bytes)) = parsed.avatar_bytes {
            let avatars_dir = self.theater_dir.join("Avatars");
            std::fs::create_dir_all(&avatars_dir)?;
            let avatar_file = avatars_dir.join(format!("{target_card_id}.{ext}"));
            std::fs::write(&avatar_file, avatar_bytes)?;
            incoming.avatar_path = Some(avatar_file.to_string_lossy().to_string());
        }
        if !parsed.expression_assets.is_empty() {
            let assets_dir = self.theater_dir.join("Assets").join(target_card_id);
            std::fs::create_dir_all(&assets_dir)?;
            for (emotion, ext, data) in parsed.expression_assets {
                let sprite_file = assets_dir.join(format!("{emotion}.{ext}"));
                std::fs::write(&sprite_file, data)?;
                incoming
                    .expression_sprites
                    .insert(emotion, sprite_file.to_string_lossy().to_string());
            }
            incoming.visual_kind = CharacterVisualKind::PortraitSprites;
        }

        let mut catalog = self.lock_catalog();
        let existing = catalog
            .cards
            .get_mut(target_card_id)
            .ok_or_else(|| AppError::NotFound(format!("未找到角色卡 '{target_card_id}'")))?;
        let bak = write_asset_backup(
            &self.theater_dir,
            AssetKind::Card,
            target_card_id,
            &existing.name,
            &existing.character_version,
            serde_json::to_value(&*existing)?,
        )?;
        let (merged, diff) = merge_card_in_place(existing, incoming);
        *existing = merged;
        self.save_catalog(&mut catalog)?;
        Ok((diff, bak.backup_id))
    }

    fn apply_worldbook_json_in_place(
        &self,
        target_wb_id: Option<&str>,
        raw_json: &str,
        fallback_name: Option<&str>,
    ) -> Result<(Vec<String>, Option<String>, String)> {
        let bundle = import_worldbook_or_gvu_bundle_json(raw_json, fallback_name)?;
        let incoming = bundle
            .worldbooks
            .into_iter()
            .next()
            .ok_or_else(|| AppError::Parse("世界书 JSON 缺少有效词条".into()))?;
        let mut catalog = self.lock_catalog();
        if let Some(tid) = target_wb_id {
            if let Some(existing) = catalog.worldbooks.iter_mut().find(|w| w.id == tid) {
                let bak = write_asset_backup(
                    &self.theater_dir,
                    AssetKind::Worldbook,
                    tid,
                    &existing.name,
                    &existing.updated_at,
                    serde_json::to_value(&*existing)?,
                )?;
                let (merged, diff) = merge_worldbook_in_place(existing, incoming);
                let applied_id = merged.id.clone();
                *existing = merged;
                self.save_catalog(&mut catalog)?;
                return Ok((diff, Some(bak.backup_id), applied_id));
            }
        }
        let name = incoming.name.clone();
        let count = incoming.entries.len();
        let applied_id = incoming.id.clone();
        catalog.worldbooks.push(incoming);
        self.save_catalog(&mut catalog)?;
        Ok((
            vec![format!("已新增关联世界书「{name}」（共 {count} 条）")],
            None,
            applied_id,
        ))
    }

    fn apply_preset_json_in_place(
        &self,
        target_preset_id: Option<&str>,
        raw_json: &str,
        fallback_name: Option<&str>,
        policy: PresetMergePolicy,
    ) -> Result<(Vec<String>, Option<String>, String)> {
        let incoming = import_sillytavern_preset_json(raw_json, fallback_name)?;
        let mut catalog = self.lock_catalog();
        if let Some(tid) = target_preset_id {
            if let Some(existing) = catalog.presets.iter_mut().find(|p| p.id == tid && !p.builtin) {
                let bak = write_asset_backup(
                    &self.theater_dir,
                    AssetKind::Preset,
                    tid,
                    &existing.name,
                    &existing.updated_at,
                    serde_json::to_value(&*existing)?,
                )?;
                let (merged, diff) = merge_preset_in_place(existing, incoming, policy);
                let applied_id = merged.id.clone();
                *existing = merged;
                self.save_catalog(&mut catalog)?;
                return Ok((diff, Some(bak.backup_id), applied_id));
            }
        }
        let name = incoming.name.clone();
        let applied_id = incoming.id.clone();
        catalog.presets.push(incoming);
        self.save_catalog(&mut catalog)?;
        Ok((vec![format!("已新增配套预设「{name}」")], None, applied_id))
    }

    pub fn list_backups_for_asset(
        &self,
        asset_kind: AssetKind,
        target_id: &str,
    ) -> Vec<AssetBackupEntry> {
        list_asset_backups(&self.theater_dir, asset_kind, target_id)
    }

    pub fn rollback_asset(
        &self,
        asset_kind: AssetKind,
        target_id: &str,
        backup_id: &str,
    ) -> Result<Value> {
        let (restored_version, payload) =
            read_asset_backup_payload(&self.theater_dir, asset_kind, target_id, backup_id)?;
        let mut catalog = self.lock_catalog();
        match asset_kind {
            AssetKind::Card | AssetKind::Bundle => {
                let restored: CharacterCard = serde_json::from_value(payload)
                    .map_err(|e| AppError::Parse(format!("备份角色卡反序列化失败: {e}")))?;
                let slot = catalog
                    .cards
                    .get_mut(target_id)
                    .ok_or_else(|| AppError::NotFound(format!("未找到角色卡 '{target_id}'")))?;
                let _ = write_asset_backup(
                    &self.theater_dir,
                    AssetKind::Card,
                    target_id,
                    &format!("{}（回滚前安全点）", slot.name),
                    &slot.character_version,
                    serde_json::to_value(&*slot)?,
                );
                *slot = restored;
            }
            AssetKind::Worldbook => {
                let restored: Worldbook = serde_json::from_value(payload)
                    .map_err(|e| AppError::Parse(format!("备份世界书反序列化失败: {e}")))?;
                let slot = catalog
                    .worldbooks
                    .iter_mut()
                    .find(|w| w.id == target_id)
                    .ok_or_else(|| AppError::NotFound(format!("未找到世界书 '{target_id}'")))?;
                let _ = write_asset_backup(
                    &self.theater_dir,
                    AssetKind::Worldbook,
                    target_id,
                    &format!("{}（回滚前安全点）", slot.name),
                    &slot.updated_at,
                    serde_json::to_value(&*slot)?,
                );
                *slot = restored;
            }
            AssetKind::Preset => {
                let restored: TheaterPreset = serde_json::from_value(payload)
                    .map_err(|e| AppError::Parse(format!("备份预设反序列化失败: {e}")))?;
                let slot = catalog
                    .presets
                    .iter_mut()
                    .find(|p| p.id == target_id && !p.builtin)
                    .ok_or_else(|| AppError::NotFound(format!("未找到预设 '{target_id}'")))?;
                let _ = write_asset_backup(
                    &self.theater_dir,
                    AssetKind::Preset,
                    target_id,
                    &format!("{}（回滚前安全点）", slot.name),
                    &slot.updated_at,
                    serde_json::to_value(&*slot)?,
                );
                *slot = restored;
            }
        }
        self.save_catalog(&mut catalog)?;
        drop(catalog);
        Ok(json!({
            "restoredVersion": restored_version,
            "backupId": backup_id,
            "snapshot": self.snapshot()?,
        }))
    }
}

fn normalize_github_repo(raw: &str) -> Result<String> {
    let trimmed = raw
        .trim()
        .trim_start_matches("https://github.com/")
        .trim_start_matches("http://github.com/")
        .trim_end_matches(".git")
        .trim_matches('/');
    let parts: Vec<&str> = trimmed.split('/').filter(|s| !s.is_empty()).collect();
    if parts.len() < 2 {
        return Err(AppError::Parse(
            "GitHub 仓库格式无效，请输入 `owner/repo` 或完整 GitHub 仓库链接".into(),
        ));
    }
    Ok(format!("{}/{}", parts[0], parts[1]))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::runtime::theater::BUILTIN_ELAINA_CARD_ID;

    #[tokio::test]
    async fn local_path_subscription_checks_applies_in_place_and_rolls_back() {
        let root = std::env::temp_dir().join(format!(
            "elaina_theater_updater_e2e_{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&root);
        let mgr = TheaterManager::new(&root);

        // 1. Import a v1 worldbook and bind it to a session.
        let wb_v1_json = r#"{
            "name": "冒险典籍",
            "entries": {
                "0": { "uid": 0, "key": ["灯塔"], "comment": "港湾灯塔", "content": "旧版设定：木质灯塔。" }
            }
        }"#;
        let wb_v1 = mgr.import_worldbook_json(wb_v1_json, None).unwrap();
        let original_wb_id = wb_v1.id.clone();

        let sess = mgr.create_session(BUILTIN_ELAINA_CARD_ID, None, None).unwrap();
        let _ = mgr
            .update_session_settings(&sess.id, None, None, None, Some(vec![original_wb_id.clone()]), None, None)
            .unwrap();

        // 2. Write v2 worldbook (with 2 entries, which would normally change its hash ID!).
        let watch_dir = root.join("WatchedWorldbooks");
        std::fs::create_dir_all(&watch_dir).unwrap();
        let wb_file = watch_dir.join("adventure_v2.json");
        std::fs::write(
            &wb_file,
            r#"{
                "name": "冒险典籍",
                "entries": {
                    "0": { "uid": 0, "key": ["灯塔"], "comment": "港湾灯塔", "content": "新版设定：石砌魔法灯塔。" },
                    "1": { "uid": 1, "key": ["星港"], "comment": "星港密室", "content": "新增设定：潮汐机关。" }
                }
            }"#,
        )
        .unwrap();

        // 3. Subscribe local path -> check -> apply in-place!
        let sub = mgr
            .save_subscription(TheaterAssetSubscription {
                id: String::new(),
                name: "冒险典籍订阅".into(),
                asset_kind: AssetKind::Worldbook,
                target_id: original_wb_id.clone(),
                linked_worldbook_ids: Vec::new(),
                linked_preset_id: None,
                source_kind: UpdateSourceKind::LocalPath,
                source: wb_file.to_string_lossy().to_string(),
                mirror_prefix: None,
                asset_pattern: None,
                installed_version: "1.0".into(),
                installed_sha256: String::new(),
                etag: None,
                last_modified: None,
                preset_merge_policy: PresetMergePolicy::PreserveUserToggles,
                auto_check: true,
                last_checked_at: None,
                last_updated_at: None,
                latest_version: None,
                latest_changelog: None,
                has_update: false,
                last_error: None,
            })
            .unwrap();

        let checks = mgr.check_subscriptions(Some(&sub.id)).await.unwrap();
        assert_eq!(checks.len(), 1);
        assert!(checks[0].has_update);
        assert!(checks[0].summary_lines.iter().any(|l| l.contains("+1 新增")));

        let applied = mgr.apply_subscription(&sub.id, None, None).await.unwrap();
        assert_eq!(applied["subscription"]["hasUpdate"], json!(false));
        let backups = mgr.list_backups_for_asset(AssetKind::Worldbook, &original_wb_id);
        assert_eq!(backups.len(), 1);

        // Verify worldbook ID stayed identical, entries upgraded to 2, and session still references it.
        {
            let catalog = mgr.lock_catalog();
            assert_eq!(catalog.worldbooks.len(), 1);
            let wb = &catalog.worldbooks[0];
            assert_eq!(wb.id, original_wb_id);
            assert_eq!(wb.entries.len(), 2);
            assert!(wb.entries[0].content.contains("石砌魔法灯塔"));
        }

        // 4. Rollback to v1 and verify restoration!
        let _ = mgr
            .rollback_asset(AssetKind::Worldbook, &original_wb_id, &backups[0].backup_id)
            .unwrap();
        {
            let catalog = mgr.lock_catalog();
            let wb = &catalog.worldbooks[0];
            assert_eq!(wb.id, original_wb_id);
            assert_eq!(wb.entries.len(), 1);
            assert!(wb.entries[0].content.contains("木质灯塔"));
        }

        let _ = std::fs::remove_dir_all(&root);
    }

    #[tokio::test]
    async fn bundle_subscription_writes_back_linked_ids_and_updates_in_place_without_duplicates() {
        let root = std::env::temp_dir().join(format!(
            "elaina_theater_bundle_e2e_{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&root);
        let mgr = TheaterManager::new(&root);

        let bundle_dir = root.join("BundleSource");
        std::fs::create_dir_all(&bundle_dir).unwrap();
        let wb_file = bundle_dir.join("bundle_wb.json");
        let preset_file = bundle_dir.join("bundle_preset.json");
        let manifest_file = bundle_dir.join("manifest.json");

        std::fs::write(
            &wb_file,
            r#"{
                "name": "套装世界书",
                "entries": {
                    "0": { "uid": 0, "key": ["塔"], "comment": "高塔", "content": "v1 高塔" }
                }
            }"#,
        )
        .unwrap();
        std::fs::write(
            &preset_file,
            r#"{
                "temperature": 0.9,
                "prompts": [
                    { "identifier": "main", "name": "Main", "role": "system", "content": "v1 preset prompt", "enabled": true }
                ],
                "prompt_order": [{ "character_id": 100001, "order": [{ "identifier": "main", "enabled": true }] }]
            }"#,
        )
        .unwrap();
        let manifest_v1 = json!({
            "schemaVersion": 1,
            "name": "测试全家桶",
            "version": "1.0.0",
            "worldbooks": [{ "name": "套装世界书", "url": wb_file.to_string_lossy() }],
            "preset": { "name": "套装预设", "url": preset_file.to_string_lossy() }
        });
        std::fs::write(&manifest_file, serde_json::to_string_pretty(&manifest_v1).unwrap()).unwrap();

        let sub = mgr
            .save_subscription(TheaterAssetSubscription {
                id: String::new(),
                name: "测试全家桶订阅".into(),
                asset_kind: AssetKind::Bundle,
                target_id: BUILTIN_ELAINA_CARD_ID.into(),
                linked_worldbook_ids: Vec::new(),
                linked_preset_id: None,
                source_kind: UpdateSourceKind::LocalPath,
                source: manifest_file.to_string_lossy().to_string(),
                mirror_prefix: None,
                asset_pattern: None,
                installed_version: String::new(),
                installed_sha256: String::new(),
                etag: None,
                last_modified: None,
                preset_merge_policy: PresetMergePolicy::PreserveUserToggles,
                auto_check: true,
                last_checked_at: None,
                last_updated_at: None,
                latest_version: None,
                latest_changelog: None,
                has_update: false,
                last_error: None,
            })
            .unwrap();

        // First apply: creates linked worldbook + preset and writes their IDs back onto subscription.
        let presets_before = mgr.lock_catalog().presets.len();
        let wbs_before = mgr.lock_catalog().worldbooks.len();
        let res1 = mgr.apply_subscription(&sub.id, None, None).await.unwrap();
        let sub_after_1: TheaterAssetSubscription =
            serde_json::from_value(res1["subscription"].clone()).unwrap();
        assert_eq!(sub_after_1.linked_worldbook_ids.len(), 1);
        assert!(sub_after_1.linked_preset_id.is_some());
        assert_eq!(mgr.lock_catalog().worldbooks.len(), wbs_before + 1);
        assert_eq!(mgr.lock_catalog().presets.len(), presets_before + 1);

        // Update both files to v2 and bump manifest version.
        std::fs::write(
            &wb_file,
            r#"{
                "name": "套装世界书",
                "entries": {
                    "0": { "uid": 0, "key": ["塔"], "comment": "高塔", "content": "v2 高塔更新" },
                    "1": { "uid": 1, "key": ["钟"], "comment": "古钟", "content": "v2 新增词条" }
                }
            }"#,
        )
        .unwrap();
        std::fs::write(
            &preset_file,
            r#"{
                "temperature": 0.9,
                "prompts": [
                    { "identifier": "main", "name": "Main", "role": "system", "content": "v2 preset prompt", "enabled": true }
                ],
                "prompt_order": [{ "character_id": 100001, "order": [{ "identifier": "main", "enabled": true }] }]
            }"#,
        )
        .unwrap();
        let manifest_v2 = json!({
            "schemaVersion": 1,
            "name": "测试全家桶",
            "version": "2.0.0",
            "worldbooks": [{ "name": "套装世界书", "url": wb_file.to_string_lossy() }],
            "preset": { "name": "套装预设", "url": preset_file.to_string_lossy() }
        });
        std::fs::write(&manifest_file, serde_json::to_string_pretty(&manifest_v2).unwrap()).unwrap();

        // Second apply: MUST merge in-place using written-back linked IDs without duplicating!
        let _res2 = mgr.apply_subscription(&sub.id, None, None).await.unwrap();
        {
            let catalog = mgr.lock_catalog();
            assert_eq!(
                catalog.worldbooks.len(),
                wbs_before + 1,
                "Bundle re-apply must not duplicate worldbooks"
            );
            assert_eq!(
                catalog.presets.len(),
                presets_before + 1,
                "Bundle re-apply must not duplicate presets"
            );
            let wb = catalog
                .worldbooks
                .iter()
                .find(|w| w.id == sub_after_1.linked_worldbook_ids[0])
                .expect("linked worldbook exists");
            assert_eq!(wb.entries.len(), 2);
            let preset = catalog
                .presets
                .iter()
                .find(|p| Some(&p.id) == sub_after_1.linked_preset_id.as_ref())
                .expect("linked preset exists");
            assert!(preset.prompts[0].content.contains("v2 preset prompt"));
        }

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn discover_update_sources_dispatch_returns_camel_case_items_for_imported_hemini() {
        let root = std::env::temp_dir().join(format!(
            "elaina_theater_discover_dispatch_{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&root);
        let mgr = TheaterManager::new(&root);

        let hemini_json = r#"{
            "name": "Hemini-1.1.5",
            "prompts": [
                { "identifier": "main", "name": "Main", "role": "system", "content": "System", "enabled": true },
                { "identifier": "chatHistory", "name": "History", "marker": true, "enabled": true }
            ],
            "extensions": {
                "tavern_helper": {
                    "scripts": [{
                        "id": "hemini_panel",
                        "name": "Hemini 设置面板",
                        "enabled": false,
                        "content": "const PRESET_VER = '1.1.5';\nconst UPDATE_REPO = '360478712scy-gif/Hemini';\nconst UPDATE_BRANCH = 'main';\nfetch('manifest.json');"
                    }]
                }
            }
        }"#;
        let imported = mgr.import_preset_json(hemini_json, None).unwrap();
        assert_eq!(imported.version, "1.1.5");
        assert_eq!(
            imported.source_update_url.as_deref(),
            Some("https://raw.githubusercontent.com/360478712scy-gif/Hemini/main/manifest.json")
        );

        let resp = crate::runtime::theater::dispatch_theater_read_with_manager(
            &mgr,
            "theater_discover_update_sources",
            &json!({}),
        )
        .expect("dispatch handles theater_discover_update_sources")
        .expect("dispatch succeeds");
        let items = resp["items"].as_array().expect("items array");
        assert_eq!(items.len(), 1);
        assert_eq!(items[0]["assetKind"], json!("preset"));
        assert_eq!(items[0]["targetId"], json!(imported.id));
        assert_eq!(items[0]["targetName"], json!("Hemini-1.1.5"));
        assert_eq!(items[0]["currentVersion"], json!("1.1.5"));
        assert_eq!(items[0]["discoveryKind"], json!("direct"));
        assert_eq!(items[0]["sourceType"], json!("manifest_json"));
        assert_eq!(
            items[0]["sourceUrl"],
            json!("https://raw.githubusercontent.com/360478712scy-gif/Hemini/main/manifest.json")
        );
        assert_eq!(items[0]["alreadySubscribed"], json!(false));

        let _ = std::fs::remove_dir_all(&root);
    }
}
