//! Runtime Sidecar Runner, Branch-Isolated Persistence, and KV-Cache-Safe `@D2`
//! Injection for the Theater Universal Fallback Status Bar & Persistent World Engine.

use super::*;

#[allow(unused_imports)]
pub use crate::domain::stage::universal_state::{
    apply_universal_state_patch, apply_universal_state_patch_with_node,
    collect_concealed_detail_tokens, collect_unaware_commitment_tokens,
    format_commitments_readonly_summary, format_universal_state_d2_projection,
    format_universal_state_d2_projection_with_perspective, infer_universal_theme,
    offscreen_character_names, parse_universal_state_patch, present_non_player_actors,
    unaware_commitment_origin_node_ids, TheaterAwarenessLevel, TheaterCommitmentStatus,
    TheaterEpistemicView, TheaterEpistemicViewPatch, TheaterNarrativePerspectiveMode,
    TheaterUniversalCharacterPatch, TheaterUniversalCharacterState, TheaterUniversalCommitment,
    TheaterUniversalCommitmentPatch, TheaterUniversalEventPatch, TheaterUniversalEventRecord,
    TheaterUniversalLocationNode, TheaterUniversalLocationPatch, TheaterUniversalRelationship,
    TheaterUniversalRelationshipPatch, TheaterUniversalScenePatch, TheaterUniversalSceneState,
    TheaterUniversalStatePatch, TheaterUniversalStatusConfig, TheaterUniversalStatusUpdateMode,
    TheaterUniversalTheme, TheaterUniversalWorldState,
};

const MAX_UNIVERSAL_INCREMENTAL_FLOORS: usize = 12;
const MAX_UNIVERSAL_INCREMENTAL_CHARS: usize = 10_000;
const UNIVERSAL_STREAM_TIMEOUT_SECS: u64 = 75;
const PENDING_UNIVERSAL_REFRESH_CAP: usize = 16;
const MAX_UNIVERSAL_RECENT_EVENTS: usize = 16;
const MAX_MANUAL_UNIVERSAL_TRACKER_ENTRIES: usize = 2048;
const UNIVERSAL_NEUTRAL_FRAMING: &str = "以下为虚构交互小说的后台世界状态客观归档任务，仅输出符合 JSON 结构的增量状态补丁，严禁输出客套寒暄、解释文字或露骨内容。";

#[derive(Debug, Clone, Default)]
pub(crate) struct ManualUniversalEditRecord {
    pub(crate) field_revs: std::collections::HashMap<String, u64>,
}

static MANUAL_UNIVERSAL_REV_SEQ: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);
static MANUAL_UNIVERSAL_EDITS: std::sync::OnceLock<
    Mutex<std::collections::HashMap<(String, String), ManualUniversalEditRecord>>,
> = std::sync::OnceLock::new();

fn manual_universal_edits_map(
) -> &'static Mutex<std::collections::HashMap<(String, String), ManualUniversalEditRecord>> {
    MANUAL_UNIVERSAL_EDITS.get_or_init(|| Mutex::new(std::collections::HashMap::new()))
}

pub(crate) fn current_manual_universal_rev() -> u64 {
    MANUAL_UNIVERSAL_REV_SEQ.load(std::sync::atomic::Ordering::Acquire)
}

fn snapshot_manual_universal_record(
    session_id: &str,
    node_id: &str,
) -> Option<ManualUniversalEditRecord> {
    let map = manual_universal_edits_map()
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    map.get(&(session_id.to_string(), node_id.to_string()))
        .cloned()
}

fn fnv1a_update(hash: &mut u64, bytes: &[u8]) {
    for &b in bytes {
        *hash ^= b as u64;
        *hash = hash.wrapping_mul(0x0100_0000_01b3);
    }
    *hash ^= 0xff;
    *hash = hash.wrapping_mul(0x0100_0000_01b3);
}

/// Deterministic content fingerprint of a story node so background sidecars can detect
/// node deletion, in-place prose edits, or regeneration before persisting stale outputs.
pub(crate) fn story_node_content_fingerprint(
    session: &TheaterSession,
    node_id: &str,
) -> Option<u64> {
    if node_id == "__root__" {
        return session.story_nodes.is_empty().then_some(0);
    }
    let node = session.story_nodes.iter().find(|n| n.id == node_id)?;
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    fnv1a_update(&mut h, node.id.as_bytes());
    if let Some(pid) = node.parent_id.as_deref() {
        fnv1a_update(&mut h, pid.as_bytes());
    }
    if let Some(ui) = node.user_input.as_deref() {
        fnv1a_update(&mut h, ui.as_bytes());
    }
    fnv1a_update(&mut h, node.stage_turn.id.as_bytes());
    if let Some(raw) = node.stage_turn.raw_output.as_deref() {
        fnv1a_update(&mut h, raw.as_bytes());
    }
    fnv1a_update(&mut h, &(node.stage_turn.beats.len() as u64).to_le_bytes());
    for beat in &node.stage_turn.beats {
        fnv1a_update(&mut h, beat.speaker_id.as_bytes());
        fnv1a_update(&mut h, beat.display_text.as_bytes());
    }
    fnv1a_update(&mut h, node.created_at.as_bytes());
    Some(h)
}

fn non_empty_trimmed(opt: Option<&str>) -> Option<&str> {
    opt.map(str::trim).filter(|s| !s.is_empty())
}

fn normalize_location_kind_local(raw: &str) -> String {
    match raw.trim().to_ascii_lowercase().as_str() {
        "region" | "area" | "zone" | "world" | "city" | "district" => "region".into(),
        "building" | "house" | "manor" | "shop" | "inn" | "tower" | "sect" => "building".into(),
        "landmark" | "plaza" | "bridge" | "street" | "park" => "landmark".into(),
        _ => "room".into(),
    }
}

fn deterministic_slug_id_local(prefix: &str, seed: &str) -> String {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for b in seed.trim().to_ascii_lowercase().as_bytes() {
        hash ^= *b as u64;
        hash = hash.wrapping_mul(0x0100_0000_01b3);
    }
    let ascii: String = seed
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '_' || *c == '-')
        .take(20)
        .collect::<String>()
        .to_ascii_lowercase();
    if ascii.is_empty() {
        format!("{prefix}_{:08x}", hash & 0xffff_ffff)
    } else {
        format!("{prefix}_{ascii}_{:04x}", hash & 0xffff)
    }
}

fn contains_ci(list: &[String], item: &str) -> bool {
    let t = item.trim();
    !t.is_empty() && list.iter().any(|s| s.trim().eq_ignore_ascii_case(t))
}

fn push_unique_ci_local(vec: &mut Vec<String>, item: &str) -> bool {
    let trimmed = item.trim();
    if trimmed.is_empty() || contains_ci(vec, trimmed) {
        return false;
    }
    vec.push(trimmed.to_string());
    true
}

fn remove_ci_local(vec: &mut Vec<String>, item: &str) -> bool {
    let trimmed = item.trim();
    if trimmed.is_empty() {
        return false;
    }
    let before = vec.len();
    vec.retain(|existing| !existing.trim().eq_ignore_ascii_case(trimmed));
    vec.len() < before
}

fn canonical_rel_pair_key(src: &str, tgt: &str) -> String {
    let a = src.trim().to_ascii_lowercase();
    let b = tgt.trim().to_ascii_lowercase();
    if a <= b {
        format!("{a}::{b}")
    } else {
        format!("{b}::{a}")
    }
}

fn find_location_index_local(
    locations: &[TheaterUniversalLocationNode],
    id: Option<&str>,
    name: Option<&str>,
) -> Option<usize> {
    if let Some(lid) = non_empty_trimmed(id) {
        if let Some(idx) = locations
            .iter()
            .position(|l| l.id.eq_ignore_ascii_case(lid))
        {
            return Some(idx);
        }
    }
    if let Some(lname) = non_empty_trimmed(name) {
        if let Some(idx) = locations
            .iter()
            .position(|l| l.name.eq_ignore_ascii_case(lname))
        {
            return Some(idx);
        }
    }
    None
}

fn find_character_index_local(
    characters: &[TheaterUniversalCharacterState],
    id: Option<&str>,
    name: Option<&str>,
) -> Option<usize> {
    if let Some(cid) = non_empty_trimmed(id) {
        if let Some(idx) = characters
            .iter()
            .position(|c| c.id.eq_ignore_ascii_case(cid))
        {
            return Some(idx);
        }
    }
    if let Some(cname) = non_empty_trimmed(name) {
        if let Some(idx) = characters
            .iter()
            .position(|c| c.name.eq_ignore_ascii_case(cname))
        {
            return Some(idx);
        }
    }
    None
}

fn find_relationship_index_local(
    relationships: &[TheaterUniversalRelationship],
    id: Option<&str>,
    source_name: Option<&str>,
    target_name: Option<&str>,
) -> Option<usize> {
    if let Some(rid) = non_empty_trimmed(id) {
        if let Some(idx) = relationships
            .iter()
            .position(|r| r.id.eq_ignore_ascii_case(rid))
        {
            return Some(idx);
        }
    }
    if let (Some(src), Some(tgt)) = (
        non_empty_trimmed(source_name),
        non_empty_trimmed(target_name),
    ) {
        if let Some(idx) = relationships.iter().position(|r| {
            (r.source_name.eq_ignore_ascii_case(src) && r.target_name.eq_ignore_ascii_case(tgt))
                || (r.source_name.eq_ignore_ascii_case(tgt)
                    && r.target_name.eq_ignore_ascii_case(src))
        }) {
            return Some(idx);
        }
    }
    None
}

fn find_commitment_index_local(
    commitments: &[TheaterUniversalCommitment],
    id: Option<&str>,
    title: Option<&str>,
) -> Option<usize> {
    if let Some(cid) = non_empty_trimmed(id) {
        if let Some(idx) = commitments
            .iter()
            .position(|c| c.id.eq_ignore_ascii_case(cid))
        {
            return Some(idx);
        }
    }
    if let Some(ctitle) = non_empty_trimmed(title) {
        if let Some(idx) = commitments
            .iter()
            .position(|c| c.title.eq_ignore_ascii_case(ctitle))
        {
            return Some(idx);
        }
    }
    None
}

fn mark_manual_keys(
    rec: &mut ManualUniversalEditRecord,
    rev: u64,
    prefixes: &[String],
    suffix: &str,
) {
    for p in prefixes {
        if !p.is_empty() {
            rec.field_revs.insert(format!("{p}.{suffix}"), rev);
        }
    }
}

fn record_manual_universal_edit(
    session_id: &str,
    node_id: &str,
    prev: &TheaterUniversalWorldState,
    next: &TheaterUniversalWorldState,
) -> u64 {
    let rev = MANUAL_UNIVERSAL_REV_SEQ.fetch_add(1, std::sync::atomic::Ordering::AcqRel) + 1;
    let mut map = manual_universal_edits_map()
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    if map.len() >= MAX_MANUAL_UNIVERSAL_TRACKER_ENTRIES {
        map.clear();
    }
    let rec = map
        .entry((session_id.to_string(), node_id.to_string()))
        .or_default();

    // 1. Scene diffs
    if prev.scene.time_label.trim() != next.scene.time_label.trim() {
        rec.field_revs.insert("scene.time_label".into(), rev);
    }
    if prev.scene.weather_label.trim() != next.scene.weather_label.trim() {
        rec.field_revs.insert("scene.weather_label".into(), rev);
    }
    if prev.scene.atmosphere.trim() != next.scene.atmosphere.trim() {
        rec.field_revs.insert("scene.atmosphere".into(), rev);
    }
    if prev.scene.current_location_id.trim() != next.scene.current_location_id.trim() {
        rec.field_revs
            .insert("scene.current_location_id".into(), rev);
    }
    if prev.scene.current_location_name.trim() != next.scene.current_location_name.trim() {
        rec.field_revs
            .insert("scene.current_location_name".into(), rev);
    }
    for ev in &prev.scene.recent_events {
        let s = ev.summary.trim();
        if !s.is_empty()
            && !next
                .scene
                .recent_events
                .iter()
                .any(|e| e.summary.trim().eq_ignore_ascii_case(s))
        {
            rec.field_revs
                .insert(format!("scene.event:{}", s.to_ascii_lowercase()), rev);
        }
    }
    for ev in &next.scene.recent_events {
        let s = ev.summary.trim();
        if !s.is_empty()
            && !prev
                .scene
                .recent_events
                .iter()
                .any(|e| e.summary.trim().eq_ignore_ascii_case(s))
        {
            rec.field_revs
                .insert(format!("scene.event:{}", s.to_ascii_lowercase()), rev);
        }
    }

    // 2. Location diffs
    let loc_prefixes = |loc: &TheaterUniversalLocationNode| -> Vec<String> {
        let mut out = Vec::new();
        if !loc.id.trim().is_empty() {
            out.push(format!("loc:{}", loc.id.trim().to_ascii_lowercase()));
        }
        if !loc.name.trim().is_empty() {
            let k = format!("loc:{}", loc.name.trim().to_ascii_lowercase());
            if !out.contains(&k) {
                out.push(k);
            }
        }
        out
    };
    for old_loc in &prev.locations {
        let prefixes = loc_prefixes(old_loc);
        let Some(idx) = find_location_index_local(
            &next.locations,
            non_empty_trimmed(Some(old_loc.id.as_str())),
            non_empty_trimmed(Some(old_loc.name.as_str())),
        ) else {
            mark_manual_keys(rec, rev, &prefixes, "deleted");
            continue;
        };
        let new_loc = &next.locations[idx];
        let mut all_prefixes = prefixes;
        for p in loc_prefixes(new_loc) {
            if !all_prefixes.contains(&p) {
                all_prefixes.push(p);
            }
        }
        if old_loc.name.trim() != new_loc.name.trim() {
            mark_manual_keys(rec, rev, &all_prefixes, "name");
        }
        if old_loc.parent_id != new_loc.parent_id {
            mark_manual_keys(rec, rev, &all_prefixes, "parent_id");
        }
        if old_loc.kind != new_loc.kind {
            mark_manual_keys(rec, rev, &all_prefixes, "kind");
        }
        if old_loc.persistent_desc.trim() != new_loc.persistent_desc.trim() {
            mark_manual_keys(rec, rev, &all_prefixes, "persistent_desc");
        }
        if old_loc.visited != new_loc.visited {
            mark_manual_keys(rec, rev, &all_prefixes, "visited");
        }
        for d in &old_loc.persistent_details {
            if !contains_ci(&new_loc.persistent_details, d) {
                mark_manual_keys(
                    rec,
                    rev,
                    &all_prefixes,
                    &format!("detail:{}", d.trim().to_ascii_lowercase()),
                );
            }
        }
        for d in &new_loc.persistent_details {
            if !contains_ci(&old_loc.persistent_details, d) {
                mark_manual_keys(
                    rec,
                    rev,
                    &all_prefixes,
                    &format!("detail:{}", d.trim().to_ascii_lowercase()),
                );
            }
        }
        for c in &old_loc.connected_to {
            if !contains_ci(&new_loc.connected_to, c) {
                mark_manual_keys(
                    rec,
                    rev,
                    &all_prefixes,
                    &format!("conn:{}", c.trim().to_ascii_lowercase()),
                );
            }
        }
        for c in &new_loc.connected_to {
            if !contains_ci(&old_loc.connected_to, c) {
                mark_manual_keys(
                    rec,
                    rev,
                    &all_prefixes,
                    &format!("conn:{}", c.trim().to_ascii_lowercase()),
                );
            }
        }
    }
    for new_loc in &next.locations {
        if find_location_index_local(
            &prev.locations,
            non_empty_trimmed(Some(new_loc.id.as_str())),
            non_empty_trimmed(Some(new_loc.name.as_str())),
        )
        .is_none()
        {
            let prefixes = loc_prefixes(new_loc);
            mark_manual_keys(rec, rev, &prefixes, "name");
            if new_loc.parent_id.is_some() {
                mark_manual_keys(rec, rev, &prefixes, "parent_id");
            }
            mark_manual_keys(rec, rev, &prefixes, "kind");
            if !new_loc.persistent_desc.trim().is_empty() {
                mark_manual_keys(rec, rev, &prefixes, "persistent_desc");
            }
            mark_manual_keys(rec, rev, &prefixes, "visited");
            for d in &new_loc.persistent_details {
                mark_manual_keys(
                    rec,
                    rev,
                    &prefixes,
                    &format!("detail:{}", d.trim().to_ascii_lowercase()),
                );
            }
        }
    }

    // 3. Character diffs
    let char_prefixes = |ch: &TheaterUniversalCharacterState| -> Vec<String> {
        let mut out = Vec::new();
        if !ch.id.trim().is_empty() {
            out.push(format!("char:{}", ch.id.trim().to_ascii_lowercase()));
        }
        if !ch.name.trim().is_empty() {
            let k = format!("char:{}", ch.name.trim().to_ascii_lowercase());
            if !out.contains(&k) {
                out.push(k);
            }
        }
        out
    };
    for old_ch in &prev.characters {
        let prefixes = char_prefixes(old_ch);
        let Some(idx) = find_character_index_local(
            &next.characters,
            non_empty_trimmed(Some(old_ch.id.as_str())),
            non_empty_trimmed(Some(old_ch.name.as_str())),
        ) else {
            mark_manual_keys(rec, rev, &prefixes, "deleted");
            continue;
        };
        let new_ch = &next.characters[idx];
        let mut all_prefixes = prefixes;
        for p in char_prefixes(new_ch) {
            if !all_prefixes.contains(&p) {
                all_prefixes.push(p);
            }
        }
        if old_ch.name.trim() != new_ch.name.trim() {
            mark_manual_keys(rec, rev, &all_prefixes, "name");
        }
        if old_ch.present != new_ch.present {
            mark_manual_keys(rec, rev, &all_prefixes, "present");
        }
        if old_ch.location_id.trim() != new_ch.location_id.trim() {
            mark_manual_keys(rec, rev, &all_prefixes, "location_id");
        }
        if old_ch.location_name.trim() != new_ch.location_name.trim() {
            mark_manual_keys(rec, rev, &all_prefixes, "location_name");
        }
        if old_ch.mood.trim() != new_ch.mood.trim() {
            mark_manual_keys(rec, rev, &all_prefixes, "mood");
        }
        if old_ch.outfit_outer.trim() != new_ch.outfit_outer.trim() {
            mark_manual_keys(rec, rev, &all_prefixes, "outfit_outer");
        }
        if old_ch.outfit_inner.trim() != new_ch.outfit_inner.trim() {
            mark_manual_keys(rec, rev, &all_prefixes, "outfit_inner");
        }
        if old_ch.outfit_accessories.trim() != new_ch.outfit_accessories.trim() {
            mark_manual_keys(rec, rev, &all_prefixes, "outfit_accessories");
        }
        if old_ch.outfit_condition.trim() != new_ch.outfit_condition.trim() {
            mark_manual_keys(rec, rev, &all_prefixes, "outfit_condition");
        }
        if old_ch.body_posture.trim() != new_ch.body_posture.trim() {
            mark_manual_keys(rec, rev, &all_prefixes, "body_posture");
        }
        if old_ch.body_condition.trim() != new_ch.body_condition.trim() {
            mark_manual_keys(rec, rev, &all_prefixes, "body_condition");
        }
        for item in &old_ch.inventory {
            if !contains_ci(&new_ch.inventory, item) {
                mark_manual_keys(
                    rec,
                    rev,
                    &all_prefixes,
                    &format!("inv:{}", item.trim().to_ascii_lowercase()),
                );
            }
        }
        for item in &new_ch.inventory {
            if !contains_ci(&old_ch.inventory, item) {
                mark_manual_keys(
                    rec,
                    rev,
                    &all_prefixes,
                    &format!("inv:{}", item.trim().to_ascii_lowercase()),
                );
            }
        }
        for (k, v) in &old_ch.theme_stats {
            if new_ch.theme_stats.get(k) != Some(v) {
                mark_manual_keys(rec, rev, &all_prefixes, &format!("stat:{k}"));
            }
        }
        for (k, v) in &new_ch.theme_stats {
            if old_ch.theme_stats.get(k) != Some(v) {
                mark_manual_keys(rec, rev, &all_prefixes, &format!("stat:{k}"));
            }
        }
    }
    for new_ch in &next.characters {
        if find_character_index_local(
            &prev.characters,
            non_empty_trimmed(Some(new_ch.id.as_str())),
            non_empty_trimmed(Some(new_ch.name.as_str())),
        )
        .is_none()
        {
            let prefixes = char_prefixes(new_ch);
            mark_manual_keys(rec, rev, &prefixes, "name");
            mark_manual_keys(rec, rev, &prefixes, "present");
            for (k, _) in &new_ch.theme_stats {
                mark_manual_keys(rec, rev, &prefixes, &format!("stat:{k}"));
            }
            for item in &new_ch.inventory {
                mark_manual_keys(
                    rec,
                    rev,
                    &prefixes,
                    &format!("inv:{}", item.trim().to_ascii_lowercase()),
                );
            }
        }
    }

    // 4. Relationship diffs
    let rel_prefixes = |rel: &TheaterUniversalRelationship| -> Vec<String> {
        let mut out = Vec::new();
        if !rel.id.trim().is_empty() {
            out.push(format!("rel:{}", rel.id.trim().to_ascii_lowercase()));
        }
        if !rel.source_name.trim().is_empty() && !rel.target_name.trim().is_empty() {
            let k = format!(
                "rel:{}",
                canonical_rel_pair_key(&rel.source_name, &rel.target_name)
            );
            if !out.contains(&k) {
                out.push(k);
            }
        }
        out
    };
    for old_rel in &prev.relationships {
        let prefixes = rel_prefixes(old_rel);
        let Some(idx) = find_relationship_index_local(
            &next.relationships,
            non_empty_trimmed(Some(old_rel.id.as_str())),
            non_empty_trimmed(Some(old_rel.source_name.as_str())),
            non_empty_trimmed(Some(old_rel.target_name.as_str())),
        ) else {
            mark_manual_keys(rec, rev, &prefixes, "deleted");
            continue;
        };
        let new_rel = &next.relationships[idx];
        let mut all_prefixes = prefixes;
        for p in rel_prefixes(new_rel) {
            if !all_prefixes.contains(&p) {
                all_prefixes.push(p);
            }
        }
        if old_rel.role_label.trim() != new_rel.role_label.trim() {
            mark_manual_keys(rec, rev, &all_prefixes, "role_label");
        }
        if old_rel.address_term.trim() != new_rel.address_term.trim() {
            mark_manual_keys(rec, rev, &all_prefixes, "address_term");
        }
        if old_rel.affinity != new_rel.affinity {
            mark_manual_keys(rec, rev, &all_prefixes, "affinity");
        }
        if old_rel.trust != new_rel.trust {
            mark_manual_keys(rec, rev, &all_prefixes, "trust");
        }
        if old_rel.tension != new_rel.tension {
            mark_manual_keys(rec, rev, &all_prefixes, "tension");
        }
        if old_rel.summary.trim() != new_rel.summary.trim() {
            mark_manual_keys(rec, rev, &all_prefixes, "summary");
        }
        for p in &old_rel.promises {
            if !contains_ci(&new_rel.promises, p) {
                mark_manual_keys(
                    rec,
                    rev,
                    &all_prefixes,
                    &format!("promise:{}", p.trim().to_ascii_lowercase()),
                );
            }
        }
        for p in &new_rel.promises {
            if !contains_ci(&old_rel.promises, p) {
                mark_manual_keys(
                    rec,
                    rev,
                    &all_prefixes,
                    &format!("promise:{}", p.trim().to_ascii_lowercase()),
                );
            }
        }
    }
    for new_rel in &next.relationships {
        if find_relationship_index_local(
            &prev.relationships,
            non_empty_trimmed(Some(new_rel.id.as_str())),
            non_empty_trimmed(Some(new_rel.source_name.as_str())),
            non_empty_trimmed(Some(new_rel.target_name.as_str())),
        )
        .is_none()
        {
            let prefixes = rel_prefixes(new_rel);
            if new_rel.affinity.is_some() {
                mark_manual_keys(rec, rev, &prefixes, "affinity");
            }
            if new_rel.trust.is_some() {
                mark_manual_keys(rec, rev, &prefixes, "trust");
            }
            if new_rel.tension.is_some() {
                mark_manual_keys(rec, rev, &prefixes, "tension");
            }
            for p in &new_rel.promises {
                mark_manual_keys(
                    rec,
                    rev,
                    &prefixes,
                    &format!("promise:{}", p.trim().to_ascii_lowercase()),
                );
            }
        }
    }

    // 5. Commitment & epistemic view diffs
    let cmt_prefixes = |cmt: &TheaterUniversalCommitment| -> Vec<String> {
        let mut out = Vec::new();
        if !cmt.id.trim().is_empty() {
            out.push(format!("cmt:{}", cmt.id.trim().to_ascii_lowercase()));
        }
        if !cmt.title.trim().is_empty() {
            let k = format!("cmt:{}", cmt.title.trim().to_ascii_lowercase());
            if !out.contains(&k) {
                out.push(k);
            }
        }
        out
    };
    for old_cmt in &prev.commitments {
        let prefixes = cmt_prefixes(old_cmt);
        let Some(idx) = find_commitment_index_local(
            &next.commitments,
            non_empty_trimmed(Some(old_cmt.id.as_str())),
            non_empty_trimmed(Some(old_cmt.title.as_str())),
        ) else {
            mark_manual_keys(rec, rev, &prefixes, "deleted");
            continue;
        };
        let new_cmt = &next.commitments[idx];
        let mut all_prefixes = prefixes;
        for p in cmt_prefixes(new_cmt) {
            if !all_prefixes.contains(&p) {
                all_prefixes.push(p);
            }
        }
        if old_cmt.title.trim() != new_cmt.title.trim() {
            mark_manual_keys(rec, rev, &all_prefixes, "title");
        }
        if old_cmt.detail.trim() != new_cmt.detail.trim() {
            mark_manual_keys(rec, rev, &all_prefixes, "detail");
        }
        if old_cmt.deadline.trim() != new_cmt.deadline.trim() {
            mark_manual_keys(rec, rev, &all_prefixes, "deadline");
        }
        if old_cmt.status != new_cmt.status {
            mark_manual_keys(rec, rev, &all_prefixes, "status");
        }
        if old_cmt.status_note.trim() != new_cmt.status_note.trim() {
            mark_manual_keys(rec, rev, &all_prefixes, "status_note");
        }
        for old_ep in &old_cmt.epistemic {
            let actor_k = format!("epi:{}", old_ep.actor.trim().to_ascii_lowercase());
            let matched = new_cmt
                .epistemic
                .iter()
                .find(|e| e.actor.trim().eq_ignore_ascii_case(old_ep.actor.trim()));
            let changed = match matched {
                None => true,
                Some(new_ep) => {
                    old_ep.level != new_ep.level
                        || old_ep.source.trim() != new_ep.source.trim()
                        || old_ep.known_detail.trim() != new_ep.known_detail.trim()
                        || old_ep.blind_spot.trim() != new_ep.blind_spot.trim()
                }
            };
            if changed {
                mark_manual_keys(rec, rev, &all_prefixes, &actor_k);
            }
        }
        for new_ep in &new_cmt.epistemic {
            let exists = old_cmt
                .epistemic
                .iter()
                .any(|e| e.actor.trim().eq_ignore_ascii_case(new_ep.actor.trim()));
            if !exists {
                let actor_k = format!("epi:{}", new_ep.actor.trim().to_ascii_lowercase());
                mark_manual_keys(rec, rev, &all_prefixes, &actor_k);
            }
        }
    }
    for new_cmt in &next.commitments {
        if find_commitment_index_local(
            &prev.commitments,
            non_empty_trimmed(Some(new_cmt.id.as_str())),
            non_empty_trimmed(Some(new_cmt.title.as_str())),
        )
        .is_none()
        {
            let prefixes = cmt_prefixes(new_cmt);
            mark_manual_keys(rec, rev, &prefixes, "status");
            if !new_cmt.deadline.trim().is_empty() {
                mark_manual_keys(rec, rev, &prefixes, "deadline");
            }
            if !new_cmt.detail.trim().is_empty() {
                mark_manual_keys(rec, rev, &prefixes, "detail");
            }
            for new_ep in &new_cmt.epistemic {
                mark_manual_keys(
                    rec,
                    rev,
                    &prefixes,
                    &format!("epi:{}", new_ep.actor.trim().to_ascii_lowercase()),
                );
            }
        }
    }

    rev
}

fn any_manual_touched(
    manual_guard: Option<(&ManualUniversalEditRecord, u64)>,
    keys: &[String],
) -> bool {
    let Some((rec, base_rev)) = manual_guard else {
        return false;
    };
    keys.iter()
        .any(|k| rec.field_revs.get(k).copied().unwrap_or(0) > base_rev)
}

fn overwrite_str_if_untouched(
    current_slot: &mut String,
    base_val: &str,
    incoming: Option<&str>,
    manual_guard: Option<(&ManualUniversalEditRecord, u64)>,
    keys: &[String],
) -> bool {
    let Some(val) = non_empty_trimmed(incoming) else {
        return false;
    };
    if current_slot.trim() == val {
        return false;
    }
    if any_manual_touched(manual_guard, keys) {
        return false;
    }
    if current_slot.trim() != base_val.trim() {
        return false;
    }
    *current_slot = val.to_string();
    true
}

fn overwrite_opt_i32_if_untouched(
    current_slot: &mut Option<i32>,
    base_val: Option<i32>,
    incoming: Option<i32>,
    manual_guard: Option<(&ManualUniversalEditRecord, u64)>,
    keys: &[String],
) -> bool {
    let Some(v) = incoming else {
        return false;
    };
    if *current_slot == Some(v) {
        return false;
    }
    if any_manual_touched(manual_guard, keys) {
        return false;
    }
    if *current_slot != base_val {
        return false;
    }
    *current_slot = Some(v);
    true
}

fn overwrite_bool_if_untouched(
    current_slot: &mut bool,
    base_val: bool,
    incoming: Option<bool>,
    manual_guard: Option<(&ManualUniversalEditRecord, u64)>,
    keys: &[String],
) -> bool {
    let Some(v) = incoming else {
        return false;
    };
    if *current_slot == v {
        return false;
    }
    if any_manual_touched(manual_guard, keys) {
        return false;
    }
    if *current_slot != base_val {
        return false;
    }
    *current_slot = v;
    true
}

fn build_prefixed_keys(prefixes: &[String], suffix: &str) -> Vec<String> {
    prefixes
        .iter()
        .filter(|p| !p.is_empty())
        .map(|p| format!("{p}.{suffix}"))
        .collect()
}

/// 3-way conflict-safe merge of a background sidecar `TheaterUniversalStatePatch` against a
/// `base` snapshot captured at request launch time (plus optional per-field manual-edit guard):
/// - Scalar fields update ONLY when `current` still equals `base` and was not manually edited.
/// - Entities, promises, inventory items, location details, and events that existed in `base`
///   and were removed in `current` are NEVER resurrected by a stale sidecar patch.
/// - Unconflicted additions and untouched fields still merge cleanly.
#[allow(dead_code)]
pub(crate) fn apply_universal_state_patch_with_base(
    state: &mut TheaterUniversalWorldState,
    base: &TheaterUniversalWorldState,
    patch: &TheaterUniversalStatePatch,
    now_ts: u64,
    manual_guard: Option<(&ManualUniversalEditRecord, u64)>,
) -> usize {
    apply_universal_state_patch_with_base_and_node(state, base, patch, now_ts, manual_guard, None)
}

pub(crate) fn apply_universal_state_patch_with_base_and_node(
    state: &mut TheaterUniversalWorldState,
    base: &TheaterUniversalWorldState,
    patch: &TheaterUniversalStatePatch,
    now_ts: u64,
    manual_guard: Option<(&ManualUniversalEditRecord, u64)>,
    source_node_id: Option<&str>,
) -> usize {
    let source_node = non_empty_trimmed(source_node_id).map(ToOwned::to_owned);
    let mut changes = 0usize;

    // 1. Locations
    let mut pending_connections: Vec<(String, Vec<String>)> = Vec::new();
    for loc_patch in &patch.locations {
        let patch_id = non_empty_trimmed(loc_patch.id.as_deref());
        let patch_name = non_empty_trimmed(loc_patch.name.as_deref());
        if patch_id.is_none() && patch_name.is_none() {
            continue;
        }
        let base_idx = find_location_index_local(&base.locations, patch_id, patch_name);
        let curr_idx = find_location_index_local(&state.locations, patch_id, patch_name);

        let mut candidate_prefixes = Vec::new();
        if let Some(id) = patch_id {
            candidate_prefixes.push(format!("loc:{}", id.to_ascii_lowercase()));
        }
        if let Some(name) = patch_name {
            let k = format!("loc:{}", name.to_ascii_lowercase());
            if !candidate_prefixes.contains(&k) {
                candidate_prefixes.push(k);
            }
        }
        if let Some(bi) = base_idx {
            let b = &base.locations[bi];
            for raw in [&b.id, &b.name] {
                if !raw.trim().is_empty() {
                    let k = format!("loc:{}", raw.trim().to_ascii_lowercase());
                    if !candidate_prefixes.contains(&k) {
                        candidate_prefixes.push(k);
                    }
                }
            }
        }

        // Deleted-entity protection: existed in base (or manually deleted) and absent in current -> never resurrect.
        if curr_idx.is_none()
            && (base_idx.is_some()
                || any_manual_touched(
                    manual_guard,
                    &build_prefixed_keys(&candidate_prefixes, "deleted"),
                ))
        {
            continue;
        }

        let (idx, newly_created) = if let Some(existing_idx) = curr_idx {
            (existing_idx, false)
        } else {
            let new_name = patch_name
                .or(patch_id)
                .unwrap_or("未命名地点")
                .to_string();
            let new_id = patch_id
                .map(ToOwned::to_owned)
                .unwrap_or_else(|| deterministic_slug_id_local("loc", &new_name));
            let visited = loc_patch.visited.unwrap_or(true);
            state.locations.push(TheaterUniversalLocationNode {
                id: new_id,
                name: new_name,
                parent_id: None,
                kind: loc_patch
                    .kind
                    .as_deref()
                    .map(normalize_location_kind_local)
                    .unwrap_or_else(|| "room".into()),
                connected_to: Vec::new(),
                persistent_desc: String::new(),
                persistent_details: Vec::new(),
                visited,
                last_visited_at: if visited { Some(now_ts) } else { None },
            });
            changes += 1;
            (state.locations.len() - 1, true)
        };

        let base_loc = base_idx.map(|i| &base.locations[i]).or_else(|| {
            let cur = &state.locations[idx];
            find_location_index_local(
                &base.locations,
                non_empty_trimmed(Some(cur.id.as_str())),
                non_empty_trimmed(Some(cur.name.as_str())),
            )
            .map(|i| &base.locations[i])
        });

        let node_id = state.locations[idx].id.clone();
        let node_name = state.locations[idx].name.clone();
        for raw in [&node_id, &node_name] {
            if !raw.trim().is_empty() {
                let k = format!("loc:{}", raw.trim().to_ascii_lowercase());
                if !candidate_prefixes.contains(&k) {
                    candidate_prefixes.push(k);
                }
            }
        }

        {
            let node = &mut state.locations[idx];
            let base_name = base_loc.map(|b| b.name.as_str()).unwrap_or("");
            if !newly_created
                && overwrite_str_if_untouched(
                    &mut node.name,
                    base_name,
                    patch_name,
                    manual_guard,
                    &build_prefixed_keys(&candidate_prefixes, "name"),
                )
            {
                changes += 1;
            }
            if let Some(pid) = non_empty_trimmed(loc_patch.parent_id.as_deref()) {
                let base_parent = base_loc.and_then(|b| b.parent_id.as_deref());
                let untouched = node.parent_id.as_deref() == base_parent
                    && !any_manual_touched(
                        manual_guard,
                        &build_prefixed_keys(&candidate_prefixes, "parent_id"),
                    );
                if untouched
                    && !pid.eq_ignore_ascii_case(&node.id)
                    && node.parent_id.as_deref() != Some(pid)
                {
                    node.parent_id = Some(pid.to_string());
                    changes += 1;
                }
            }
            if !newly_created {
                if let Some(raw_kind) = non_empty_trimmed(loc_patch.kind.as_deref()) {
                    let norm = normalize_location_kind_local(raw_kind);
                    let base_kind = base_loc.map(|b| b.kind.as_str()).unwrap_or("room");
                    if node.kind == base_kind
                        && node.kind != norm
                        && !any_manual_touched(
                            manual_guard,
                            &build_prefixed_keys(&candidate_prefixes, "kind"),
                        )
                    {
                        node.kind = norm;
                        changes += 1;
                    }
                }
            }
            let base_desc = base_loc.map(|b| b.persistent_desc.as_str()).unwrap_or("");
            if overwrite_str_if_untouched(
                &mut node.persistent_desc,
                base_desc,
                loc_patch.persistent_desc.as_deref(),
                manual_guard,
                &build_prefixed_keys(&candidate_prefixes, "persistent_desc"),
            ) {
                changes += 1;
            }
            for detail in &loc_patch.append_details {
                let d_trim = detail.trim();
                if d_trim.is_empty() {
                    continue;
                }
                let in_base = base_loc
                    .map(|b| contains_ci(&b.persistent_details, d_trim))
                    .unwrap_or(false);
                let in_curr = contains_ci(&node.persistent_details, d_trim);
                if in_base && !in_curr {
                    continue;
                }
                if any_manual_touched(
                    manual_guard,
                    &build_prefixed_keys(
                        &candidate_prefixes,
                        &format!("detail:{}", d_trim.to_ascii_lowercase()),
                    ),
                ) {
                    continue;
                }
                if push_unique_ci_local(&mut node.persistent_details, d_trim) {
                    changes += 1;
                }
            }
            for detail in &loc_patch.remove_details {
                let d_trim = detail.trim();
                if d_trim.is_empty() {
                    continue;
                }
                let in_base = base_loc
                    .map(|b| contains_ci(&b.persistent_details, d_trim))
                    .unwrap_or(false);
                if !in_base {
                    // Detail was freshly added by user or newer turn -> do not delete with stale patch.
                    continue;
                }
                if any_manual_touched(
                    manual_guard,
                    &build_prefixed_keys(
                        &candidate_prefixes,
                        &format!("detail:{}", d_trim.to_ascii_lowercase()),
                    ),
                ) {
                    continue;
                }
                if remove_ci_local(&mut node.persistent_details, d_trim) {
                    changes += 1;
                }
            }
            if !newly_created {
                if let Some(base_l) = base_loc {
                    if overwrite_bool_if_untouched(
                        &mut node.visited,
                        base_l.visited,
                        loc_patch.visited,
                        manual_guard,
                        &build_prefixed_keys(&candidate_prefixes, "visited"),
                    ) {
                        changes += 1;
                        if node.visited {
                            node.last_visited_at = Some(now_ts);
                        }
                    }
                }
            }
        }
        if !loc_patch.connect_to.is_empty() {
            pending_connections.push((node_id, loc_patch.connect_to.clone()));
        }
    }

    // Resolve `parent_id` if it referred to a parent location's `name`.
    let loc_id_name_pairs: Vec<(String, String)> = state
        .locations
        .iter()
        .map(|l| (l.id.clone(), l.name.clone()))
        .collect();
    for node in &mut state.locations {
        if let Some(ref pid) = node.parent_id {
            let matches_id = loc_id_name_pairs
                .iter()
                .any(|(id, _)| id.eq_ignore_ascii_case(pid));
            if !matches_id {
                if let Some((resolved_id, _)) = loc_id_name_pairs
                    .iter()
                    .find(|(_, name)| name.eq_ignore_ascii_case(pid))
                {
                    if !resolved_id.eq_ignore_ascii_case(&node.id) {
                        node.parent_id = Some(resolved_id.clone());
                    }
                }
            }
        }
    }

    // Apply bidirectional connections without resurrecting deleted locations or severed links.
    for (src_id, targets) in pending_connections {
        let base_src = find_location_index_local(&base.locations, Some(&src_id), None)
            .map(|i| &base.locations[i]);
        for raw_target in targets {
            let target_trim = raw_target.trim();
            if target_trim.is_empty() {
                continue;
            }
            let target_idx = find_location_index_local(
                &state.locations,
                Some(target_trim),
                Some(target_trim),
            );
            let target_in_base = find_location_index_local(
                &base.locations,
                Some(target_trim),
                Some(target_trim),
            );
            if target_idx.is_none() && target_in_base.is_some() {
                // Target location existed in base and was deleted in current.
                continue;
            }
            let canonical_target_id = target_idx
                .map(|i| state.locations[i].id.clone())
                .unwrap_or_else(|| target_trim.to_string());
            if canonical_target_id.eq_ignore_ascii_case(&src_id) {
                continue;
            }
            if let Some(src_idx) = find_location_index_local(&state.locations, Some(&src_id), None)
            {
                let link_was_in_base = base_src
                    .map(|b| contains_ci(&b.connected_to, &canonical_target_id))
                    .unwrap_or(false);
                let link_in_curr =
                    contains_ci(&state.locations[src_idx].connected_to, &canonical_target_id);
                let src_prefixes = vec![format!("loc:{}", src_id.to_ascii_lowercase())];
                let manually_touched = any_manual_touched(
                    manual_guard,
                    &build_prefixed_keys(
                        &src_prefixes,
                        &format!("conn:{}", canonical_target_id.to_ascii_lowercase()),
                    ),
                );
                if !(link_was_in_base && !link_in_curr) && !manually_touched {
                    if push_unique_ci_local(
                        &mut state.locations[src_idx].connected_to,
                        &canonical_target_id,
                    ) {
                        changes += 1;
                    }
                }
            }
            if let Some(t_idx) = target_idx {
                let base_tgt = target_in_base.map(|i| &base.locations[i]);
                let rev_was_in_base = base_tgt
                    .map(|b| contains_ci(&b.connected_to, &src_id))
                    .unwrap_or(false);
                let rev_in_curr = contains_ci(&state.locations[t_idx].connected_to, &src_id);
                let tgt_prefixes = vec![format!(
                    "loc:{}",
                    state.locations[t_idx].id.to_ascii_lowercase()
                )];
                let manually_touched = any_manual_touched(
                    manual_guard,
                    &build_prefixed_keys(
                        &tgt_prefixes,
                        &format!("conn:{}", src_id.to_ascii_lowercase()),
                    ),
                );
                if !(rev_was_in_base && !rev_in_curr) && !manually_touched {
                    if push_unique_ci_local(&mut state.locations[t_idx].connected_to, &src_id) {
                        changes += 1;
                    }
                }
            }
        }
    }

    // 2. Scene state & safe location reconciliation
    let mut events_to_add: Vec<TheaterUniversalEventPatch> = Vec::new();
    let mut scene_loc_updated = false;
    let mut patch_loc_id: Option<String> = None;
    let mut patch_loc_name: Option<String> = None;
    if let Some(scene_patch) = &patch.scene {
        if overwrite_str_if_untouched(
            &mut state.scene.time_label,
            &base.scene.time_label,
            scene_patch.time_label.as_deref(),
            manual_guard,
            &["scene.time_label".to_string()],
        ) {
            changes += 1;
        }
        if overwrite_str_if_untouched(
            &mut state.scene.weather_label,
            &base.scene.weather_label,
            scene_patch.weather_label.as_deref(),
            manual_guard,
            &["scene.weather_label".to_string()],
        ) {
            changes += 1;
        }
        if overwrite_str_if_untouched(
            &mut state.scene.atmosphere,
            &base.scene.atmosphere,
            scene_patch.atmosphere.as_deref(),
            manual_guard,
            &["scene.atmosphere".to_string()],
        ) {
            changes += 1;
        }

        let scene_loc_untouched = state.scene.current_location_id.trim()
            == base.scene.current_location_id.trim()
            && state.scene.current_location_name.trim() == base.scene.current_location_name.trim()
            && !any_manual_touched(
                manual_guard,
                &[
                    "scene.current_location_id".to_string(),
                    "scene.current_location_name".to_string(),
                ],
            );

        if scene_loc_untouched {
            patch_loc_id = non_empty_trimmed(scene_patch.current_location_id.as_deref())
                .map(ToOwned::to_owned);
            patch_loc_name = non_empty_trimmed(scene_patch.current_location_name.as_deref())
                .map(ToOwned::to_owned);
            // Do not move scene into a location that existed in base and was explicitly deleted.
            let target_deleted = (patch_loc_id.is_some() || patch_loc_name.is_some())
                && find_location_index_local(
                    &state.locations,
                    patch_loc_id.as_deref(),
                    patch_loc_name.as_deref(),
                )
                .is_none()
                && find_location_index_local(
                    &base.locations,
                    patch_loc_id.as_deref(),
                    patch_loc_name.as_deref(),
                )
                .is_some();
            if !target_deleted {
                if let Some(ref pid) = patch_loc_id {
                    if state.scene.current_location_id != *pid {
                        state.scene.current_location_id = pid.clone();
                        changes += 1;
                        scene_loc_updated = true;
                    }
                }
                if let Some(ref pname) = patch_loc_name {
                    if state.scene.current_location_name != *pname {
                        state.scene.current_location_name = pname.clone();
                        changes += 1;
                        scene_loc_updated = true;
                    }
                }
            }
        }

        events_to_add.extend(scene_patch.add_events.iter().cloned());
    }
    events_to_add.extend(patch.add_events.iter().cloned());

    if scene_loc_updated {
        let (lookup_id, lookup_name) = match (patch_loc_id.as_deref(), patch_loc_name.as_deref()) {
            (None, Some(new_name)) => (None, Some(new_name.to_string())),
            (Some(new_id), None) => (Some(new_id.to_string()), None),
            (Some(new_id), Some(new_name)) => {
                (Some(new_id.to_string()), Some(new_name.to_string()))
            }
            (None, None) => (None, None),
        };
        if lookup_id.is_some() || lookup_name.is_some() {
            if let Some(existing_idx) = find_location_index_local(
                &state.locations,
                lookup_id.as_deref(),
                lookup_name.as_deref(),
            ) {
                let loc = &mut state.locations[existing_idx];
                loc.visited = true;
                loc.last_visited_at = Some(now_ts);
                state.scene.current_location_id = loc.id.clone();
                if patch_loc_name.is_none() || state.scene.current_location_name.trim().is_empty() {
                    state.scene.current_location_name = loc.name.clone();
                }
            } else {
                let stub_name = lookup_name
                    .clone()
                    .or_else(|| lookup_id.clone())
                    .unwrap_or_else(|| "当前地点".into());
                let stub_id = lookup_id
                    .clone()
                    .unwrap_or_else(|| deterministic_slug_id_local("loc", &stub_name));
                state.scene.current_location_id = stub_id.clone();
                state.scene.current_location_name = stub_name.clone();
                state.locations.push(TheaterUniversalLocationNode {
                    id: stub_id,
                    name: stub_name,
                    parent_id: None,
                    kind: "room".into(),
                    connected_to: Vec::new(),
                    persistent_desc: String::new(),
                    persistent_details: Vec::new(),
                    visited: true,
                    last_visited_at: Some(now_ts),
                });
                changes += 1;
            }
        }
    }

    // 3. Characters
    for ch_patch in &patch.characters {
        let patch_id = non_empty_trimmed(ch_patch.id.as_deref());
        let patch_name = non_empty_trimmed(ch_patch.name.as_deref());
        if patch_id.is_none() && patch_name.is_none() {
            continue;
        }
        let base_idx = find_character_index_local(&base.characters, patch_id, patch_name);
        let curr_idx = find_character_index_local(&state.characters, patch_id, patch_name);

        let mut candidate_prefixes = Vec::new();
        if let Some(id) = patch_id {
            candidate_prefixes.push(format!("char:{}", id.to_ascii_lowercase()));
        }
        if let Some(name) = patch_name {
            let k = format!("char:{}", name.to_ascii_lowercase());
            if !candidate_prefixes.contains(&k) {
                candidate_prefixes.push(k);
            }
        }
        if let Some(bi) = base_idx {
            let b = &base.characters[bi];
            for raw in [&b.id, &b.name] {
                if !raw.trim().is_empty() {
                    let k = format!("char:{}", raw.trim().to_ascii_lowercase());
                    if !candidate_prefixes.contains(&k) {
                        candidate_prefixes.push(k);
                    }
                }
            }
        }

        if curr_idx.is_none()
            && (base_idx.is_some()
                || any_manual_touched(
                    manual_guard,
                    &build_prefixed_keys(&candidate_prefixes, "deleted"),
                ))
        {
            continue;
        }

        let (idx, newly_created) = if let Some(existing_idx) = curr_idx {
            (existing_idx, false)
        } else {
            let new_name = patch_name
                .or(patch_id)
                .unwrap_or("未命名角色")
                .to_string();
            let new_id = patch_id
                .map(ToOwned::to_owned)
                .unwrap_or_else(|| deterministic_slug_id_local("char", &new_name));
            state.characters.push(TheaterUniversalCharacterState {
                id: new_id,
                name: new_name,
                present: ch_patch.present.unwrap_or(true),
                ..Default::default()
            });
            changes += 1;
            (state.characters.len() - 1, true)
        };

        let base_ch = base_idx.map(|i| &base.characters[i]).or_else(|| {
            let cur = &state.characters[idx];
            find_character_index_local(
                &base.characters,
                non_empty_trimmed(Some(cur.id.as_str())),
                non_empty_trimmed(Some(cur.name.as_str())),
            )
            .map(|i| &base.characters[i])
        });

        let cur_id = state.characters[idx].id.clone();
        let cur_name = state.characters[idx].name.clone();
        for raw in [&cur_id, &cur_name] {
            if !raw.trim().is_empty() {
                let k = format!("char:{}", raw.trim().to_ascii_lowercase());
                if !candidate_prefixes.contains(&k) {
                    candidate_prefixes.push(k);
                }
            }
        }

        let ch = &mut state.characters[idx];
        let base_name = base_ch.map(|b| b.name.as_str()).unwrap_or("");
        if !newly_created
            && overwrite_str_if_untouched(
                &mut ch.name,
                base_name,
                patch_name,
                manual_guard,
                &build_prefixed_keys(&candidate_prefixes, "name"),
            )
        {
            changes += 1;
        }
        if !newly_created {
            if let Some(bc) = base_ch {
                if overwrite_bool_if_untouched(
                    &mut ch.present,
                    bc.present,
                    ch_patch.present,
                    manual_guard,
                    &build_prefixed_keys(&candidate_prefixes, "present"),
                ) {
                    changes += 1;
                }
            }
        }

        let base_loc_id = base_ch.map(|b| b.location_id.as_str()).unwrap_or("");
        let base_loc_name = base_ch.map(|b| b.location_name.as_str()).unwrap_or("");
        let char_loc_untouched = ch.location_id.trim() == base_loc_id.trim()
            && ch.location_name.trim() == base_loc_name.trim()
            && !any_manual_touched(
                manual_guard,
                &build_prefixed_keys(&candidate_prefixes, "location_id"),
            )
            && !any_manual_touched(
                manual_guard,
                &build_prefixed_keys(&candidate_prefixes, "location_name"),
            );
        if char_loc_untouched {
            if let Some(lid) = non_empty_trimmed(ch_patch.location_id.as_deref()) {
                if ch.location_id != lid {
                    ch.location_id = lid.to_string();
                    changes += 1;
                }
            }
            if let Some(lname) = non_empty_trimmed(ch_patch.location_name.as_deref()) {
                if ch.location_name != lname {
                    ch.location_name = lname.to_string();
                    changes += 1;
                }
            }
        }

        macro_rules! merge_ch_str {
            ($field:ident, $key:literal) => {
                if overwrite_str_if_untouched(
                    &mut ch.$field,
                    base_ch.map(|b| b.$field.as_str()).unwrap_or(""),
                    ch_patch.$field.as_deref(),
                    manual_guard,
                    &build_prefixed_keys(&candidate_prefixes, $key),
                ) {
                    changes += 1;
                }
            };
        }
        merge_ch_str!(mood, "mood");
        merge_ch_str!(outfit_outer, "outfit_outer");
        merge_ch_str!(outfit_inner, "outfit_inner");
        merge_ch_str!(outfit_accessories, "outfit_accessories");
        merge_ch_str!(outfit_condition, "outfit_condition");
        merge_ch_str!(body_posture, "body_posture");
        merge_ch_str!(body_condition, "body_condition");

        for item in &ch_patch.add_inventory {
            let trimmed = item.trim();
            if trimmed.is_empty() {
                continue;
            }
            let in_base = base_ch
                .map(|b| contains_ci(&b.inventory, trimmed))
                .unwrap_or(false);
            let in_curr = contains_ci(&ch.inventory, trimmed);
            if in_base && !in_curr {
                continue;
            }
            if any_manual_touched(
                manual_guard,
                &build_prefixed_keys(
                    &candidate_prefixes,
                    &format!("inv:{}", trimmed.to_ascii_lowercase()),
                ),
            ) {
                continue;
            }
            if push_unique_ci_local(&mut ch.inventory, trimmed) {
                changes += 1;
            }
        }
        for item in &ch_patch.remove_inventory {
            let trimmed = item.trim();
            if trimmed.is_empty() {
                continue;
            }
            let in_base = base_ch
                .map(|b| contains_ci(&b.inventory, trimmed))
                .unwrap_or(false);
            if !in_base {
                continue;
            }
            if any_manual_touched(
                manual_guard,
                &build_prefixed_keys(
                    &candidate_prefixes,
                    &format!("inv:{}", trimmed.to_ascii_lowercase()),
                ),
            ) {
                continue;
            }
            if remove_ci_local(&mut ch.inventory, trimmed) {
                changes += 1;
            }
        }
        for (stat_k, stat_v) in &ch_patch.theme_stats {
            let k = stat_k.trim();
            let v = stat_v.trim();
            if k.is_empty() || v.is_empty() {
                continue;
            }
            if any_manual_touched(
                manual_guard,
                &build_prefixed_keys(&candidate_prefixes, &format!("stat:{k}")),
            ) {
                continue;
            }
            let base_val = base_ch.and_then(|b| b.theme_stats.get(k));
            let curr_val = ch.theme_stats.get(k);
            if curr_val == base_val && curr_val.map(String::as_str) != Some(v) {
                ch.theme_stats.insert(k.to_string(), v.to_string());
                changes += 1;
            }
        }

        if ch.present && ch.location_id.trim().is_empty() && ch.location_name.trim().is_empty() {
            if !state.scene.current_location_id.trim().is_empty() {
                ch.location_id = state.scene.current_location_id.clone();
            }
            if !state.scene.current_location_name.trim().is_empty() {
                ch.location_name = state.scene.current_location_name.clone();
            }
        } else if let Some(loc_idx) = find_location_index_local(
            &state.locations,
            non_empty_trimmed(Some(ch.location_id.as_str())),
            non_empty_trimmed(Some(ch.location_name.as_str())),
        ) {
            if ch.location_id.trim().is_empty() {
                ch.location_id = state.locations[loc_idx].id.clone();
            }
            if ch.location_name.trim().is_empty() {
                ch.location_name = state.locations[loc_idx].name.clone();
            }
        }
    }

    // 4. Relationships
    for rel_patch in &patch.relationships {
        let patch_id = non_empty_trimmed(rel_patch.id.as_deref());
        let src = non_empty_trimmed(rel_patch.source_name.as_deref());
        let tgt = non_empty_trimmed(rel_patch.target_name.as_deref());
        if patch_id.is_none() && (src.is_none() || tgt.is_none()) {
            continue;
        }
        let base_idx = find_relationship_index_local(&base.relationships, patch_id, src, tgt);
        let curr_idx = find_relationship_index_local(&state.relationships, patch_id, src, tgt);

        let mut candidate_prefixes = Vec::new();
        if let Some(id) = patch_id {
            candidate_prefixes.push(format!("rel:{}", id.to_ascii_lowercase()));
        }
        if let (Some(s), Some(t)) = (src, tgt) {
            let k = format!("rel:{}", canonical_rel_pair_key(s, t));
            if !candidate_prefixes.contains(&k) {
                candidate_prefixes.push(k);
            }
        }
        if let Some(bi) = base_idx {
            let b = &base.relationships[bi];
            if !b.id.trim().is_empty() {
                let k = format!("rel:{}", b.id.trim().to_ascii_lowercase());
                if !candidate_prefixes.contains(&k) {
                    candidate_prefixes.push(k);
                }
            }
            if !b.source_name.trim().is_empty() && !b.target_name.trim().is_empty() {
                let k = format!(
                    "rel:{}",
                    canonical_rel_pair_key(&b.source_name, &b.target_name)
                );
                if !candidate_prefixes.contains(&k) {
                    candidate_prefixes.push(k);
                }
            }
        }

        if curr_idx.is_none()
            && (base_idx.is_some()
                || any_manual_touched(
                    manual_guard,
                    &build_prefixed_keys(&candidate_prefixes, "deleted"),
                ))
        {
            continue;
        }

        let idx = if let Some(existing_idx) = curr_idx {
            existing_idx
        } else {
            let s_name = src.unwrap_or("未知").to_string();
            let t_name = tgt.unwrap_or("未知").to_string();
            let new_id = patch_id
                .map(ToOwned::to_owned)
                .unwrap_or_else(|| deterministic_slug_id_local("rel", &format!("{s_name}_{t_name}")));
            state.relationships.push(TheaterUniversalRelationship {
                id: new_id,
                source_name: s_name,
                target_name: t_name,
                ..Default::default()
            });
            changes += 1;
            state.relationships.len() - 1
        };

        let base_rel = base_idx.map(|i| &base.relationships[i]).or_else(|| {
            let cur = &state.relationships[idx];
            find_relationship_index_local(
                &base.relationships,
                non_empty_trimmed(Some(cur.id.as_str())),
                non_empty_trimmed(Some(cur.source_name.as_str())),
                non_empty_trimmed(Some(cur.target_name.as_str())),
            )
            .map(|i| &base.relationships[i])
        });

        let cur_id = state.relationships[idx].id.clone();
        let cur_src = state.relationships[idx].source_name.clone();
        let cur_tgt = state.relationships[idx].target_name.clone();
        if !cur_id.trim().is_empty() {
            let k = format!("rel:{}", cur_id.trim().to_ascii_lowercase());
            if !candidate_prefixes.contains(&k) {
                candidate_prefixes.push(k);
            }
        }
        if !cur_src.trim().is_empty() && !cur_tgt.trim().is_empty() {
            let k = format!("rel:{}", canonical_rel_pair_key(&cur_src, &cur_tgt));
            if !candidate_prefixes.contains(&k) {
                candidate_prefixes.push(k);
            }
        }

        let rel = &mut state.relationships[idx];
        if overwrite_str_if_untouched(
            &mut rel.role_label,
            base_rel.map(|b| b.role_label.as_str()).unwrap_or(""),
            rel_patch.role_label.as_deref(),
            manual_guard,
            &build_prefixed_keys(&candidate_prefixes, "role_label"),
        ) {
            changes += 1;
        }
        if overwrite_str_if_untouched(
            &mut rel.address_term,
            base_rel.map(|b| b.address_term.as_str()).unwrap_or(""),
            rel_patch.address_term.as_deref(),
            manual_guard,
            &build_prefixed_keys(&candidate_prefixes, "address_term"),
        ) {
            changes += 1;
        }
        if overwrite_opt_i32_if_untouched(
            &mut rel.affinity,
            base_rel.and_then(|b| b.affinity),
            rel_patch.affinity,
            manual_guard,
            &build_prefixed_keys(&candidate_prefixes, "affinity"),
        ) {
            changes += 1;
        }
        if overwrite_opt_i32_if_untouched(
            &mut rel.trust,
            base_rel.and_then(|b| b.trust),
            rel_patch.trust,
            manual_guard,
            &build_prefixed_keys(&candidate_prefixes, "trust"),
        ) {
            changes += 1;
        }
        if overwrite_opt_i32_if_untouched(
            &mut rel.tension,
            base_rel.and_then(|b| b.tension),
            rel_patch.tension,
            manual_guard,
            &build_prefixed_keys(&candidate_prefixes, "tension"),
        ) {
            changes += 1;
        }
        if overwrite_str_if_untouched(
            &mut rel.summary,
            base_rel.map(|b| b.summary.as_str()).unwrap_or(""),
            rel_patch.summary.as_deref(),
            manual_guard,
            &build_prefixed_keys(&candidate_prefixes, "summary"),
        ) {
            changes += 1;
        }
        for p in &rel_patch.add_promises {
            let trimmed = p.trim();
            if trimmed.is_empty() {
                continue;
            }
            let in_base = base_rel
                .map(|b| contains_ci(&b.promises, trimmed))
                .unwrap_or(false);
            let in_curr = contains_ci(&rel.promises, trimmed);
            if in_base && !in_curr {
                // Promise was fulfilled/removed since launch -> NEVER resurrect!
                continue;
            }
            if any_manual_touched(
                manual_guard,
                &build_prefixed_keys(
                    &candidate_prefixes,
                    &format!("promise:{}", trimmed.to_ascii_lowercase()),
                ),
            ) {
                continue;
            }
            if push_unique_ci_local(&mut rel.promises, trimmed) {
                changes += 1;
            }
        }
        for p in &rel_patch.remove_promises {
            let trimmed = p.trim();
            if trimmed.is_empty() {
                continue;
            }
            let in_base = base_rel
                .map(|b| contains_ci(&b.promises, trimmed))
                .unwrap_or(false);
            if !in_base {
                // Promise was newly added after launch -> do not remove with stale patch.
                continue;
            }
            if any_manual_touched(
                manual_guard,
                &build_prefixed_keys(
                    &candidate_prefixes,
                    &format!("promise:{}", trimmed.to_ascii_lowercase()),
                ),
            ) {
                continue;
            }
            if remove_ci_local(&mut rel.promises, trimmed) {
                changes += 1;
            }
        }
    }

    // 5. Recent events
    for (idx, ev) in events_to_add.into_iter().enumerate() {
        let summary = ev.summary.trim().to_string();
        if summary.is_empty() {
            continue;
        }
        if state
            .scene
            .recent_events
            .iter()
            .any(|existing| existing.summary.trim().eq_ignore_ascii_case(&summary))
        {
            continue;
        }
        let was_in_base = base
            .scene
            .recent_events
            .iter()
            .any(|existing| existing.summary.trim().eq_ignore_ascii_case(&summary));
        if was_in_base {
            // Event existed at launch and was explicitly removed -> do not resurrect.
            continue;
        }
        if any_manual_touched(
            manual_guard,
            &[format!("scene.event:{}", summary.to_ascii_lowercase())],
        ) {
            continue;
        }
        let id = non_empty_trimmed(ev.id.as_deref())
            .map(ToOwned::to_owned)
            .unwrap_or_else(|| format!("evt_{now_ts}_{idx}"));
        let time_label = non_empty_trimmed(ev.time_label.as_deref())
            .map(ToOwned::to_owned)
            .unwrap_or_else(|| state.scene.time_label.clone());
        let location_name = non_empty_trimmed(ev.location_name.as_deref())
            .map(ToOwned::to_owned)
            .unwrap_or_else(|| state.scene.current_location_name.clone());
        let mut participants = Vec::new();
        for p in ev.participants {
            push_unique_ci_local(&mut participants, &p);
        }
        state.scene.recent_events.push(TheaterUniversalEventRecord {
            id,
            time_label,
            location_name,
            summary,
            participants,
        });
        changes += 1;
    }
    if state.scene.recent_events.len() > MAX_UNIVERSAL_RECENT_EVENTS {
        let excess = state.scene.recent_events.len() - MAX_UNIVERSAL_RECENT_EVENTS;
        state.scene.recent_events.drain(..excess);
    }

    // 6. Structured Commitments & Epistemic Views (3-way conflict-safe + provenance + legacy promise pruning)
    let mut closed_commitments_to_reconcile: Vec<TheaterUniversalCommitment> = Vec::new();
    for cmt_patch in &patch.commitments {
        let patch_id = non_empty_trimmed(cmt_patch.id.as_deref());
        let patch_title = non_empty_trimmed(cmt_patch.title.as_deref());
        if patch_id.is_none() && patch_title.is_none() {
            continue;
        }
        let base_idx = find_commitment_index_local(&base.commitments, patch_id, patch_title);
        let curr_idx = find_commitment_index_local(&state.commitments, patch_id, patch_title);

        let mut candidate_prefixes = Vec::new();
        if let Some(id) = patch_id {
            candidate_prefixes.push(format!("cmt:{}", id.to_ascii_lowercase()));
        }
        if let Some(title) = patch_title {
            let k = format!("cmt:{}", title.to_ascii_lowercase());
            if !candidate_prefixes.contains(&k) {
                candidate_prefixes.push(k);
            }
        }
        if let Some(bi) = base_idx {
            let b = &base.commitments[bi];
            for raw in [&b.id, &b.title] {
                if !raw.trim().is_empty() {
                    let k = format!("cmt:{}", raw.trim().to_ascii_lowercase());
                    if !candidate_prefixes.contains(&k) {
                        candidate_prefixes.push(k);
                    }
                }
            }
        }

        if cmt_patch.remove {
            if let Some(ci) = curr_idx {
                if base_idx.is_some()
                    && !any_manual_touched(
                        manual_guard,
                        &build_prefixed_keys(&candidate_prefixes, "deleted"),
                    )
                    && !any_manual_touched(
                        manual_guard,
                        &build_prefixed_keys(&candidate_prefixes, "status"),
                    )
                {
                    state.commitments.remove(ci);
                    changes += 1;
                }
            }
            continue;
        }

        // Deleted-entity protection: existed in base (or manually deleted) and absent in current -> never resurrect.
        if curr_idx.is_none()
            && (base_idx.is_some()
                || any_manual_touched(
                    manual_guard,
                    &build_prefixed_keys(&candidate_prefixes, "deleted"),
                ))
        {
            continue;
        }

        let (idx, newly_created) = if let Some(existing_idx) = curr_idx {
            (existing_idx, false)
        } else {
            let new_title = patch_title
                .or(patch_id)
                .unwrap_or("未命名约定")
                .to_string();
            let new_id = patch_id
                .map(ToOwned::to_owned)
                .unwrap_or_else(|| deterministic_slug_id_local("cmt", &new_title));
            state.commitments.push(TheaterUniversalCommitment {
                id: new_id,
                title: new_title,
                detail: String::new(),
                deadline: String::new(),
                status: cmt_patch.status.unwrap_or_default(),
                status_note: String::new(),
                parties: Vec::new(),
                origin_node_id: source_node.clone(),
                updated_node_id: source_node.clone(),
                epistemic: Vec::new(),
            });
            changes += 1;
            (state.commitments.len() - 1, true)
        };

        let base_cmt = base_idx.map(|i| &base.commitments[i]).or_else(|| {
            let cur = &state.commitments[idx];
            find_commitment_index_local(
                &base.commitments,
                non_empty_trimmed(Some(cur.id.as_str())),
                non_empty_trimmed(Some(cur.title.as_str())),
            )
            .map(|i| &base.commitments[i])
        });

        let cur_id = state.commitments[idx].id.clone();
        let cur_title = state.commitments[idx].title.clone();
        for raw in [&cur_id, &cur_title] {
            if !raw.trim().is_empty() {
                let k = format!("cmt:{}", raw.trim().to_ascii_lowercase());
                if !candidate_prefixes.contains(&k) {
                    candidate_prefixes.push(k);
                }
            }
        }

        let cmt = &mut state.commitments[idx];
        let mut cmt_mutated = newly_created;

        if !newly_created
            && overwrite_str_if_untouched(
                &mut cmt.title,
                base_cmt.map(|b| b.title.as_str()).unwrap_or(""),
                patch_title,
                manual_guard,
                &build_prefixed_keys(&candidate_prefixes, "title"),
            )
        {
            changes += 1;
            cmt_mutated = true;
        }
        if overwrite_str_if_untouched(
            &mut cmt.detail,
            base_cmt.map(|b| b.detail.as_str()).unwrap_or(""),
            cmt_patch.detail.as_deref(),
            manual_guard,
            &build_prefixed_keys(&candidate_prefixes, "detail"),
        ) {
            changes += 1;
            cmt_mutated = true;
        }
        if overwrite_str_if_untouched(
            &mut cmt.deadline,
            base_cmt.map(|b| b.deadline.as_str()).unwrap_or(""),
            cmt_patch.deadline.as_deref(),
            manual_guard,
            &build_prefixed_keys(&candidate_prefixes, "deadline"),
        ) {
            changes += 1;
            cmt_mutated = true;
        }
        if !newly_created {
            if let Some(next_status) = cmt_patch.status {
                let base_status = base_cmt.map(|b| b.status).unwrap_or_default();
                if cmt.status != next_status
                    && cmt.status == base_status
                    && !any_manual_touched(
                        manual_guard,
                        &build_prefixed_keys(&candidate_prefixes, "status"),
                    )
                {
                    cmt.status = next_status;
                    changes += 1;
                    cmt_mutated = true;
                }
            }
        }
        if overwrite_str_if_untouched(
            &mut cmt.status_note,
            base_cmt.map(|b| b.status_note.as_str()).unwrap_or(""),
            cmt_patch.status_note.as_deref(),
            manual_guard,
            &build_prefixed_keys(&candidate_prefixes, "status_note"),
        ) {
            changes += 1;
            cmt_mutated = true;
        }
        for party in &cmt_patch.parties {
            let trimmed = party.trim();
            if trimmed.is_empty() {
                continue;
            }
            let in_base = base_cmt
                .map(|b| contains_ci(&b.parties, trimmed))
                .unwrap_or(false);
            let in_curr = contains_ci(&cmt.parties, trimmed);
            if in_base && !in_curr {
                continue;
            }
            if push_unique_ci_local(&mut cmt.parties, trimmed) {
                changes += 1;
                cmt_mutated = true;
            }
        }

        for ep_patch in &cmt_patch.epistemic_upsert {
            let actor = ep_patch.actor.trim();
            if actor.is_empty() {
                continue;
            }
            let epi_key = format!("epi:{}", actor.to_ascii_lowercase());
            if any_manual_touched(
                manual_guard,
                &build_prefixed_keys(&candidate_prefixes, &epi_key),
            ) {
                continue;
            }
            let base_ep = base_cmt.and_then(|b| {
                b.epistemic
                    .iter()
                    .find(|e| e.actor.trim().eq_ignore_ascii_case(actor))
            });
            let curr_ep_idx = cmt
                .epistemic
                .iter()
                .position(|e| e.actor.trim().eq_ignore_ascii_case(actor));

            if let Some(eidx) = curr_ep_idx {
                let curr_ep = &mut cmt.epistemic[eidx];
                // 3-way stale-sidecar guard: if a newer turn or edit already diverged this
                // actor's epistemic view from `base` (e.g. Turn 18 cleared Turn 15's Misled),
                // NEVER clobber or resurrect stale epistemic state.
                let ep_untouched_since_base = match base_ep {
                    Some(bep) => {
                        curr_ep.level == bep.level
                            && curr_ep.source.trim() == bep.source.trim()
                            && curr_ep.known_detail.trim() == bep.known_detail.trim()
                            && curr_ep.blind_spot.trim() == bep.blind_spot.trim()
                    }
                    None => false,
                };
                if !ep_untouched_since_base {
                    continue;
                }
                let mut ep_mutated = false;
                if let Some(lvl) = ep_patch.level {
                    if curr_ep.level != lvl {
                        curr_ep.level = lvl;
                        ep_mutated = true;
                    }
                }
                if let Some(src) = non_empty_trimmed(ep_patch.source.as_deref()) {
                    if curr_ep.source.trim() != src {
                        curr_ep.source = src.to_string();
                        ep_mutated = true;
                    }
                }
                if let Some(kd) = non_empty_trimmed(ep_patch.known_detail.as_deref()) {
                    if curr_ep.known_detail.trim() != kd {
                        curr_ep.known_detail = kd.to_string();
                        ep_mutated = true;
                    }
                }
                if ep_patch.clear_blind_spot {
                    if !curr_ep.blind_spot.is_empty() {
                        curr_ep.blind_spot.clear();
                        ep_mutated = true;
                    }
                } else if let Some(bs) = non_empty_trimmed(ep_patch.blind_spot.as_deref()) {
                    if curr_ep.blind_spot.trim() != bs {
                        curr_ep.blind_spot = bs.to_string();
                        ep_mutated = true;
                    }
                }
                if ep_mutated {
                    if let Some(ref sn) = source_node {
                        curr_ep.updated_node_id = Some(sn.clone());
                    }
                    changes += 1;
                    cmt_mutated = true;
                }
            } else if base_ep.is_none() {
                let blind_spot = if ep_patch.clear_blind_spot {
                    String::new()
                } else {
                    non_empty_trimmed(ep_patch.blind_spot.as_deref())
                        .unwrap_or("")
                        .to_string()
                };
                cmt.epistemic.push(TheaterEpistemicView {
                    actor: actor.to_string(),
                    level: ep_patch.level.unwrap_or_default(),
                    source: non_empty_trimmed(ep_patch.source.as_deref())
                        .unwrap_or("")
                        .to_string(),
                    known_detail: non_empty_trimmed(ep_patch.known_detail.as_deref())
                        .unwrap_or("")
                        .to_string(),
                    blind_spot,
                    updated_node_id: source_node.clone(),
                });
                changes += 1;
                cmt_mutated = true;
            }
        }

        if cmt_mutated {
            if let Some(ref sn) = source_node {
                cmt.updated_node_id = Some(sn.clone());
            }
        }
        if cmt.status.is_closed() {
            closed_commitments_to_reconcile.push(cmt.clone());
        }
    }
    for closed in &closed_commitments_to_reconcile {
        changes += crate::domain::stage::universal_state::reconcile_closed_commitment_legacy_promises(
            &mut state.relationships,
            closed,
        );
    }

    if changes > 0 {
        state.last_updated_at = Some(now_ts);
    }
    changes
}

fn unix_now_secs() -> u64 {
    Utc::now().timestamp().max(0) as u64
}

fn resolve_card_theme(
    cfg: &TheaterUniversalStatusConfig,
    card: &CharacterCard,
    worldbooks: &[Worldbook],
) -> TheaterUniversalTheme {
    if cfg.theme != TheaterUniversalTheme::Auto {
        return cfg.theme;
    }
    let mut hints: Vec<String> = Vec::new();
    for entry in card.lorebook.iter().take(12) {
        if !entry.name.trim().is_empty() {
            hints.push(entry.name.clone());
        }
    }
    for wb in worldbooks.iter().take(6) {
        if !wb.name.trim().is_empty() {
            hints.push(wb.name.clone());
        }
        if !wb.description.trim().is_empty() {
            hints.push(wb.description.clone());
        }
        for entry in wb.entries.iter().take(8) {
            if !entry.name.trim().is_empty() {
                hints.push(entry.name.clone());
            }
        }
    }
    infer_universal_theme(&card.name, &card.tags, &card.description, &hints)
}

/// Build KV-cache-safe `@D2` (`depth: 2`, `order: 77`, `role: System`) world-state
/// projection hit for the active branch. Returns `Vec::new()` when disabled or empty
/// so prompt prefix stays byte-identical with zero KV-cache penalty.
#[allow(dead_code)]
pub(crate) fn build_universal_state_lorebook_hits(
    session: &TheaterSession,
    card: &CharacterCard,
    worldbooks: &[Worldbook],
    leaf_id: Option<&str>,
) -> Vec<AttributedLoreHit> {
    build_universal_state_lorebook_hits_with_player(session, card, worldbooks, leaf_id, None)
}

pub(crate) fn build_universal_state_lorebook_hits_with_player(
    session: &TheaterSession,
    card: &CharacterCard,
    worldbooks: &[Worldbook],
    leaf_id: Option<&str>,
    player_name: Option<&str>,
) -> Vec<AttributedLoreHit> {
    let Some(cfg) = session.universal_status_config.as_ref() else {
        return Vec::new();
    };
    if !cfg.enabled || !cfg.inject_d2_projection {
        return Vec::new();
    }
    let state = session.resolve_branch_universal_state(leaf_id);
    let resolved_theme = resolve_card_theme(cfg, card, worldbooks);
    let Some(content) = format_universal_state_d2_projection_with_perspective(
        &state,
        resolved_theme,
        cfg.perspective_mode,
        player_name,
    ) else {
        return Vec::new();
    };

    vec![AttributedLoreHit {
        worldbook_name: "通用世界状态档案".into(),
        hit: crate::domain::stage::LorebookMatch {
            id: "__elaina_universal_world_state_d2__".into(),
            name: "通用世界状态档案".into(),
            content,
            priority: 12,
            order: 77,
            position: crate::domain::stage::LorebookPosition::AtDepth,
            depth: 2,
            role: PromptRole::System,
            outlet_name: None,
            score: 1.0,
            matched_by_keyword: false,
            matched_by_semantic: false,
            matched_by_recursion: false,
            matched_by_sticky: false,
            constant: true,
        },
    }]
}

fn strip_html_blocks_for_universal(input: &str) -> String {
    use std::sync::OnceLock;
    static BLOCK_RE: OnceLock<regex::Regex> = OnceLock::new();
    static TAG_RE: OnceLock<regex::Regex> = OnceLock::new();
    if !input.contains('<') {
        return input.to_string();
    }
    let block_re = BLOCK_RE.get_or_init(|| {
        regex::Regex::new(r"(?is)<(?:style|script|details|iframe|svg)\b[^>]*>.*?</(?:style|script|details|iframe|svg)>")
            .expect("valid static block strip regex")
    });
    let tag_re = TAG_RE
        .get_or_init(|| regex::Regex::new(r"(?is)<[^>]+>").expect("valid static HTML strip regex"));
    let without_blocks = block_re.replace_all(input, "");
    tag_re.replace_all(&without_blocks, "").into_owned()
}

fn clean_turn_prose_for_universal(raw: &str) -> String {
    let (no_think, _) = extract_thinking_blocks(raw);
    let mut text = strip_mvu_tags_for_display_and_history(&no_think);
    text = strip_memory_table_tags(&text);
    text = strip_status_blocks_for_prompt(&text);
    text = strip_html_blocks_for_universal(&text);
    text.lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .collect::<Vec<_>>()
        .join("\n")
}

fn collect_universal_incremental_turns(
    branch_nodes: &[&TheaterStoryNode],
    last_analyzed_node_id: Option<&str>,
    card_name: &str,
    persona_name: &str,
) -> Vec<String> {
    let start_idx = last_analyzed_node_id
        .and_then(|bm| branch_nodes.iter().position(|n| n.id == bm))
        .map(|i| i + 1)
        .unwrap_or(0);
    let slice = &branch_nodes[start_idx.min(branch_nodes.len())..];
    let window_start = slice.len().saturating_sub(MAX_UNIVERSAL_INCREMENTAL_FLOORS);
    let windowed = &slice[window_start..];
    let floor_base = start_idx + window_start;

    let mut excerpts = Vec::new();
    let mut used_chars = 0usize;
    for (rel_idx, &node) in windowed.iter().enumerate() {
        let floor_no = floor_base + rel_idx + 1;
        let mut parts = Vec::new();
        if let Some(u) = node
            .user_input
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            parts.push(format!("【第{floor_no}幕 · {persona_name}】{u}"));
        }
        let raw_ai = node
            .stage_turn
            .raw_output
            .as_deref()
            .filter(|s| !s.trim().is_empty())
            .map(ToOwned::to_owned)
            .unwrap_or_else(|| {
                node.stage_turn
                    .beats
                    .iter()
                    .map(|b| b.display_text.trim())
                    .filter(|s| !s.is_empty())
                    .collect::<Vec<_>>()
                    .join("\n")
            });
        let cleaned = clean_turn_prose_for_universal(&raw_ai);
        if !cleaned.is_empty() {
            parts.push(format!("【第{floor_no}幕 · {card_name}】{cleaned}"));
        }
        if parts.is_empty() {
            continue;
        }
        let block = parts.join("\n");
        let len = block.chars().count();
        if !excerpts.is_empty() && used_chars + len > MAX_UNIVERSAL_INCREMENTAL_CHARS {
            break;
        }
        used_chars += len;
        excerpts.push(block);
    }
    excerpts
}

fn build_universal_state_messages(
    theme: TheaterUniversalTheme,
    card: &CharacterCard,
    persona: &UserPersona,
    current_state: &TheaterUniversalWorldState,
    incremental_turns: &[String],
) -> Vec<Value> {
    let theme_hint = match theme {
        TheaterUniversalTheme::Xianxia => {
            "古代修仙/武侠题材：`themeStats` 可记录如 境界、灵力/内力、宗门声望、灵石、伤势状态 等简洁键值。"
        }
        TheaterUniversalTheme::Fantasy => {
            "西幻奇幻题材：`themeStats` 可记录如 魔力、职业/位阶、金币、所属阵营、状态效果 等简洁键值。"
        }
        TheaterUniversalTheme::Modern | TheaterUniversalTheme::Auto => {
            "近现代/都市题材：`themeStats` 可记录如 体力、日程/身份、资金/零钱、手机电量/联系状态 等简洁键值。"
        }
    };

    let sys_prompt = format!(
        "{UNIVERSAL_NEUTRAL_FRAMING}\n\n\
你是互动剧场的持久化世界与状态引擎。请根据【当前已有世界状态】与【最新增量剧情】，严格输出一个紧凑的 JSON 对象（增量补丁 `TheaterUniversalStatePatch`），仅填写本轮新出现或发生变化的字段。\n\n\
## 非破坏性增量规则（极其重要）\n\
1. 未发生变化的字段、未变动的内衣/外装/配饰/体态/体征、未离开原地的角色、未改动的房间陈设，**直接省略**，绝不要用空字符串覆盖已有信息。\n\
2. `locations` 支持两级地图：`kind` 为 `\"region\"` | `\"building\"` | `\"room\"` | `\"landmark\"`；室内房间通过 `parentId` 挂在建筑/区域之下；相邻地点用 `connectTo` 连接（系统会自动补全双向连线）。\n\
3. 房间环境描写填 `persistentDesc`，物品/痕迹变化用 `appendDetails`（新增）与 `removeDetails`（移走/清除），确保之后回到旧房间时陈设与留痕完整还原。\n\
4. `characters` 追踪主要角色（含在场 `present: true` 与离场 `present: false`）；衣着分 `outfitOuter`、`outfitInner`、`outfitAccessories`、`outfitCondition`；身体分 `bodyPosture`、`bodyCondition`；物品用 `addInventory`/`removeInventory`；`themeStats` 只写变动键值。\n\
5. `relationships` 记录关键人际关系（`sourceName`、`targetName`、`roleLabel`、`addressTerm`、`affinity`/`trust`/`tension` 整数、`summary`、`addPromises`/`removePromises`）。\n\
6. `scene.addEvents` 仅追加 1~2 条简明客观的本轮关键事件（务必准确填写 `participants` 实际在场参与者）。\n\
7. `commitments` 追踪关键约定、秘密托付、期限变更与角色信息差（`status` 为 `\"active\"` | `\"fulfilled\"` | `\"postponed\"` | `\"broken\"` | `\"cancelled\"`；`epistemicUpsert` 记录各角色 `level`：`\"known\"` | `\"partially_informed\"` | `\"unaware\"` | `\"misled\"`、`source`、`knownDetail`、`blindSpot`，澄清误会时设 `clearBlindSpot: true`）。\n\
8. {theme_hint}\n\n\
## 严格输出 JSON Schema（仅输出单个 JSON 对象，不要输出额外说明）\n\
```json\n\
{{\n\
  \"scene\": {{\n\
    \"timeLabel\": \"可选\",\n\
    \"weatherLabel\": \"可选\",\n\
    \"atmosphere\": \"可选\",\n\
    \"currentLocationId\": \"可选稳定ID如 room_study\",\n\
    \"currentLocationName\": \"当前地点名\",\n\
    \"addEvents\": [{{\"timeLabel\":\"\",\"locationName\":\"\",\"summary\":\"事件摘要\",\"participants\":[\"角色名\"]}}]\n\
  }},\n\
  \"locations\": [{{\n\
    \"id\": \"稳定ID\",\n\
    \"name\": \"地点名\",\n\
    \"parentId\": \"可选上级区域或建筑ID\",\n\
    \"kind\": \"region|building|room|landmark\",\n\
    \"connectTo\": [\"相连地点ID或名称\"],\n\
    \"persistentDesc\": \"长期环境陈设\",\n\
    \"appendDetails\": [\"新增物件或痕迹\"],\n\
    \"removeDetails\": [\"移除的旧痕迹\"],\n\
    \"visited\": true\n\
  }}],\n\
  \"characters\": [{{\n\
    \"id\": \"可选稳定ID\",\n\
    \"name\": \"角色名\",\n\
    \"present\": true,\n\
    \"locationId\": \"可选\",\n\
    \"locationName\": \"所在地点名\",\n\
    \"mood\": \"当下心境\",\n\
    \"outfitOuter\": \"外装\",\n\
    \"outfitInner\": \"内着\",\n\
    \"outfitAccessories\": \"配饰鞋袜\",\n\
    \"outfitCondition\": \"衣物状态\",\n\
    \"bodyPosture\": \"体态动作神情\",\n\
    \"bodyCondition\": \"身体状态细节\",\n\
    \"addInventory\": [\"新获得物品\"],\n\
    \"removeInventory\": [\"消耗或移出物品\"],\n\
    \"themeStats\": {{\"键\": \"值\"}}\n\
  }}],\n\
  \"relationships\": [{{\n\
    \"sourceName\": \"角色A\",\n\
    \"targetName\": \"角色B\",\n\
    \"roleLabel\": \"关系标签\",\n\
    \"addressTerm\": \"称呼\",\n\
    \"affinity\": 60,\n\
    \"trust\": 60,\n\
    \"tension\": 20,\n\
    \"summary\": \"简短关系现状\",\n\
    \"addPromises\": [\"新增约定或矛盾\"],\n\
    \"removePromises\": [\"已履约或解除项\"]\n\
  }}],\n\
  \"commitments\": [{{\n\
    \"id\": \"可选稳定ID\",\n\
    \"title\": \"约定或隐秘事项标题\",\n\
    \"detail\": \"完整隐秘细节或藏匿处\",\n\
    \"deadline\": \"期限（可选）\",\n\
    \"status\": \"active|fulfilled|postponed|broken|cancelled\",\n\
    \"statusNote\": \"履约/延期/违约说明\",\n\
    \"parties\": [\"相关方角色名\"],\n\
    \"epistemicUpsert\": [{{\n\
      \"actor\": \"角色名\",\n\
      \"level\": \"known|partially_informed|unaware|misled\",\n\
      \"source\": \"消息来源\",\n\
      \"knownDetail\": \"该角色已知内容或主观误判\",\n\
      \"blindSpot\": \"该角色的认知盲区\",\n\
      \"clearBlindSpot\": false\n\
    }}],\n\
    \"remove\": false\n\
  }}]\n\
}}\n\
```"
    );

    let mut user_sections = Vec::new();
    let card_desc: String = card.description.chars().take(1200).collect();
    user_sections.push(format!(
        "### 主角与玩家\n- 角色卡：{}\n- 玩家：{}\n- 简介摘要：{}",
        card.name,
        persona.name,
        if card_desc.trim().is_empty() {
            "（无）"
        } else {
            card_desc.trim()
        }
    ));

    if !current_state.is_empty_world() {
        if let Ok(snapshot_json) = serde_json::to_string(current_state) {
            let capped: String = snapshot_json.chars().take(4800).collect();
            user_sections.push(format!(
                "### 当前已有世界状态快照（请沿用已有地点/角色 ID，仅输出增量改动）\n```json\n{capped}\n```"
            ));
        }
    }

    user_sections.push(format!(
        "### 最新增量剧情（共 {} 幕）\n{}",
        incremental_turns.len(),
        incremental_turns.join("\n\n")
    ));

    vec![
        json!({ "role": "system", "content": sys_prompt }),
        json!({ "role": "user", "content": user_sections.join("\n\n") }),
    ]
}

fn is_unsupported_stream_err(err: &AppError) -> bool {
    if matches!(err, AppError::Unsupported(_)) {
        return true;
    }
    let lower = err.to_string().to_ascii_lowercase();
    lower.contains("stream")
        && (lower.contains("unsupported")
            || lower.contains("not support")
            || lower.contains("invalid_request")
            || lower.contains("disabled"))
}

async fn call_universal_llm_streaming_with_timeout(
    client: &crate::infra::providers::openai_compat_client::OpenAiCompatClient,
    model_name: &str,
    messages: &[Value],
    sampling: &crate::domain::stage::SamplingParams,
) -> Result<String> {
    let fut = async {
        match client
            .chat_raw_messages_stream(model_name, messages, Some(sampling), None)
            .await
        {
            Ok(mut stream) => {
                let mut acc = String::new();
                while let Some(item) = stream.next().await {
                    match item {
                        Ok(delta) => acc.push_str(&delta),
                        Err(err) => return Err(err),
                    }
                }
                Ok(acc)
            }
            Err(err) if is_unsupported_stream_err(&err) => client
                .chat_raw_messages_once(model_name, messages, Some(sampling), None)
                .await
                .map(|r| r.content),
            Err(err) => Err(err),
        }
    };

    tokio::time::timeout(
        std::time::Duration::from_secs(UNIVERSAL_STREAM_TIMEOUT_SECS),
        fut,
    )
    .await
    .map_err(|_| {
        AppError::Other(format!(
            "通用世界状态推演请求超时（{UNIVERSAL_STREAM_TIMEOUT_SECS}s）。"
        ))
    })?
}

fn validate_universal_sidecar_output(raw: &str) -> Result<String> {
    let sanitized = sanitize_output(raw, SanitizeProfile::SidecarStructured);
    if let Some(err_kind) = sanitized.proxy_error {
        return Err(AppError::Other(err_kind.sidecar_message_for("通用状态栏")));
    }
    if sanitized.clean_text.trim().is_empty() {
        return Err(AppError::Other("通用世界状态旁路模型返回空内容。".into()));
    }
    Ok(sanitized.clean_text)
}

fn emit_universal_state_event(
    event_bus: &EventBus,
    session_id: &str,
    status: &str,
    node_id: Option<&str>,
    error: Option<&str>,
) {
    let mut payload = json!({
        "domain": "theater",
        "event": "universal_state_updated",
        "sessionId": session_id,
        "status": status,
    });
    if let Some(obj) = payload.as_object_mut() {
        if let Some(nid) = node_id.filter(|s| !s.trim().is_empty()) {
            obj.insert("nodeId".into(), json!(nid));
        }
        if let Some(err) = error.filter(|s| !s.trim().is_empty()) {
            obj.insert("error".into(), json!(err));
        }
    }
    emit_theater_event(
        event_bus,
        EventKind::OutputDelta,
        OperationStatus::Delta,
        payload,
    );
}

impl TheaterManager {
    #[allow(clippy::too_many_arguments)]
    pub fn update_universal_status(
        &self,
        session_id: &str,
        enabled: Option<bool>,
        theme: Option<TheaterUniversalTheme>,
        update_mode: Option<TheaterUniversalStatusUpdateMode>,
        provider_override: Option<Option<String>>,
        model_override: Option<Option<String>>,
        inject_d2_projection: Option<bool>,
        state_override: Option<TheaterUniversalWorldState>,
    ) -> Result<TheaterSession> {
        self.update_universal_status_with_map_image(
            session_id,
            enabled,
            theme,
            update_mode,
            provider_override,
            model_override,
            inject_d2_projection,
            None,
            None,
            state_override,
            None,
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn update_universal_status_with_map_image(
        &self,
        session_id: &str,
        enabled: Option<bool>,
        theme: Option<TheaterUniversalTheme>,
        update_mode: Option<TheaterUniversalStatusUpdateMode>,
        provider_override: Option<Option<String>>,
        model_override: Option<Option<String>>,
        inject_d2_projection: Option<bool>,
        custom_map_image_path: Option<Option<String>>,
        perspective_mode: Option<TheaterNarrativePerspectiveMode>,
        state_override: Option<TheaterUniversalWorldState>,
        target_node_id: Option<&str>,
    ) -> Result<TheaterSession> {
        let mut catalog = self.lock_catalog();
        let (card_id, cfg, cloned) = {
            let target = catalog
                .sessions
                .get_mut(session_id)
                .ok_or_else(|| {
                    AppError::NotFound(format!("Theater session '{session_id}' not found"))
                })?;
            let card_id = target.card_id.clone();
            target.ensure_story_tree();

            let mut cfg = target
                .universal_status_config
                .clone()
                .unwrap_or_default();
            if let Some(flag) = enabled {
                cfg.enabled = flag;
            }
            if let Some(next_theme) = theme {
                cfg.theme = next_theme;
            }
            if let Some(mode) = update_mode {
                cfg.update_mode = mode;
            }
            if let Some(prov) = provider_override {
                cfg.provider_override = prov
                    .map(|s| s.trim().to_string())
                    .filter(|s| !s.is_empty());
            }
            if let Some(model) = model_override {
                cfg.model_override = model
                    .map(|s| s.trim().to_string())
                    .filter(|s| !s.is_empty());
            }
            if let Some(inject) = inject_d2_projection {
                cfg.inject_d2_projection = inject;
            }
            if let Some(map_img) = custom_map_image_path {
                cfg.custom_map_image_path = map_img
                    .map(|s| s.trim().to_string())
                    .filter(|s| !s.is_empty());
            }
            if let Some(pmode) = perspective_mode {
                cfg.perspective_mode = pmode;
            }
            target.universal_status_config = Some(cfg.clone());

            if let Some(mut next_state) = state_override {
                let leaf_id = target_node_id
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(ToOwned::to_owned)
                    .or_else(|| target.active_leaf_id.clone())
                    .unwrap_or_else(|| "__root__".to_string());
                let prev_state = target.resolve_branch_universal_state(Some(&leaf_id));
                record_manual_universal_edit(session_id, &leaf_id, &prev_state, &next_state);
                next_state.last_updated_at = Some(unix_now_secs());
                next_state.last_error = None;
                target.set_branch_universal_state(&leaf_id, next_state);
            }

            target.updated_at = Utc::now().to_rfc3339();
            (card_id, cfg, target.clone())
        };
        catalog.card_universal_status_prefs.insert(card_id, cfg);
        self.save_session_and_meta(&mut catalog, session_id)?;
        Ok(cloned)
    }

    fn resolve_universal_status_client_and_model(
        session: &TheaterSession,
        status_cfg: &TheaterUniversalStatusConfig,
        config: &RuntimeConfig,
    ) -> Result<(
        crate::infra::providers::openai_compat_client::OpenAiCompatClient,
        String,
        String,
    )> {
        Self::resolve_sidecar_client_and_model(
            session,
            Some((
                status_cfg.provider_override.as_deref(),
                status_cfg.model_override.as_deref(),
            )),
            config,
        )
    }

    async fn invoke_universal_status_llm(
        session: &TheaterSession,
        config: &RuntimeConfig,
        primary_client: &crate::infra::providers::openai_compat_client::OpenAiCompatClient,
        primary_provider: &str,
        primary_model: &str,
        messages: &[Value],
        sampling: &crate::domain::stage::SamplingParams,
    ) -> Result<String> {
        let mut last_err: Option<AppError> = None;
        for attempt in 1..=2 {
            match call_universal_llm_streaming_with_timeout(
                primary_client,
                primary_model,
                messages,
                sampling,
            )
            .await
            .and_then(|raw| validate_universal_sidecar_output(&raw))
            {
                Ok(clean) => return Ok(clean),
                Err(err) => {
                    tracing::warn!(
                        provider = %primary_provider,
                        model = %primary_model,
                        attempt,
                        "Universal world state sidecar primary attempt failed: {err}"
                    );
                    last_err = Some(err);
                }
            }
        }

        if let Some((fb_client, fb_provider, fb_model)) =
            Self::resolve_fallback_analyzer_client_and_model(
                session,
                config,
                primary_provider,
                primary_model,
            )
        {
            tracing::warn!(
                primary_provider = %primary_provider,
                primary_model = %primary_model,
                fallback_provider = %fb_provider,
                fallback_model = %fb_model,
                "Universal world state sidecar switching to fallback provider/model"
            );
            match call_universal_llm_streaming_with_timeout(
                &fb_client,
                &fb_model,
                messages,
                sampling,
            )
            .await
            .and_then(|raw| validate_universal_sidecar_output(&raw))
            {
                Ok(clean) => return Ok(clean),
                Err(err) => {
                    tracing::warn!(
                        fallback_provider = %fb_provider,
                        fallback_model = %fb_model,
                        "Universal world state sidecar fallback attempt failed: {err}"
                    );
                    last_err = Some(err);
                }
            }
        }

        Err(last_err.unwrap_or_else(|| AppError::Other("通用世界状态推演请求失败。".into())))
    }

    /// Public wrapper for applying a `TheaterUniversalStatePatch` against a launch-time
    /// `base_state` snapshot on a locked branch leaf (used by offline regression suites
    /// and replay verification to exercise 3-way conflict & stale-sidecar guards).
    pub fn apply_universal_state_patch_against_base(
        &self,
        session_id: &str,
        resolved_leaf_id: &str,
        base_state: &TheaterUniversalWorldState,
        patch: &TheaterUniversalStatePatch,
        now_ts: u64,
    ) -> Result<(TheaterSession, TheaterUniversalWorldState, usize)> {
        self.persist_universal_state_patch(
            session_id,
            resolved_leaf_id,
            Some(base_state),
            None,
            None,
            Some(patch),
            now_ts,
            None,
            false,
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn persist_universal_state_patch(
        &self,
        session_id: &str,
        resolved_leaf_id: &str,
        base_state: Option<&TheaterUniversalWorldState>,
        expected_source_fingerprint: Option<u64>,
        base_manual_rev: Option<u64>,
        patch: Option<&TheaterUniversalStatePatch>,
        now_ts: u64,
        last_error: Option<String>,
        enable_if_unconfigured: bool,
    ) -> Result<(TheaterSession, TheaterUniversalWorldState, usize)> {
        let mut catalog = self.lock_catalog();
        // Guard against deleted OR regenerated/edited branch node while the sidecar LLM was
        // in-flight (clean read first so early return never leaks a dirty LRU pin).
        if resolved_leaf_id != "__root__" {
            let mut session_check = catalog
                .sessions
                .get_cloned(session_id)
                .ok_or_else(|| {
                    AppError::NotFound(format!("Theater session '{session_id}' not found"))
                })?;
            session_check.ensure_story_tree();
            let live_fp = story_node_content_fingerprint(&session_check, resolved_leaf_id);
            let stale_source = live_fp.is_none()
                || expected_source_fingerprint.is_some_and(|exp| live_fp != Some(exp));
            if stale_source {
                let fallback_state = session_check
                    .resolve_branch_universal_state(session_check.active_leaf_id.as_deref());
                return Ok((session_check, fallback_state, 0));
            }
        }
        let target = catalog
            .sessions
            .get_mut(session_id)
            .ok_or_else(|| {
                AppError::NotFound(format!("Theater session '{session_id}' not found"))
            })?;
        target.ensure_story_tree();

        let mut latest_state = target.resolve_branch_universal_state(Some(resolved_leaf_id));
        let prev_state_for_offstage = if patch.is_some() && target.mind_journal.is_some() {
            Some(latest_state.clone())
        } else {
            None
        };
        let mut applied_changes = 0usize;
        if let Some(p) = patch {
            let manual_rec = base_manual_rev
                .and_then(|_| snapshot_manual_universal_record(session_id, resolved_leaf_id));
            applied_changes = if let Some(base) = base_state {
                let guard = manual_rec
                    .as_ref()
                    .zip(base_manual_rev)
                    .map(|(rec, rev)| (rec, rev));
                apply_universal_state_patch_with_base_and_node(
                    &mut latest_state,
                    base,
                    p,
                    now_ts,
                    guard,
                    Some(resolved_leaf_id),
                )
            } else {
                apply_universal_state_patch_with_node(
                    &mut latest_state,
                    p,
                    now_ts,
                    Some(resolved_leaf_id),
                )
            };
            latest_state.last_analyzed_node_id = Some(resolved_leaf_id.to_string());
            if applied_changes > 0 || latest_state.last_updated_at.is_none() {
                latest_state.last_updated_at = Some(now_ts);
            }
            latest_state.last_error = None;
            if enable_if_unconfigured && target.universal_status_config.is_none() {
                target.universal_status_config = Some(TheaterUniversalStatusConfig {
                    enabled: true,
                    ..Default::default()
                });
            }
        } else {
            latest_state.last_error = last_error.clone();
        }
        target.set_branch_universal_state(resolved_leaf_id, latest_state.clone());

        if let Some(prev_state) = prev_state_for_offstage {
            let report = target.evaluate_story_time_offstage_agendas_for_node(
                resolved_leaf_id,
                &crate::domain::stage::OffstageNodeEvaluationOptions {
                    previous_state: Some(prev_state),
                    ..Default::default()
                },
            );
            if !report.visible_consequences.is_empty() {
                latest_state = target.resolve_branch_universal_state(Some(resolved_leaf_id));
            }
        }

        // Forward-propagate patch onto any descendant node that already has its own
        // `branch_universal_states` snapshot using base-snapshot conflict comparison so
        // newer turns or manual edits on descendants are NEVER clobbered while unconflicted
        // fields still merge cleanly and sibling branches stay 100% isolated.
        if let Some(p) = patch {
            if target.branch_universal_states.len() > 1 {
                for cid in target.descendant_ids_of(resolved_leaf_id) {
                    if let Some(desc_state) = target.branch_universal_states.get_mut(&cid) {
                        if let Some(base) = base_state {
                            let desc_manual_rec = base_manual_rev
                                .and_then(|_| snapshot_manual_universal_record(session_id, &cid));
                            let desc_guard = desc_manual_rec
                                .as_ref()
                                .zip(base_manual_rev)
                                .map(|(rec, rev)| (rec, rev));
                            let _ = apply_universal_state_patch_with_base_and_node(
                                desc_state,
                                base,
                                p,
                                now_ts,
                                desc_guard,
                                Some(resolved_leaf_id),
                            );
                        } else {
                            let _ = apply_universal_state_patch_with_node(
                                desc_state,
                                p,
                                now_ts,
                                Some(resolved_leaf_id),
                            );
                        }
                        desc_state.last_error = None;
                    }
                }
            }
        }

        target.updated_at = Utc::now().to_rfc3339();
        let cloned = target.clone();
        self.save_single_session(&mut catalog, session_id)?;
        Ok((cloned, latest_state, applied_changes))
    }

    /// Evaluate offstage autonomous agendas for `node_id` using the branch's previous vs current
    /// `TheaterUniversalWorldState` (story time, location, scene reunion, manual-mode flag, and
    /// script-owned variable keys). Persists any emitted mind deltas and visible world consequences.
    pub fn evaluate_story_time_offstage_agendas_for_node(
        &self,
        session_id: &str,
        node_id: &str,
        options: &crate::domain::stage::OffstageNodeEvaluationOptions,
    ) -> Result<crate::domain::stage::OffstageSettlementReport> {
        let mut catalog = self.lock_catalog();
        let report = {
            let target = catalog
                .sessions
                .get_mut(session_id)
                .ok_or_else(|| {
                    AppError::NotFound(format!("Theater session '{session_id}' not found"))
                })?;
            target.ensure_story_tree();
            let report = target.evaluate_story_time_offstage_agendas_for_node(node_id, options);
            if !report.emitted_deltas.is_empty() || !report.visible_consequences.is_empty() {
                target.updated_at = Utc::now().to_rfc3339();
            }
            report
        };
        if !report.emitted_deltas.is_empty() || !report.visible_consequences.is_empty() {
            self.save_single_session(&mut catalog, session_id)?;
        }
        Ok(report)
    }

    /// Collect incremental active-branch turns after `last_analyzed_node_id`, run the
    /// resilient streaming sidecar LLM to produce a compact `TheaterUniversalStatePatch`,
    /// apply it non-destructively to the locked target branch node, persist, and emit
    /// `universal_state_updated` (`"running"` -> `"done"` / `"error"`).
    pub async fn run_universal_status_for_node(
        &self,
        session_id: &str,
        target_node_id: Option<&str>,
        config: &RuntimeConfig,
        event_bus: &EventBus,
    ) -> Result<Value> {
        self.run_universal_status_for_node_inner(
            session_id,
            target_node_id,
            true,
            config,
            event_bus,
        )
        .await
    }

    async fn run_universal_status_for_node_inner(
        &self,
        session_id: &str,
        target_node_id: Option<&str>,
        allow_rescan_same_leaf: bool,
        config: &RuntimeConfig,
        event_bus: &EventBus,
    ) -> Result<Value> {
        {
            let mut active = self
                .analyzing_universal_sessions
                .lock()
                .unwrap_or_else(|e| e.into_inner());
            if !active.insert(session_id.to_string()) {
                return Err(AppError::Other("当前篇章正在推演通用世界状态，请稍候。".into()));
            }
        }
        struct UniversalGuard<'a> {
            set: &'a Mutex<std::collections::HashSet<String>>,
            id: String,
        }
        impl Drop for UniversalGuard<'_> {
            fn drop(&mut self) {
                let mut active = self.set.lock().unwrap_or_else(|e| e.into_inner());
                active.remove(&self.id);
            }
        }
        let _guard = UniversalGuard {
            set: &self.analyzing_universal_sessions,
            id: session_id.to_string(),
        };

        let (
            session,
            card,
            persona,
            preset_framing,
            worldbooks,
            leaf_id,
            status_cfg,
            current_state,
            launch_manual_rev,
        ) = {
            let mut catalog = self.lock_catalog();
            let launch_manual_rev = current_manual_universal_rev();
            let (leaf_id, current_state, status_cfg, session_clone) = {
                let mut session = catalog
                    .sessions
                    .get_cloned(session_id)
                    .ok_or_else(|| {
                        AppError::NotFound(format!("Theater session '{session_id}' not found"))
                    })?;
                session.ensure_story_tree();
                let leaf_id = target_node_id
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(ToOwned::to_owned)
                    .or_else(|| session.active_leaf_id.clone());
                let current_state = session.resolve_branch_universal_state(leaf_id.as_deref());
                let status_cfg = session
                    .universal_status_config
                    .clone()
                    .unwrap_or_default();
                (leaf_id, current_state, status_cfg, session)
            };
            let card = catalog
                .cards
                .get_cloned(&session_clone.card_id)
                .ok_or_else(|| AppError::NotFound("Theater card missing".into()))?;
            let persona = resolve_effective_persona(&catalog, Some(&session_clone));
            let preset_framing =
                resolve_sidecar_preset_framing(&catalog, &session_clone, &card, &persona);
            let worldbooks = collect_active_worldbooks(&catalog, &session_clone, Some(&card));
            (
                session_clone,
                card,
                persona,
                preset_framing,
                worldbooks,
                leaf_id,
                status_cfg,
                current_state,
                launch_manual_rev,
            )
        };

        let branch_nodes = session.path_node_refs(leaf_id.as_deref());
        if branch_nodes.is_empty() {
            return Err(AppError::Parse("当前篇章尚无可供采集世界状态的剧情节点。".into()));
        }
        let resolved_leaf_id = leaf_id.unwrap_or_else(|| branch_nodes.last().unwrap().id.clone());
        let source_fingerprint = story_node_content_fingerprint(&session, &resolved_leaf_id);

        // When manually triggered on an already-analyzed leaf, re-scan recent window so
        // manual "更新状态" always refreshes cleanly.
        let raw_bookmark = current_state.last_analyzed_node_id.as_deref();
        let effective_bookmark =
            if allow_rescan_same_leaf && raw_bookmark == Some(resolved_leaf_id.as_str()) {
                None
            } else {
                raw_bookmark
            };

        let incremental_turns = collect_universal_incremental_turns(
            &branch_nodes,
            effective_bookmark,
            &card.name,
            &persona.name,
        );
        if incremental_turns.is_empty() {
            return Ok(json!({
                "ok": true,
                "session": serialize_session_for_ipc(&session)?,
                "worldState": current_state,
                "appliedChanges": 0,
            }));
        }

        let (client, primary_provider, model_name) =
            match Self::resolve_universal_status_client_and_model(&session, &status_cfg, config) {
                Ok(triple) => triple,
                Err(err) => {
                    let msg = err.to_string();
                    let _ = self.persist_universal_state_patch(
                        session_id,
                        &resolved_leaf_id,
                        Some(&current_state),
                        source_fingerprint,
                        Some(launch_manual_rev),
                        None,
                        unix_now_secs(),
                        Some(msg.clone()),
                        false,
                    );
                    emit_universal_state_event(
                        event_bus,
                        session_id,
                        "error",
                        Some(&resolved_leaf_id),
                        Some(&msg),
                    );
                    return Err(err);
                }
            };

        emit_universal_state_event(
            event_bus,
            session_id,
            "running",
            Some(&resolved_leaf_id),
            None,
        );

        let resolved_theme = resolve_card_theme(&status_cfg, &card, &worldbooks);
        let mut messages = build_universal_state_messages(
            resolved_theme,
            &card,
            &persona,
            &current_state,
            &incremental_turns,
        );
        apply_sidecar_preset_framing(&mut messages, &preset_framing);
        let mut sampling = crate::domain::stage::SamplingParams::default();
        sampling.temperature = Some(0.25);
        sampling.max_tokens = Some(2400);

        let clean_text = match Self::invoke_universal_status_llm(
            &session,
            config,
            &client,
            &primary_provider,
            &model_name,
            &messages,
            &sampling,
        )
        .await
        {
            Ok(text) => text,
            Err(err) => {
                let msg = err.to_string();
                let _ = self.persist_universal_state_patch(
                    session_id,
                    &resolved_leaf_id,
                    Some(&current_state),
                    source_fingerprint,
                    Some(launch_manual_rev),
                    None,
                    unix_now_secs(),
                    Some(msg.clone()),
                    false,
                );
                emit_universal_state_event(
                    event_bus,
                    session_id,
                    "error",
                    Some(&resolved_leaf_id),
                    Some(&msg),
                );
                return Err(err);
            }
        };

        let patch = match parse_universal_state_patch(&clean_text) {
            Ok(p) => p,
            Err(err_msg) => {
                let _ = self.persist_universal_state_patch(
                    session_id,
                    &resolved_leaf_id,
                    Some(&current_state),
                    source_fingerprint,
                    Some(launch_manual_rev),
                    None,
                    unix_now_secs(),
                    Some(err_msg.clone()),
                    false,
                );
                emit_universal_state_event(
                    event_bus,
                    session_id,
                    "error",
                    Some(&resolved_leaf_id),
                    Some(&err_msg),
                );
                return Err(AppError::Parse(err_msg));
            }
        };

        let now_ts = unix_now_secs();
        let (updated_session, persisted_state, applied_changes) = self
            .persist_universal_state_patch(
                session_id,
                &resolved_leaf_id,
                Some(&current_state),
                source_fingerprint,
                Some(launch_manual_rev),
                Some(&patch),
                now_ts,
                None,
                allow_rescan_same_leaf,
            )?;

        emit_universal_state_event(
            event_bus,
            session_id,
            "done",
            Some(&resolved_leaf_id),
            None,
        );

        Ok(json!({
            "ok": true,
            "session": serialize_session_for_ipc(&updated_session)?,
            "worldState": persisted_state,
            "appliedChanges": applied_changes,
        }))
    }

    /// Fire-and-forget post-turn background Universal World State refresh serialized
    /// through a bounded per-session FIFO queue (`pending_universal_refresh_nodes`) so
    /// rapid consecutive turns never drop updates.
    pub(super) fn spawn_post_turn_universal_status_refresh(
        self: &Arc<Self>,
        updated_session: &TheaterSession,
        turn_id: &str,
        config: &RuntimeConfig,
        event_bus: &EventBus,
    ) {
        let Some(cfg) = updated_session.universal_status_config.as_ref() else {
            return;
        };
        if !cfg.enabled || cfg.update_mode != TheaterUniversalStatusUpdateMode::Sidecar {
            return;
        }

        let should_spawn = {
            let mut queues = self
                .pending_universal_refresh_nodes
                .lock()
                .unwrap_or_else(|e| e.into_inner());
            memory_ops::enqueue_pending_memory_refresh(
                &mut queues,
                &updated_session.id,
                turn_id,
                PENDING_UNIVERSAL_REFRESH_CAP,
            )
        };
        if !should_spawn {
            return;
        }

        let mgr = Arc::clone(self);
        let sid = updated_session.id.clone();
        let rt_cfg = config.clone();
        let bus = event_bus.clone();
        tokio::spawn(async move {
            struct DrainerPanicGuard<'a> {
                queues:
                    &'a Mutex<std::collections::HashMap<String, std::collections::VecDeque<String>>>,
                session_id: String,
                armed: bool,
            }
            impl Drop for DrainerPanicGuard<'_> {
                fn drop(&mut self) {
                    if self.armed {
                        let mut map = self.queues.lock().unwrap_or_else(|e| e.into_inner());
                        map.remove(&self.session_id);
                    }
                }
            }

            let mut guard = DrainerPanicGuard {
                queues: &mgr.pending_universal_refresh_nodes,
                session_id: sid.clone(),
                armed: true,
            };

            loop {
                let next_tid = {
                    let mut queues = mgr
                        .pending_universal_refresh_nodes
                        .lock()
                        .unwrap_or_else(|e| e.into_inner());
                    memory_ops::pop_next_pending_memory_refresh(&mut queues, &sid)
                };
                let Some(next_tid) = next_tid else {
                    guard.armed = false;
                    break;
                };

                if !mgr.session_has_story_node(&sid, &next_tid) {
                    continue;
                }

                // Wait briefly if a manual universal status run is in-flight for this session
                // rather than dropping this queued turn.
                for _ in 0..300 {
                    let busy = mgr
                        .analyzing_universal_sessions
                        .lock()
                        .unwrap_or_else(|e| e.into_inner())
                        .contains(&sid);
                    if !busy {
                        break;
                    }
                    tokio::time::sleep(std::time::Duration::from_millis(200)).await;
                }

                if !mgr.session_has_story_node(&sid, &next_tid) {
                    continue;
                }

                if let Err(err) = mgr
                    .run_universal_status_for_node_inner(&sid, Some(&next_tid), false, &rt_cfg, &bus)
                    .await
                {
                    tracing::warn!(
                        session_id = %sid,
                        turn_id = %next_tid,
                        "Background universal world state refresh failed: {err}"
                    );
                }
            }
        });
    }
}

fn resolve_journal_actor_id_for_universal_char(
    journal: &crate::domain::stage::TheaterMindJournal,
    ch: &TheaterUniversalCharacterState,
) -> String {
    let id_key = normalize_ontology_npc_key(&ch.id);
    let name_key = normalize_ontology_npc_key(&ch.name);
    for actor in &journal.actors {
        let a_id = normalize_ontology_npc_key(&actor.actor_id);
        let a_name = normalize_ontology_npc_key(&actor.canonical_name);
        if (!id_key.is_empty() && (a_id == id_key || a_name == id_key))
            || (!name_key.is_empty() && (a_id == name_key || a_name == name_key))
            || actor.aliases.iter().any(|al| {
                let ak = normalize_ontology_npc_key(al);
                !ak.is_empty() && (ak == id_key || ak == name_key)
            })
        {
            return actor.actor_id.clone();
        }
    }
    if !ch.id.trim().is_empty() {
        ch.id.trim().to_string()
    } else {
        ch.name.trim().to_string()
    }
}

fn extract_node_stat_data(node: &TheaterStoryNode) -> Option<&serde_json::Value> {
    node.stage_turn.stat_data.as_ref().or(node.stat_data.as_ref())
}

fn resolve_stat_data_story_time_on_path(nodes: &[&TheaterStoryNode]) -> Option<String> {
    nodes
        .iter()
        .rev()
        .filter_map(|n| extract_node_stat_data(n))
        .find_map(crate::service::performance::prompt_assembler::extract_story_time_label_from_stat_data)
}

fn extract_location_label_from_stat_data(stat_data: &serde_json::Value) -> Option<String> {
    fn scalar_str(v: &serde_json::Value) -> Option<String> {
        match v {
            serde_json::Value::String(s) => {
                let t = s.trim();
                (!t.is_empty()).then(|| t.to_string())
            }
            serde_json::Value::Array(arr) => arr.first().and_then(scalar_str),
            _ => None,
        }
    }
    fn from_map(map: &serde_json::Map<String, serde_json::Value>) -> Option<String> {
        [
            "当前地点",
            "地点",
            "当前位置",
            "位置",
            "所在地",
            "场景",
            "current_location",
            "currentLocation",
            "location",
            "Location",
            "place",
            "Place",
        ]
        .iter()
        .find_map(|k| map.get(*k).and_then(scalar_str))
        .map(|s| s.chars().take(48).collect())
    }
    let obj = stat_data.as_object()?;
    for container_key in [
        "世界", "world", "World", "场景", "scene", "Scene", "位置", "地点", "location",
        "Location", "系统", "system", "状态", "status", "环境",
    ] {
        if let Some(sub) = obj.get(container_key).and_then(serde_json::Value::as_object) {
            if let Some(loc) = from_map(sub) {
                return Some(loc);
            }
        }
    }
    from_map(obj)
}

fn resolve_stat_data_location_on_path(nodes: &[&TheaterStoryNode]) -> Option<String> {
    nodes
        .iter()
        .rev()
        .filter_map(|n| extract_node_stat_data(n))
        .find_map(extract_location_label_from_stat_data)
}

fn extract_present_actor_ids_from_stat_data(
    journal: &crate::domain::stage::TheaterMindJournal,
    stat_data: &serde_json::Value,
) -> Vec<String> {
    fn collect_names_from_val(v: &serde_json::Value, out: &mut Vec<String>) {
        match v {
            serde_json::Value::String(s) => {
                for part in s.split(|c: char| matches!(c, ',' | '，' | '、' | ';' | '；' | '/')) {
                    let t = part.trim();
                    if !t.is_empty() {
                        out.push(t.to_string());
                    }
                }
            }
            serde_json::Value::Array(arr) => {
                for item in arr {
                    collect_names_from_val(item, out);
                }
            }
            _ => {}
        }
    }
    fn scan_map(map: &serde_json::Map<String, serde_json::Value>, out: &mut Vec<String>) {
        for key in [
            "在场角色",
            "在场人物",
            "同行角色",
            "present_characters",
            "presentCharacters",
            "present_actors",
            "presentActors",
        ] {
            if let Some(val) = map.get(key) {
                collect_names_from_val(val, out);
            }
        }
        for (k, v) in map {
            if let Some(sub) = v.as_object() {
                let is_present = sub
                    .get("present")
                    .or_else(|| sub.get("在场"))
                    .and_then(serde_json::Value::as_bool);
                if is_present == Some(true) {
                    let display = sub
                        .get("name")
                        .or_else(|| sub.get("名称"))
                        .or_else(|| sub.get("姓名"))
                        .and_then(serde_json::Value::as_str)
                        .map(str::trim)
                        .filter(|s| !s.is_empty())
                        .unwrap_or(k.as_str());
                    out.push(display.to_string());
                }
            }
        }
    }

    let mut names = Vec::new();
    if let Some(obj) = stat_data.as_object() {
        scan_map(obj, &mut names);
        for container_key in [
            "世界", "world", "World", "场景", "scene", "Scene", "角色", "人物", "characters",
            "Characters", "状态", "status",
        ] {
            if let Some(sub) = obj.get(container_key).and_then(serde_json::Value::as_object) {
                scan_map(sub, &mut names);
            }
        }
    }

    let mut actor_ids = Vec::new();
    for raw_name in names {
        let key = normalize_ontology_npc_key(&raw_name);
        if key.is_empty() {
            continue;
        }
        if let Some(actor) = journal.actors.iter().find(|a| {
            normalize_ontology_npc_key(&a.actor_id) == key
                || normalize_ontology_npc_key(&a.canonical_name) == key
                || a.aliases.iter().any(|al| normalize_ontology_npc_key(al) == key)
        }) {
            if !actor_ids.iter().any(|x| x == &actor.actor_id) {
                actor_ids.push(actor.actor_id.clone());
            }
        }
    }
    actor_ids
}

fn resolve_stat_data_present_actors_on_path(
    journal: &crate::domain::stage::TheaterMindJournal,
    nodes: &[&TheaterStoryNode],
) -> Vec<String> {
    nodes
        .iter()
        .rev()
        .filter_map(|n| extract_node_stat_data(n))
        .map(|sd| extract_present_actor_ids_from_stat_data(journal, sd))
        .find(|ids| !ids.is_empty())
        .unwrap_or_default()
}

/// Inspects previous vs current branch world state (from `TheaterUniversalWorldState` or
/// MVU / card-native `stat_data` when Universal Status is off) and delegates to
/// `domain::stage::evaluate_offstage_agendas` when `session.mind_journal` is present.
///
/// Strictly a no-op when `session.mind_journal` is `None` or when `universal_status_config`
/// is in `TheaterUniversalStatusUpdateMode::Manual`.
pub(crate) fn evaluate_story_time_offstage_agendas_for_node(
    session: &mut TheaterSession,
    node_id: &str,
    options: &crate::domain::stage::OffstageNodeEvaluationOptions,
) -> crate::domain::stage::OffstageSettlementReport {
    use crate::domain::stage::{
        compare_story_time_labels, evaluate_offstage_agendas, replay_mind_journal_for_path,
        OffstageEvaluationContext, OffstageSettlementReport, OffstageTriggerKind,
        TheaterMindAgendaStatus,
    };

    if session.mind_journal.is_none() {
        return OffstageSettlementReport {
            node_id: node_id.to_string(),
            skipped_reason: Some("no_mind_journal".into()),
            ..Default::default()
        };
    }

    let manual_world_state_mode = session
        .universal_status_config
        .as_ref()
        .is_some_and(|cfg| cfg.update_mode == TheaterUniversalStatusUpdateMode::Manual);

    let path_nodes = session.path_node_refs(Some(node_id));
    let mut ancestor_node_ids: Vec<String> = path_nodes.iter().map(|n| n.id.clone()).collect();
    if ancestor_node_ids.is_empty() && !node_id.trim().is_empty() {
        ancestor_node_ids.push(node_id.to_string());
    }

    let ancestor_only_nodes: &[&TheaterStoryNode] = if path_nodes.len() >= 2 {
        &path_nodes[..path_nodes.len() - 1]
    } else {
        &[]
    };

    let parent_node_id = if path_nodes.len() >= 2 {
        Some(path_nodes[path_nodes.len() - 2].id.clone())
    } else {
        None
    };

    let current_state = session.resolve_branch_universal_state(Some(node_id));
    let previous_state = options.previous_state.clone().unwrap_or_else(|| {
        parent_node_id
            .as_deref()
            .map(|pid| session.resolve_branch_universal_state(Some(pid)))
            .unwrap_or_default()
    });

    let branch_vars = session.resolve_branch_variables(Some(node_id));
    let mut script_owned_keys = options.script_owned_keys.clone();
    for (k, v) in &branch_vars {
        let val = v.trim();
        if val.is_empty() || val.eq_ignore_ascii_case("false") || val == "0" {
            continue;
        }
        if let Some(rest) = k
            .strip_prefix("script_agenda:")
            .or_else(|| k.strip_prefix("script_owned:"))
        {
            let trimmed = rest.trim();
            if !trimmed.is_empty() && !script_owned_keys.iter().any(|x| x == trimmed) {
                script_owned_keys.push(trimmed.to_string());
            }
        }
    }

    let mut triggers = Vec::new();

    // 1. Reliable story-time crossing trigger (universal_state first, MVU stat_data fallback;
    //    never fabricates minutes for vague labels).
    let curr_time_owned = if !current_state.scene.time_label.trim().is_empty() {
        current_state.scene.time_label.trim().to_string()
    } else {
        resolve_stat_data_story_time_on_path(&path_nodes).unwrap_or_default()
    };
    let prev_time_owned = if !previous_state.scene.time_label.trim().is_empty() {
        previous_state.scene.time_label.trim().to_string()
    } else {
        resolve_stat_data_story_time_on_path(ancestor_only_nodes).unwrap_or_default()
    };
    let prev_time = prev_time_owned.trim();
    let curr_time = curr_time_owned.trim();
    if !curr_time.is_empty() && curr_time != prev_time {
        let elapsed_story_minutes = if !prev_time.is_empty() {
            compare_story_time_labels(prev_time, curr_time).exact_minutes
        } else {
            None
        };
        triggers.push(OffstageTriggerKind::StoryTimeCrossed {
            previous_story_time: (!prev_time.is_empty()).then(|| prev_time.to_string()),
            current_story_time: curr_time.to_string(),
            elapsed_story_minutes,
        });
    }

    // 2. Present actors & scene reunion trigger.
    let (present_actor_ids, player_present, reunion_actors) = {
        let journal_ref = session.mind_journal.as_ref().unwrap();
        let mut present_ids = Vec::new();
        let mut newly_reunited = Vec::new();
        if !current_state.characters.is_empty() {
            for ch in &current_state.characters {
                if !ch.present {
                    continue;
                }
                let actor_id = resolve_journal_actor_id_for_universal_char(journal_ref, ch);
                if !actor_id.is_empty() && !present_ids.iter().any(|x| x == &actor_id) {
                    present_ids.push(actor_id.clone());
                }
                let was_absent = previous_state.characters.iter().any(|prev_c| {
                    !prev_c.present
                        && ((!ch.id.trim().is_empty()
                            && prev_c.id.eq_ignore_ascii_case(ch.id.trim()))
                            || (!ch.name.trim().is_empty()
                                && prev_c.name.eq_ignore_ascii_case(ch.name.trim())))
                });
                if was_absent
                    && !actor_id.is_empty()
                    && !newly_reunited.iter().any(|x| x == &actor_id)
                {
                    newly_reunited.push(actor_id);
                }
            }
        } else {
            present_ids = resolve_stat_data_present_actors_on_path(journal_ref, &path_nodes);
            if !present_ids.is_empty() {
                let prev_present_ids =
                    resolve_stat_data_present_actors_on_path(journal_ref, ancestor_only_nodes);
                if !prev_present_ids.is_empty() {
                    for pid in &present_ids {
                        if !prev_present_ids.iter().any(|x| x == pid) {
                            newly_reunited.push(pid.clone());
                        }
                    }
                }
            }
        }

        let player_present = if let Some(override_flag) = options.player_present_override {
            override_flag
        } else {
            // Player is considered present with offstage agendas when an active agenda's owner
            // is marked `present: true` in the current scene.
            let views =
                replay_mind_journal_for_path(journal_ref, &ancestor_node_ids, None, true);
            views.iter().any(|v| {
                v.agendas.iter().any(|a| {
                    !matches!(
                        a.status,
                        TheaterMindAgendaStatus::Outcome | TheaterMindAgendaStatus::Cancelled
                    ) && present_ids.iter().any(|pid| pid == &a.owner_id)
                })
            })
        };

        (present_ids, player_present, newly_reunited)
    };

    let curr_loc_owned = if !current_state.scene.current_location_name.trim().is_empty() {
        current_state.scene.current_location_name.trim().to_string()
    } else {
        resolve_stat_data_location_on_path(&path_nodes).unwrap_or_default()
    };
    let prev_loc_owned = if !previous_state.scene.current_location_name.trim().is_empty() {
        previous_state.scene.current_location_name.trim().to_string()
    } else {
        resolve_stat_data_location_on_path(ancestor_only_nodes).unwrap_or_default()
    };
    let prev_loc = prev_loc_owned.trim();
    let curr_loc = curr_loc_owned.trim();
    let scene_entered = !curr_loc.is_empty() && curr_loc != prev_loc;
    if !curr_loc.is_empty()
        && (!reunion_actors.is_empty() || (scene_entered && !present_actor_ids.is_empty()))
    {
        let actor_ids = if !reunion_actors.is_empty() {
            reunion_actors.clone()
        } else {
            present_actor_ids.clone()
        };
        triggers.push(OffstageTriggerKind::SceneReunion {
            actor_ids,
            location: curr_loc.to_string(),
        });
    }

    // 3. Commitment / resource change triggers & real `NewsDelivered` propagation when
    //    previously recorded offstage consequences, disclosed outcomes, or epistemic updates
    //    cross into a present actor's scene.
    let mut news_seen_keys: std::collections::HashSet<(String, String)> =
        std::collections::HashSet::new();
    let mut news_triggers: Vec<OffstageTriggerKind> = Vec::new();
    let mut push_news_trigger = |sender: String, recipient: String, detail: String, reliable: bool| {
        let s = sender.trim();
        let r = recipient.trim();
        let d = detail.trim();
        if r.is_empty() || d.is_empty() {
            return;
        }
        let dedup_key = (
            crate::domain::stage::canonical_news_evidence_key(d),
            normalize_ontology_npc_key(r),
        );
        if news_seen_keys.insert(dedup_key) {
            news_triggers.push(OffstageTriggerKind::NewsDelivered {
                sender: if s.is_empty() {
                    "scene_event".to_string()
                } else {
                    s.to_string()
                },
                recipient: r.to_string(),
                detail: d.to_string(),
                reliable,
            });
        }
    };

    for curr_cmt in &current_state.commitments {
        let prev_cmt = previous_state
            .commitments
            .iter()
            .find(|p| !curr_cmt.id.trim().is_empty() && p.id.eq_ignore_ascii_case(&curr_cmt.id));
        let changed = match prev_cmt {
            Some(p) => {
                p.status != curr_cmt.status || p.status_note.trim() != curr_cmt.status_note.trim()
            }
            None => false,
        };
        if changed {
            triggers.push(OffstageTriggerKind::ResourceChanged {
                resource_key: curr_cmt.id.clone(),
                summary: format!("{}（{}）", curr_cmt.title, curr_cmt.status.tag_zh()),
            });
        }
        // If an actor newly became Informed / PartiallyInformed of a commitment on this node,
        // propagate the exact disclosed `known_detail` via `NewsDelivered`.
        for ep in &curr_cmt.epistemic {
            if matches!(ep.level, TheaterAwarenessLevel::Unaware) {
                continue;
            }
            let detail = ep.known_detail.trim();
            if detail.is_empty() {
                continue;
            }
            let was_already_informed = prev_cmt.is_some_and(|p| {
                p.epistemic.iter().any(|pe| {
                    pe.actor.trim().eq_ignore_ascii_case(ep.actor.trim())
                        && !matches!(pe.level, TheaterAwarenessLevel::Unaware)
                        && pe.known_detail.trim().eq_ignore_ascii_case(detail)
                })
            });
            if !was_already_informed {
                let sender = if !ep.source.trim().is_empty() {
                    ep.source.trim().to_string()
                } else {
                    curr_cmt.title.trim().to_string()
                };
                push_news_trigger(
                    sender,
                    ep.actor.clone(),
                    detail.to_string(),
                    ep.level == TheaterAwarenessLevel::Known,
                );
            }
        }
    }

    // Emit `NewsDelivered` when previously recorded offstage observable messages/events
    // (`offstage_evt:*` or newly arrived scene events) cross into a present actor's scene.
    if !present_actor_ids.is_empty() {
        let newly_present_targets: &[String] = if !reunion_actors.is_empty() {
            &reunion_actors
        } else {
            &present_actor_ids
        };
        for ev in &current_state.scene.recent_events {
            let summary = ev.summary.trim();
            if summary.is_empty() {
                continue;
            }
            let is_offstage_evt = ev.id.starts_with("offstage_evt:");
            let is_new_evt = !previous_state.scene.recent_events.iter().any(|pe| {
                (!ev.id.trim().is_empty() && pe.id == ev.id)
                    || pe.summary.trim().eq_ignore_ascii_case(summary)
            });
            let matches_curr_loc = !curr_loc.is_empty()
                && !ev.location_name.trim().is_empty()
                && ev.location_name.trim().eq_ignore_ascii_case(curr_loc);
            let crosses_into_scene = (is_offstage_evt && (matches_curr_loc || !reunion_actors.is_empty() || scene_entered))
                || (is_new_evt && matches_curr_loc && !ev.participants.is_empty());
            if !crosses_into_scene {
                continue;
            }
            let sender = ev
                .participants
                .first()
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| {
                    if !ev.location_name.trim().is_empty() {
                        ev.location_name.trim().to_string()
                    } else {
                        "offstage_news".to_string()
                    }
                });
            let recipients: &[String] = if is_new_evt {
                &present_actor_ids
            } else {
                newly_present_targets
            };
            for recipient in recipients {
                push_news_trigger(sender.clone(), recipient.clone(), summary.to_string(), true);
            }
        }

        // Propagate previously settled offstage `Outcome` agendas whose `disclosed_to` names
        // a present actor (or `"all"` / `"public"`) when that actor enters/reunites in scene.
        if !reunion_actors.is_empty() || scene_entered {
            if let Some(journal_ref) = session.mind_journal.as_ref() {
                let views =
                    replay_mind_journal_for_path(journal_ref, &ancestor_node_ids, None, false);
                for view in &views {
                    for agenda in &view.agendas {
                        if agenda.status != TheaterMindAgendaStatus::Outcome
                            || agenda.disclosed_to.is_empty()
                        {
                            continue;
                        }
                        let detail = agenda
                            .outcome_ref
                            .as_deref()
                            .map(str::trim)
                            .filter(|s| !s.is_empty())
                            .unwrap_or_else(|| agenda.intent.trim());
                        if detail.is_empty() {
                            continue;
                        }
                        let is_public = agenda.disclosed_to.iter().any(|d| {
                            let low = d.trim().to_ascii_lowercase();
                            matches!(low.as_str(), "all" | "public" | "everyone" | "公开" | "众人")
                        });
                        for actor_id in newly_present_targets {
                            if actor_id == &agenda.owner_id {
                                continue;
                            }
                            let actor_key = normalize_ontology_npc_key(actor_id);
                            let targeted = is_public
                                || agenda
                                    .disclosed_to
                                    .iter()
                                    .any(|d| normalize_ontology_npc_key(d) == actor_key);
                            if targeted {
                                push_news_trigger(
                                    agenda.owner_id.clone(),
                                    actor_id.clone(),
                                    detail.to_string(),
                                    true,
                                );
                            }
                        }
                    }
                }
            }
        }
    }

    triggers.extend(news_triggers);
    triggers.extend(options.extra_triggers.iter().cloned());

    // 4. Collect extinguished obligation tags from Lean Phase 5B deterministic resource ledger
    //    so settled/fulfilled obligations immediately cancel dependent offstage collection agendas.
    let extinguished_obligation_tags: Vec<String> = session
        .resource_ledger
        .as_ref()
        .and_then(|journal| {
            crate::domain::stage::replay_resource_ledger_for_path(journal, &ancestor_node_ids).ok()
        })
        .map(|ledger_state| {
            let (_rule_ids, agenda_tags) =
                crate::domain::stage::collect_extinguished_rule_and_agenda_ids(&ledger_state);
            agenda_tags
        })
        .unwrap_or_default();

    let ctx = OffstageEvaluationContext {
        node_id: node_id.to_string(),
        manual_world_state_mode,
        script_owned_keys,
        triggers,
        present_actor_ids,
        player_present,
        interrupted_agenda_ids: options.interrupted_agenda_ids.clone(),
        extinguished_obligation_tags,
    };

    let report = {
        let journal = session.mind_journal.as_mut().unwrap();
        evaluate_offstage_agendas(journal, &ancestor_node_ids, &ctx)
    };

    // Apply ONLY observable physical consequences back to branch universal world state
    // when Universal Status is enabled or already tracked on this session.
    let has_universal_world_state = session
        .universal_status_config
        .as_ref()
        .is_some_and(|cfg| cfg.enabled)
        || !session.branch_universal_states.is_empty();
    if has_universal_world_state && !report.visible_consequences.is_empty() {
        let mut updated_state = current_state;
        let mut mutated_world = false;
        for vc in &report.visible_consequences {
            let evt_id = format!("offstage_evt:{}", vc.settled_key);
            let exists = updated_state.scene.recent_events.iter().any(|ev| {
                ev.id == evt_id
                    || ev
                        .summary
                        .trim()
                        .eq_ignore_ascii_case(vc.observable_summary.trim())
            });
            if !exists {
                updated_state.scene.recent_events.push(TheaterUniversalEventRecord {
                    id: evt_id,
                    time_label: updated_state.scene.time_label.clone(),
                    location_name: vc
                        .location_hint
                        .clone()
                        .unwrap_or_else(|| updated_state.scene.current_location_name.clone()),
                    summary: vc.observable_summary.clone(),
                    participants: Vec::new(),
                });
                mutated_world = true;
            }
            if let Some(loc_hint) = vc.location_hint.as_deref() {
                if let Some(idx) = find_location_index_local(
                    &updated_state.locations,
                    Some(loc_hint),
                    Some(loc_hint),
                ) {
                    if push_unique_ci_local(
                        &mut updated_state.locations[idx].persistent_details,
                        &vc.observable_summary,
                    ) {
                        mutated_world = true;
                    }
                }
            }
        }
        if updated_state.scene.recent_events.len() > MAX_UNIVERSAL_RECENT_EVENTS {
            let excess = updated_state.scene.recent_events.len() - MAX_UNIVERSAL_RECENT_EVENTS;
            updated_state.scene.recent_events.drain(..excess);
        }
        if mutated_world {
            updated_state.last_updated_at = Some(unix_now_secs());
            session.set_branch_universal_state(node_id, updated_state);
        }
    }

    report
}

/// Evaluate due offstage autonomous agendas on turn commit (normal, regenerate, continue, or
/// MVU `stat_data` update), decoupled from Universal Status sidecar.
///
/// Short-circuits immediately with zero overhead when `session.mind_journal` is `None`.
pub(super) fn evaluate_offstage_agendas_on_turn_commit(
    session: &mut TheaterSession,
    node_id: &str,
) -> Option<crate::domain::stage::OffstageSettlementReport> {
    evaluate_offstage_agendas_on_turn_commit_with_prev_stat_data(session, node_id, None)
}

/// Variant of `evaluate_offstage_agendas_on_turn_commit` for in-place node updates (`continue`
/// or `update_node_stat_data`) that provides `previous_stat_data` as fallback previous story
/// time / location when the node has no ancestor story time.
pub(super) fn evaluate_offstage_agendas_on_turn_commit_with_prev_stat_data(
    session: &mut TheaterSession,
    node_id: &str,
    previous_stat_data: Option<&serde_json::Value>,
) -> Option<crate::domain::stage::OffstageSettlementReport> {
    if session.mind_journal.is_none() {
        return None;
    }

    let mut options = crate::domain::stage::OffstageNodeEvaluationOptions::default();
    if let Some(prev_sd) = previous_stat_data {
        let path_nodes = session.path_node_refs(Some(node_id));
        let ancestor_only_nodes: &[&TheaterStoryNode] = if path_nodes.len() >= 2 {
            &path_nodes[..path_nodes.len() - 1]
        } else {
            &[]
        };
        let has_ancestor_time = resolve_stat_data_story_time_on_path(ancestor_only_nodes).is_some();
        let prev_time = (!has_ancestor_time)
            .then(|| {
                crate::service::performance::prompt_assembler::extract_story_time_label_from_stat_data(
                    prev_sd,
                )
            })
            .flatten();
        let has_ancestor_loc = resolve_stat_data_location_on_path(ancestor_only_nodes).is_some();
        let prev_loc = (!has_ancestor_loc)
            .then(|| extract_location_label_from_stat_data(prev_sd))
            .flatten();
        if prev_time.is_some() || prev_loc.is_some() {
            let mut prev_ws = ancestor_only_nodes
                .last()
                .map(|p| session.resolve_branch_universal_state(Some(&p.id)))
                .unwrap_or_default();
            if prev_ws.scene.time_label.trim().is_empty() {
                if let Some(t) = prev_time {
                    prev_ws.scene.time_label = t;
                }
            }
            if prev_ws.scene.current_location_name.trim().is_empty() {
                if let Some(l) = prev_loc {
                    prev_ws.scene.current_location_name = l;
                }
            }
            options.previous_state = Some(prev_ws);
        }
    }

    Some(evaluate_story_time_offstage_agendas_for_node(
        session, node_id, &options,
    ))
}

impl TheaterSession {
    /// Evaluate offstage autonomous agendas on this session's branch at `node_id`.
    /// No-op when `self.mind_journal` is `None` or manual world-state mode is enabled.
    pub fn evaluate_story_time_offstage_agendas_for_node(
        &mut self,
        node_id: &str,
        options: &crate::domain::stage::OffstageNodeEvaluationOptions,
    ) -> crate::domain::stage::OffstageSettlementReport {
        evaluate_story_time_offstage_agendas_for_node(self, node_id, options)
    }
}

#[cfg(test)]
mod runtime_tests {
    use super::*;

    #[test]
    fn offstage_hook_is_noop_without_journal_and_respects_manual_mode() {
        let tmp = std::env::temp_dir().join(format!(
            "elaina_offstage_hook_{}_{}",
            std::process::id(),
            Utc::now().timestamp_nanos_opt().unwrap_or(0)
        ));
        let mgr = TheaterManager::new(&tmp);
        let mut sess = mgr
            .create_session(BUILTIN_ELAINA_CARD_ID, None, None)
            .expect("create session");
        let leaf_id = sess.active_leaf_id.clone().unwrap_or_else(|| "__root__".into());

        // 1. No mind_journal -> strict no-op.
        let rep_no_journal = sess.evaluate_story_time_offstage_agendas_for_node(
            &leaf_id,
            &crate::domain::stage::OffstageNodeEvaluationOptions::default(),
        );
        assert_eq!(rep_no_journal.skipped_reason.as_deref(), Some("no_mind_journal"));
        assert!(rep_no_journal.settled.is_empty());

        // 2. With mind_journal + manual mode -> skipped with "manual_mode", zero mutations.
        sess.universal_status_config = Some(TheaterUniversalStatusConfig {
            enabled: true,
            update_mode: TheaterUniversalStatusUpdateMode::Manual,
            ..Default::default()
        });
        sess.mind_journal = Some(crate::domain::stage::TheaterMindJournal::default());
        let rep_manual = sess.evaluate_story_time_offstage_agendas_for_node(
            &leaf_id,
            &crate::domain::stage::OffstageNodeEvaluationOptions::default(),
        );
        assert_eq!(rep_manual.skipped_reason.as_deref(), Some("manual_mode"));
        assert!(rep_manual.settled.is_empty());

        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn mvu_turn_commit_evaluates_and_settles_offstage_agendas_without_universal_status() {
        use crate::domain::stage::{
            replay_mind_journal_for_path, TheaterMindActorRef, TheaterMindAgendaStatus,
            TheaterMindDelta, TheaterMindDeltaOp, TheaterMindJournal,
            THEATER_MIND_JOURNAL_SCHEMA_VERSION,
        };

        let tmp = std::env::temp_dir().join(format!(
            "elaina_offstage_mvu_commit_{}_{}",
            std::process::id(),
            Utc::now().timestamp_nanos_opt().unwrap_or(0)
        ));
        let mgr = TheaterManager::new(&tmp);
        let mut sess = mgr
            .create_session(BUILTIN_ELAINA_CARD_ID, None, None)
            .expect("create session");
        sess.ensure_story_tree();

        // Confirm Universal Status sidecar is OFF.
        assert!(sess.universal_status_config.is_none());
        assert!(sess.branch_universal_states.is_empty());

        // Short-circuit with zero overhead when `mind_journal` is `None`.
        let root_id = sess.active_leaf_id.clone().expect("root leaf id");
        assert!(evaluate_offstage_agendas_on_turn_commit(&mut sess, &root_id).is_none());

        // Attach MVU stat_data with story time "18:00" on root node.
        let stat_1800 = json!({
            "世界": {
                "时间": "18:00",
                "地点": "老街面馆"
            }
        });
        if let Some(root) = sess.story_nodes.iter_mut().find(|n| n.id == root_id) {
            root.stat_data = Some(stat_1800.clone());
            root.stage_turn.stat_data = Some(stat_1800);
        }

        // Seed four-element mind_journal with a due offstage agenda (2h deadline).
        sess.mind_journal = Some(TheaterMindJournal {
            schema_version: THEATER_MIND_JOURNAL_SCHEMA_VERSION,
            actors: vec![TheaterMindActorRef {
                actor_id: "actor_shopkeeper".into(),
                author_entity_id: None,
                canonical_name: "面馆老板".into(),
                aliases: vec!["老陈".into()],
                source: "card".into(),
                first_seen_node_id: Some(root_id.clone()),
            }],
            deltas: vec![TheaterMindDelta {
                id: "d_mvu_seed_close".into(),
                node_id: root_id.clone(),
                actor_id: "actor_shopkeeper".into(),
                base_revision: 0,
                revision: 1,
                ops: vec![TheaterMindDeltaOp::SuggestAction {
                    agenda_id: "agenda_mvu_shop_close".into(),
                    target_ids: vec!["loc_noodle_shop".into()],
                    intent: "两小时后准时打烊收摊".into(),
                    preconditions: vec![
                        "rule:story_time_deadline".into(),
                        "rule:player_absent".into(),
                        "observable:老街面馆卷帘门已经降下，门前挂着已打烊木牌".into(),
                    ],
                    authority: "world_rule".into(),
                    time_window: Some("18:00-20:00".into()),
                    story_deadline: Some("2小时".into()),
                    status: TheaterMindAgendaStatus::Intent,
                    evidence_ids: vec![],
                    disclosed_to: vec![],
                }],
                request_id: "req_mvu_seed_close".into(),
                origin: "director".into(),
                source_fingerprint: None,
                created_at: 100,
            }],
            revision: 1,
            ..Default::default()
        });

        // Commit a child MVU turn advancing story time across the 2h deadline (18:00 -> 20:30).
        let stat_2030 = json!({
            "世界": {
                "时间": "20:30",
                "地点": "青石客栈"
            }
        });
        let mut child_node = sess.story_nodes[0].clone();
        child_node.id = "mvu_turn_1".into();
        child_node.parent_id = Some(root_id.clone());
        child_node.stage_turn.id = "mvu_turn_1".into();
        child_node.stat_data = Some(stat_2030.clone());
        child_node.stage_turn.stat_data = Some(stat_2030);
        sess.story_nodes.push(child_node);
        sess.active_leaf_id = Some("mvu_turn_1".into());

        // First commit evaluation settles the due offstage agenda without Universal Status.
        let report_1 = evaluate_offstage_agendas_on_turn_commit(&mut sess, "mvu_turn_1")
            .expect("should evaluate when mind_journal is present");
        assert_eq!(report_1.settled.len(), 1, "expected 1 settled agenda, got {:?}", report_1);
        assert_eq!(report_1.settled[0].agenda_id, "agenda_mvu_shop_close");
        assert_eq!(report_1.settled[0].status, TheaterMindAgendaStatus::Outcome);
        assert!(
            sess.branch_universal_states.is_empty(),
            "Universal Status is OFF, should not synthesize branch_universal_states"
        );

        let journal_after_1 = sess.mind_journal.as_ref().expect("mind_journal present");
        let settled_keys_count = journal_after_1.settled_agenda_keys.len();
        let deltas_count = journal_after_1.deltas.len();
        assert_eq!(settled_keys_count, 1);

        let replayed = replay_mind_journal_for_path(
            journal_after_1,
            &[root_id.clone(), "mvu_turn_1".into()],
            None,
            true,
        );
        let settled_agenda = replayed
            .iter()
            .flat_map(|v| v.agendas.iter())
            .find(|a| a.id == "agenda_mvu_shop_close")
            .expect("agenda present on replayed path");
        assert_eq!(settled_agenda.status, TheaterMindAgendaStatus::Outcome);

        // Second evaluation on the same node is strictly idempotent (never double-settles).
        let report_2 = evaluate_offstage_agendas_on_turn_commit(&mut sess, "mvu_turn_1")
            .expect("should return idempotent report");
        assert!(report_2.settled.is_empty());
        let journal_after_2 = sess.mind_journal.as_ref().expect("mind_journal present");
        assert_eq!(journal_after_2.settled_agenda_keys.len(), settled_keys_count);
        assert_eq!(journal_after_2.deltas.len(), deltas_count);

        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn universal_status_config_persists_per_card_and_projects_at_d2_when_enabled() {
        let tmp = std::env::temp_dir().join(format!(
            "elaina_univ_rt_test_{}_{}",
            std::process::id(),
            Utc::now().timestamp_nanos_opt().unwrap_or(0)
        ));
        let mgr = TheaterManager::new(&tmp);
        let sess = mgr
            .create_session(BUILTIN_ELAINA_CARD_ID, None, None)
            .expect("create session");
        assert!(sess.universal_status_config.is_none());

        let card = mgr
            .lock_catalog()
            .cards
            .get_cloned(BUILTIN_ELAINA_CARD_ID)
            .expect("builtin card");

        // Disabled / unset -> 0 lorebook hits (zero KV-cache impact).
        assert!(
            build_universal_state_lorebook_hits(&sess, &card, &[], sess.active_leaf_id.as_deref())
                .is_empty()
        );

        // Enable + save world state override on active branch.
        let mut ws = TheaterUniversalWorldState::default();
        let patch = parse_universal_state_patch(
            r#"{
                "scene": { "timeLabel": "黄昏", "currentLocationId": "loc_inn", "currentLocationName": "旅馆大厅" },
                "locations": [{ "id": "loc_inn", "name": "旅馆大厅", "kind": "room", "persistentDesc": "暖黄煤油灯照着木质吧台。" }],
                "characters": [{ "name": "伊蕾娜", "present": true, "outfitOuter": "黑色旅行长袍" }]
            }"#,
        )
        .unwrap();
        apply_universal_state_patch(&mut ws, &patch, 100);

        let updated = mgr
            .update_universal_status(
                &sess.id,
                Some(true),
                Some(TheaterUniversalTheme::Fantasy),
                Some(TheaterUniversalStatusUpdateMode::Sidecar),
                None,
                None,
                Some(true),
                Some(ws),
            )
            .expect("update universal status");

        let hits = build_universal_state_lorebook_hits(
            &updated,
            &card,
            &[],
            updated.active_leaf_id.as_deref(),
        );
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].hit.position, crate::domain::stage::LorebookPosition::AtDepth);
        assert_eq!(hits[0].hit.depth, 2);
        assert_eq!(hits[0].hit.order, 77);
        assert_eq!(hits[0].hit.role, PromptRole::System);
        assert!(hits[0].hit.content.contains("旅馆大厅"));
        assert!(hits[0].hit.content.contains("黑色旅行长袍"));

        // New session for the same card inherits saved `card_universal_status_prefs`.
        let sess2 = mgr
            .create_session(BUILTIN_ELAINA_CARD_ID, None, None)
            .expect("create second session");
        let inherited = sess2
            .universal_status_config
            .expect("should inherit card universal status pref");
        assert!(inherited.enabled);
        assert_eq!(inherited.theme, TheaterUniversalTheme::Fantasy);

        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn phase3b_manual_edit_and_3way_guard_protect_commitment_status_and_epistemic() {
        let tmp = std::env::temp_dir().join(format!(
            "elaina_p3b_3way_cmt_{}_{}",
            std::process::id(),
            Utc::now().timestamp_nanos_opt().unwrap_or(0)
        ));
        let mgr = TheaterManager::new(&tmp);
        let sess = mgr
            .create_session(BUILTIN_ELAINA_CARD_ID, None, None)
            .expect("create session");
        let leaf_id = sess.active_leaf_id.clone().unwrap();

        let mut initial = TheaterUniversalWorldState::default();
        let seed_patch = parse_universal_state_patch(
            r#"{
                "commitments": [{
                    "id": "cmt_watch",
                    "title": "天亮前归还银怀表",
                    "detail": "藏于书桌暗格",
                    "deadline": "天亮前",
                    "status": "active",
                    "parties": ["旅人", "角色A"],
                    "epistemicUpsert": [
                        { "actor": "角色A", "level": "known", "knownDetail": "藏于书桌暗格" },
                        { "actor": "角色B", "level": "partially_informed", "knownDetail": "天亮前归还期限", "blindSpot": "藏匿点" }
                    ]
                }]
            }"#,
        )
        .unwrap();
        apply_universal_state_patch_with_node(&mut initial, &seed_patch, 100, Some(&leaf_id));
        mgr.update_universal_status(
            &sess.id,
            Some(true),
            None,
            None,
            None,
            None,
            Some(true),
            Some(initial.clone()),
        )
        .unwrap();

        let launch_rev = current_manual_universal_rev();
        let base_state = initial.clone();

        // Manual edit changes commitment status to Postponed and clears B's epistemic view to Known.
        let mut manual_next = base_state.clone();
        manual_next.commitments[0].status = TheaterCommitmentStatus::Postponed;
        manual_next.commitments[0].deadline = "明日黄昏".into();
        manual_next.commitments[0].epistemic[1].level = TheaterAwarenessLevel::Known;
        manual_next.commitments[0].epistemic[1].blind_spot.clear();
        mgr.update_universal_status(
            &sess.id,
            None,
            None,
            None,
            None,
            None,
            None,
            Some(manual_next),
        )
        .unwrap();

        // Stale sidecar tries to revert status to Active, deadline to 午夜, and set B to Misled.
        let stale_patch = parse_universal_state_patch(
            r#"{
                "commitments": [{
                    "id": "cmt_watch",
                    "status": "active",
                    "deadline": "午夜",
                    "epistemicUpsert": [
                        { "actor": "角色B", "level": "misled", "knownDetail": "误以为携表潜逃" }
                    ]
                }]
            }"#,
        )
        .unwrap();

        let (_s, persisted, _changes) = mgr
            .persist_universal_state_patch(
                &sess.id,
                &leaf_id,
                Some(&base_state),
                None,
                Some(launch_rev),
                Some(&stale_patch),
                200,
                None,
                false,
            )
            .unwrap();

        assert_eq!(
            persisted.commitments[0].status,
            TheaterCommitmentStatus::Postponed
        );
        assert_eq!(persisted.commitments[0].deadline, "明日黄昏");
        let b_view = persisted.commitments[0]
            .epistemic
            .iter()
            .find(|e| e.actor == "角色B")
            .unwrap();
        assert_eq!(b_view.level, TheaterAwarenessLevel::Known);
        assert!(b_view.blind_spot.is_empty());

        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn perspective_mode_persists_inherits_and_switches_cleanly() {
        let tmp = std::env::temp_dir().join(format!(
            "elaina_univ_persp_{}_{}",
            std::process::id(),
            Utc::now().timestamp_nanos_opt().unwrap_or(0)
        ));
        let mgr = TheaterManager::new(&tmp);
        let sess = mgr
            .create_session(BUILTIN_ELAINA_CARD_ID, None, None)
            .expect("create session");

        let updated = mgr
            .update_universal_status_with_map_image(
                &sess.id,
                Some(true),
                None,
                None,
                None,
                None,
                Some(true),
                None,
                Some(TheaterNarrativePerspectiveMode::RestrictedPresent),
                None,
                None,
            )
            .expect("set restricted_present");
        assert_eq!(
            updated
                .universal_status_config
                .as_ref()
                .expect("config materialized")
                .perspective_mode,
            TheaterNarrativePerspectiveMode::RestrictedPresent
        );

        // Reloading from disk/catalog keeps RestrictedPresent and new sessions inherit card pref.
        let sess2 = mgr
            .create_session(BUILTIN_ELAINA_CARD_ID, None, None)
            .expect("create second session");
        assert_eq!(
            sess2
                .universal_status_config
                .as_ref()
                .expect("inherited config")
                .perspective_mode,
            TheaterNarrativePerspectiveMode::RestrictedPresent
        );

        // Switching back to Omniscient persists cleanly without touching other fields.
        let reverted = mgr
            .update_universal_status_with_map_image(
                &sess.id,
                None,
                None,
                None,
                None,
                None,
                None,
                None,
                Some(TheaterNarrativePerspectiveMode::Omniscient),
                None,
                None,
            )
            .expect("revert to omniscient");
        let reverted_cfg = reverted
            .universal_status_config
            .as_ref()
            .expect("config present");
        assert!(reverted_cfg.enabled);
        assert_eq!(
            reverted_cfg.perspective_mode,
            TheaterNarrativePerspectiveMode::Omniscient
        );

        let _ = std::fs::remove_dir_all(&tmp);
    }
}
