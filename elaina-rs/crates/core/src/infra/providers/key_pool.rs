use std::collections::HashMap;
use std::sync::{LazyLock, Mutex};
use std::time::{Duration, Instant};

use sha2::{Digest, Sha256};

use crate::infra::loader::config::ApiKeyRotationStrategy;

use super::openai_compat_client::protocol;

#[derive(Default)]
struct KeyPoolState {
    rr_cursors: HashMap<String, usize>,
    cooldowns: HashMap<String, Instant>,
}

static POOL_STATE: LazyLock<Mutex<KeyPoolState>> = LazyLock::new(|| Mutex::new(KeyPoolState::default()));

fn normalized_pool_scope(base_url: &str) -> String {
    base_url.trim().trim_end_matches('/').to_ascii_lowercase()
}

fn key_fingerprint(base_url: &str, key: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(normalized_pool_scope(base_url).as_bytes());
    hasher.update(b"\n");
    hasher.update(key.trim().as_bytes());
    format!("{:x}", hasher.finalize())
}

/// Deduplicates and normalizes `[primary, ...extras]` into an ordered key pool.
pub fn normalize_key_pool(primary: &str, extras: &[String]) -> Vec<String> {
    let mut out = Vec::new();
    let mut push = |raw: &str| {
        let trimmed = raw.trim();
        if !trimmed.is_empty() && !out.iter().any(|existing: &String| existing == trimmed) {
            out.push(trimmed.to_string());
        }
    };
    push(primary);
    for key in extras {
        push(key);
    }
    out
}

/// Returns candidate `(original_1based_slot, key)` pairs ordered by strategy and health.
/// Healthy keys come first; keys currently in cooldown are placed at the tail ordered by
/// earliest expiry so requests still have a chance to recover when every key is cooling.
pub fn ordered_candidates(
    base_url: &str,
    keys: &[String],
    strategy: ApiKeyRotationStrategy,
) -> Vec<(usize, String)> {
    if keys.is_empty() {
        return vec![(1, String::new())];
    }
    if keys.len() == 1 {
        return vec![(1, keys[0].clone())];
    }

    let scope = normalized_pool_scope(base_url);
    let now = Instant::now();
    let mut guard = POOL_STATE
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());

    // Prune expired cooldowns lazily.
    guard.cooldowns.retain(|_, until| *until > now);

    let start = match strategy {
        ApiKeyRotationStrategy::Failover => 0,
        ApiKeyRotationStrategy::RoundRobin => {
            let cursor = guard.rr_cursors.entry(scope).or_insert(0);
            let idx = *cursor % keys.len();
            *cursor = cursor.wrapping_add(1);
            idx
        }
    };

    let mut healthy = Vec::with_capacity(keys.len());
    let mut cooling: Vec<(Instant, usize, String)> = Vec::new();

    for offset in 0..keys.len() {
        let idx = (start + offset) % keys.len();
        let key = &keys[idx];
        let fp = key_fingerprint(base_url, key);
        if let Some(&until) = guard.cooldowns.get(&fp) {
            if until > now {
                cooling.push((until, idx + 1, key.clone()));
                continue;
            }
        }
        healthy.push((idx + 1, key.clone()));
    }

    cooling.sort_by_key(|(until, _, _)| *until);
    healthy.extend(cooling.into_iter().map(|(_, slot, key)| (slot, key)));
    healthy
}

/// Whether an HTTP error status should trigger automatic rotation to the next key in the pool.
/// Deliberately excludes `400`/`404`/`422` (request/model errors) so bad prompts never burn
/// through every key in the pool.
pub fn is_key_failover_status(status: reqwest::StatusCode, allow_overload_503: bool) -> bool {
    matches!(status.as_u16(), 401 | 402 | 403 | 429)
        || (allow_overload_503
            && matches!(status.as_u16(), 502 | 503 | 504 | 520..=524 | 529))
}

pub fn cooldown_for_status(status: Option<u16>) -> Duration {
    match status {
        Some(429) => Duration::from_secs(60),
        Some(401 | 402 | 403) => Duration::from_secs(600),
        Some(502 | 503 | 504 | 520..=524 | 529) => Duration::from_secs(20),
        None => Duration::from_secs(300),
        _ => Duration::from_secs(30),
    }
}

pub fn mark_key_failed(base_url: &str, key: &str, status: Option<u16>) {
    if key.trim().is_empty() {
        return;
    }
    let fp = key_fingerprint(base_url, key);
    let until = Instant::now() + cooldown_for_status(status);
    let mut guard = POOL_STATE
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    guard.cooldowns.insert(fp, until);
}

pub fn mark_key_succeeded(base_url: &str, key: &str) {
    if key.trim().is_empty() {
        return;
    }
    let fp = key_fingerprint(base_url, key);
    let mut guard = POOL_STATE
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    guard.cooldowns.remove(&fp);
}

/// Redacts every key in the pool (plus any resolved dynamic secret such as a Vertex OAuth token).
pub fn redact_pool_secrets(text: &str, keys: &[String], extra_secret: Option<&str>) -> String {
    let mut out = text.to_string();
    for key in keys {
        if !key.trim().is_empty() {
            out = protocol::vertex_auth::redact_secrets(&out, key, None);
        }
    }
    if let Some(extra) = extra_secret {
        if !extra.trim().is_empty() {
            out = protocol::vertex_auth::redact_secrets(&out, extra, None);
        }
    }
    out
}

#[cfg(test)]
pub(crate) fn clear_pool_state_for_test(base_url: &str) {
    let scope = normalized_pool_scope(base_url);
    let mut guard = POOL_STATE
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    guard.rr_cursors.remove(&scope);
    guard.cooldowns.clear();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalize_key_pool_dedups_and_trims() {
        let pool = normalize_key_pool(
            "  sk-1  ",
            &[
                "".into(),
                "sk-2".into(),
                "sk-1".into(),
                "  sk-3 ".into(),
                "sk-2".into(),
            ],
        );
        assert_eq!(pool, vec!["sk-1", "sk-2", "sk-3"]);
    }

    #[test]
    fn failover_moves_cooled_key_to_tail_and_recovers_on_success() {
        let url = "https://unit-test.failover.invalid/v1";
        clear_pool_state_for_test(url);
        let keys = vec!["k1".to_string(), "k2".to_string(), "k3".to_string()];

        let first = ordered_candidates(url, &keys, ApiKeyRotationStrategy::Failover);
        assert_eq!(first[0], (1, "k1".to_string()));

        mark_key_failed(url, "k1", Some(429));
        let second = ordered_candidates(url, &keys, ApiKeyRotationStrategy::Failover);
        assert_eq!(second[0], (2, "k2".to_string()));
        assert_eq!(second[1], (3, "k3".to_string()));
        assert_eq!(second[2], (1, "k1".to_string()));

        mark_key_succeeded(url, "k1");
        let recovered = ordered_candidates(url, &keys, ApiKeyRotationStrategy::Failover);
        assert_eq!(recovered[0], (1, "k1".to_string()));
    }

    #[test]
    fn round_robin_advances_cursor_and_skips_cooled_keys() {
        let url = "https://unit-test.rr.invalid/v1";
        clear_pool_state_for_test(url);
        let keys = vec!["a".to_string(), "b".to_string(), "c".to_string()];

        assert_eq!(
            ordered_candidates(url, &keys, ApiKeyRotationStrategy::RoundRobin)[0].1,
            "a"
        );
        assert_eq!(
            ordered_candidates(url, &keys, ApiKeyRotationStrategy::RoundRobin)[0].1,
            "b"
        );
        mark_key_failed(url, "c", Some(401));
        let third = ordered_candidates(url, &keys, ApiKeyRotationStrategy::RoundRobin);
        assert_eq!(third[0].1, "a");
        assert_eq!(third[2].1, "c");
    }

    #[test]
    fn redact_pool_secrets_masks_all_keys_and_extra() {
        let keys = vec!["sk-secret-alpha".to_string(), "sk-secret-beta".to_string()];
        let msg = "failed with sk-secret-alpha and backup sk-secret-beta token ya29.live";
        let redacted = redact_pool_secrets(msg, &keys, Some("ya29.live"));
        assert!(!redacted.contains("sk-secret-alpha"));
        assert!(!redacted.contains("sk-secret-beta"));
        assert!(!redacted.contains("ya29.live"));
    }

    #[test]
    fn key_failover_status_covers_gateway_cloudflare_and_anthropic_overload() {
        for code in [401, 402, 403, 429, 502, 503, 504, 520, 521, 522, 523, 524, 529] {
            let status = reqwest::StatusCode::from_u16(code).unwrap();
            assert!(
                is_key_failover_status(status, true),
                "HTTP {code} should trigger key failover"
            );
        }
        // Bad prompt/model errors must never burn through the key pool.
        for code in [400, 404, 422, 500] {
            let status = reqwest::StatusCode::from_u16(code).unwrap();
            assert!(
                !is_key_failover_status(status, true),
                "HTTP {code} must not trigger key failover"
            );
        }
        // When overload failover is disabled, only auth/quota codes rotate.
        assert!(!is_key_failover_status(
            reqwest::StatusCode::from_u16(502).unwrap(),
            false
        ));
        assert!(!is_key_failover_status(
            reqwest::StatusCode::from_u16(529).unwrap(),
            false
        ));
        assert!(is_key_failover_status(
            reqwest::StatusCode::from_u16(429).unwrap(),
            false
        ));
    }
}
