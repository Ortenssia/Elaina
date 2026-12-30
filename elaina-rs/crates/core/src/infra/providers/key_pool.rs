use std::collections::{HashMap, HashSet};
use std::sync::{Arc, LazyLock, Mutex};
use std::time::{Duration, Instant};

use sha2::{Digest, Sha256};

use crate::infra::loader::config::ApiKeyRotationStrategy;

use super::openai_compat_client::protocol;

/// Number of consecutive quota-exhausted failures before an opt-in provider permanently
/// prunes the exhausted key from its persisted pool.
pub const DEFAULT_EXHAUSTED_KEY_PRUNE_THRESHOLD: u32 = 3;

/// Callback invoked when a key reaches the consecutive quota-exhaustion prune threshold.
/// Arguments: `(base_url, exhausted_key, redacted_reason, strike_count)`.
pub type KeyPruneHandler = Arc<dyn Fn(String, String, String, u32) + Send + Sync>;

#[derive(Default)]
struct KeyPoolState {
    rr_cursors: HashMap<String, usize>,
    cooldowns: HashMap<String, Instant>,
    quota_strikes: HashMap<String, u32>,
    pruned_keys: HashSet<String>,
    prune_handler: Option<KeyPruneHandler>,
}

static POOL_STATE: LazyLock<Mutex<KeyPoolState>> = LazyLock::new(|| Mutex::new(KeyPoolState::default()));

/// Registers the runtime persistence callback invoked whenever a key reaches the
/// consecutive quota-exhaustion threshold on an `auto_prune_exhausted_keys` provider.
pub fn register_key_prune_handler(handler: KeyPruneHandler) {
    let mut guard = POOL_STATE
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    guard.prune_handler = Some(handler);
}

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
    let mut pruned_tail: Vec<(usize, String)> = Vec::new();

    for offset in 0..keys.len() {
        let idx = (start + offset) % keys.len();
        let key = &keys[idx];
        let fp = key_fingerprint(base_url, key);
        if guard.pruned_keys.contains(&fp) {
            pruned_tail.push((idx + 1, key.clone()));
            continue;
        }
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
    // Only keep pruned keys at the tail if literally every key in a stale cached client was pruned.
    if healthy.is_empty() {
        healthy.extend(pruned_tail);
    }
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
    guard.quota_strikes.remove(&fp);
    guard.pruned_keys.remove(&fp);
}

/// Returns `true` when an HTTP failure explicitly indicates finite token/balance quota
/// exhaustion (as opposed to transient RPM/TPM rate limits or 5xx upstream overload).
pub fn is_quota_exhausted_error(status: Option<u16>, error_body: &str) -> bool {
    if !matches!(status, Some(402 | 403 | 429)) {
        return false;
    }
    let lower = error_body.to_ascii_lowercase();
    const QUOTA_MARKERS: &[&str] = &[
        "pre_consume_token_quota_failed",
        "token quota is not enough",
        "quota is not enough",
        "token remain quota",
        "remain quota",
        "insufficient_quota",
        "exceeded your current quota",
        "billing_hard_limit_reached",
        "insufficient balance",
        "balance is not enough",
        "out of credits",
        "credit balance is too low",
        "额度不足",
        "余额不足",
        "令牌额度已用尽",
        "额度已用尽",
    ];
    QUOTA_MARKERS.iter().any(|m| lower.contains(m))
}

/// Records one consecutive quota-exhausted failure for `(base_url, key)`.
/// Once strikes reach `threshold` (at least 1), marks the key pruned in memory and fires
/// any registered persistence handler outside the pool mutex.
/// Returns `(current_strikes, pruned_now)`.
pub fn record_quota_exhausted_strike(
    base_url: &str,
    key: &str,
    threshold: u32,
    redacted_reason: &str,
) -> (u32, bool) {
    let trimmed_key = key.trim();
    if trimmed_key.is_empty() {
        return (0, false);
    }
    let limit = threshold.max(1);
    let fp = key_fingerprint(base_url, trimmed_key);
    let (strikes, pruned_now, handler) = {
        let mut guard = POOL_STATE
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        if guard.pruned_keys.contains(&fp) {
            return (limit, false);
        }
        let entry = guard.quota_strikes.entry(fp.clone()).or_insert(0);
        *entry = entry.saturating_add(1);
        let count = *entry;
        if count >= limit {
            guard.quota_strikes.remove(&fp);
            guard.cooldowns.remove(&fp);
            guard.pruned_keys.insert(fp);
            (count, true, guard.prune_handler.clone())
        } else {
            (count, false, None)
        }
    };
    if pruned_now {
        if let Some(cb) = handler {
            cb(
                base_url.to_string(),
                trimmed_key.to_string(),
                redacted_reason.to_string(),
                strikes,
            );
        }
    }
    (strikes, pruned_now)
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
    guard.quota_strikes.clear();
    guard.pruned_keys.clear();
    guard.prune_handler = None;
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

    #[test]
    fn quota_exhaustion_classifier_matches_ortensia_and_ignores_transient_rate_limits() {
        let ortensia_err = r#"Streaming theater chat provider returned HTTP 403 Forbidden: {"error":{"message":"token quota is not enough, token remain quota: 🔥0.118550, need quota: 🔥0.650000","type":"new_api_error","param":"","code":"pre_consume_token_quota_failed"}}"#;
        assert!(is_quota_exhausted_error(Some(403), ortensia_err));
        assert!(is_quota_exhausted_error(
            Some(429),
            r#"{"error":{"code":"insufficient_quota","message":"You exceeded your current quota"}}"#
        ));
        assert!(is_quota_exhausted_error(Some(402), "账户余额不足"));

        // Transient rate limits & 5xx overload must NEVER trigger permanent key pruning.
        assert!(!is_quota_exhausted_error(
            Some(429),
            r#"{"error":{"code":"rate_limit_exceeded","message":"Too many requests per minute"}}"#
        ));
        assert!(!is_quota_exhausted_error(
            Some(503),
            "token quota is not enough"
        ));
        assert!(!is_quota_exhausted_error(
            Some(400),
            "token quota is not enough"
        ));
    }

    #[test]
    fn repeated_quota_strikes_prune_key_and_reset_on_success() {
        let url = "https://unit-test.prune.invalid/v1";
        clear_pool_state_for_test(url);

        let pruned_events: Arc<Mutex<Vec<(String, u32)>>> = Arc::new(Mutex::new(Vec::new()));
        let sink = Arc::clone(&pruned_events);
        register_key_prune_handler(Arc::new(move |_base, key, _reason, strikes| {
            sink.lock().unwrap().push((key, strikes));
        }));

        // Two strikes then success resets the counter cleanly.
        assert_eq!(
            record_quota_exhausted_strike(url, "sk-one", 3, "quota low"),
            (1, false)
        );
        assert_eq!(
            record_quota_exhausted_strike(url, "sk-one", 3, "quota low"),
            (2, false)
        );
        mark_key_succeeded(url, "sk-one");
        assert_eq!(
            record_quota_exhausted_strike(url, "sk-one", 3, "quota low"),
            (1, false)
        );
        assert_eq!(
            record_quota_exhausted_strike(url, "sk-one", 3, "quota low"),
            (2, false)
        );
        // Third consecutive strike triggers permanent prune and skips it in candidate order.
        assert_eq!(
            record_quota_exhausted_strike(url, "sk-one", 3, "pre_consume_token_quota_failed"),
            (3, true)
        );
        assert_eq!(
            pruned_events.lock().unwrap().as_slice(),
            &[("sk-one".to_string(), 3)]
        );

        let keys = vec!["sk-one".to_string(), "sk-two".to_string()];
        let candidates = ordered_candidates(url, &keys, ApiKeyRotationStrategy::Failover);
        assert_eq!(candidates, vec![(2, "sk-two".to_string())]);
    }
}
