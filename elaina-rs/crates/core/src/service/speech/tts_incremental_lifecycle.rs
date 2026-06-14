//! Provider lifecycle, routing, and bounded speech cache (Slice 7.3).
//!
//! This module is **additive**: it implements the bounded LRU/TTL/size speech
//! cache, the circuit-breaker health tracker, the hot/warm/cold model-lifecycle
//! policy engine, and the provider router. None of it touches the legacy
//! complete-WAV cache or provider adapters; Slice 7.5 retires the unbounded
//! legacy cache only after compatibility evidence closes.
//!
//! All logic is pure and IO-free; the runtime layers this on top of the
//! existing provider HTTP calls and disk cache directory. Every eviction,
//! circuit transition, and routing decision is unit-testable.

use std::collections::{HashMap, VecDeque};
use std::time::{Duration, Instant};

use crate::service::speech::tts_incremental::{
    ModelLifecyclePolicy, ModelState, ProviderHealth, SpeechCacheConfig, SpeechCacheMetrics,
};

// ---------------------------------------------------------------------------
// Bounded speech cache (LRU + size + TTL). Pure in-memory index; the runtime
// owns the actual file bytes.
// ---------------------------------------------------------------------------

/// A cache entry. `size_bytes` is the file size; `inserted` is when it was
/// added (for TTL).
#[derive(Debug, Clone)]
pub struct CacheEntry {
    pub key: String,
    pub size_bytes: u64,
    pub inserted: Instant,
    /// Full-output (false) vs segment (true).
    pub is_segment: bool,
}

/// A bounded LRU/TTL/size cache for speech artifacts. Pure index; the runtime
/// applies the returned evictions to the on-disk files.
#[derive(Debug, Clone)]
pub struct BoundedSpeechCache {
    config: SpeechCacheConfig,
    /// LRU order: front = least recently used.
    order: VecDeque<String>,
    entries: HashMap<String, CacheEntry>,
    total_bytes: u64,
    metrics: SpeechCacheMetrics,
}

impl BoundedSpeechCache {
    pub fn new(config: SpeechCacheConfig) -> Self {
        let is_segment = config.enable_segment_cache;
        let _ = is_segment;
        Self {
            config,
            order: VecDeque::new(),
            entries: HashMap::new(),
            total_bytes: 0,
            metrics: SpeechCacheMetrics::default(),
        }
    }

    /// Look up a key. Returns the entry and refreshes LRU position. Applies
    /// TTL expiry (returns None and schedules eviction for stale entries).
    pub fn get(&mut self, key: &str, now: Instant) -> Option<&CacheEntry> {
        if let Some(entry) = self.entries.get(key) {
            if self.is_expired(entry, now) {
                // TTL miss: do not return; the next insert/eviction pass
                // reclaims it. Counted as a miss here.
                self.metrics.misses += 1;
                return None;
            }
            // Refresh LRU.
            self.order.retain(|k| k != key);
            self.order.push_back(key.to_string());
            if entry.is_segment {
                self.metrics.hits_segment += 1;
            } else {
                self.metrics.hits_full_output += 1;
            }
            return Some(entry);
        }
        self.metrics.misses += 1;
        None
    }

    fn is_expired(&self, entry: &CacheEntry, now: Instant) -> bool {
        self.config.ttl_seconds > 0
            && now.duration_since(entry.inserted) > Duration::from_secs(self.config.ttl_seconds)
    }

    /// Insert an entry. Returns the list of keys to evict (the runtime deletes
    /// those files). Enforces max_files, max_bytes, and TTL on insert.
    pub fn insert(&mut self, entry: CacheEntry, now: Instant) -> Vec<String> {
        let key = entry.key.clone();
        let size = entry.size_bytes;
        let is_segment = entry.is_segment;

        // If the key already exists, remove the old entry first.
        if let Some(old) = self.entries.remove(&key) {
            self.order.retain(|k| k != key.as_str());
            self.total_bytes = self.total_bytes.saturating_sub(old.size_bytes);
        }

        self.entries.insert(key.clone(), entry);
        self.order.push_back(key.clone());
        self.total_bytes += size;
        if is_segment {
            self.metrics.files_segment += 1;
        } else {
            self.metrics.files_full_output += 1;
        }
        self.metrics.bytes = self.total_bytes;

        self.enforce_bounds(now)
    }

    /// Evict expired (TTL) entries plus overflow against max_files/max_bytes.
    /// Returns the keys the runtime should delete from disk.
    fn enforce_bounds(&mut self, now: Instant) -> Vec<String> {
        let mut evicted = Vec::new();

        // 1. TTL sweep.
        if self.config.ttl_seconds > 0 {
            let ttl = Duration::from_secs(self.config.ttl_seconds);
            let expired: Vec<String> = self
                .entries
                .iter()
                .filter(|(_, e)| now.duration_since(e.inserted) > ttl)
                .map(|(k, _)| k.clone())
                .collect();
            for k in expired {
                self.drop_entry(&k);
                evicted.push(k);
            }
        }

        // 2. max_files (0 = unlimited).
        if self.config.max_files > 0 {
            while (self.entries.len() as u32) > self.config.max_files {
                if let Some(k) = self.order.pop_front() {
                    self.drop_entry(&k);
                    evicted.push(k);
                } else {
                    break;
                }
            }
        }

        // 3. max_bytes (0 = unlimited).
        if self.config.max_bytes > 0 {
            while self.total_bytes > self.config.max_bytes {
                if let Some(k) = self.order.pop_front() {
                    self.drop_entry(&k);
                    evicted.push(k);
                } else {
                    break;
                }
            }
        }

        self.metrics.evictions += evicted.len() as u64;
        self.metrics.files_full_output =
            self.entries.values().filter(|e| !e.is_segment).count() as u32;
        self.metrics.files_segment = self.entries.values().filter(|e| e.is_segment).count() as u32;
        self.metrics.bytes = self.total_bytes;
        evicted
    }

    fn drop_entry(&mut self, key: &str) {
        if let Some(e) = self.entries.remove(key) {
            self.total_bytes = self.total_bytes.saturating_sub(e.size_bytes);
        }
    }

    /// Current metrics snapshot.
    pub fn metrics(&self) -> &SpeechCacheMetrics {
        &self.metrics
    }

    /// Current entry count.
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Total bytes currently cached.
    pub fn total_bytes(&self) -> u64 {
        self.total_bytes
    }
}

// ---------------------------------------------------------------------------
// Circuit-breaker health tracker.
// ---------------------------------------------------------------------------

/// Tracks per-provider consecutive failures and opens a circuit above a
/// threshold so the router routes around a known-unhealthy provider instead
/// of waiting for the full user-facing timeout.
#[derive(Debug, Clone)]
pub struct CircuitBreaker {
    /// Failures before the circuit opens.
    pub failure_threshold: u32,
    /// Cooldown before the circuit half-opens (allows a probe).
    pub cooldown: Duration,
    state: HashMap<String, CircuitState>,
}

#[derive(Debug, Clone, Copy)]
struct CircuitState {
    consecutive_failures: u32,
    opened_at: Option<Instant>,
    open: bool,
}

impl Default for CircuitBreaker {
    fn default() -> Self {
        Self {
            failure_threshold: 3,
            cooldown: Duration::from_secs(30),
            state: HashMap::new(),
        }
    }
}

impl CircuitBreaker {
    pub fn new(failure_threshold: u32, cooldown: Duration) -> Self {
        Self {
            failure_threshold,
            cooldown,
            state: HashMap::new(),
        }
    }

    /// Record a success; resets the provider's failure count and closes the
    /// circuit.
    pub fn record_success(&mut self, provider_id: &str) {
        self.state.insert(
            provider_id.to_string(),
            CircuitState {
                consecutive_failures: 0,
                opened_at: None,
                open: false,
            },
        );
    }

    /// Record a failure; opens the circuit above the threshold.
    pub fn record_failure(&mut self, provider_id: &str, now: Instant) {
        let entry = self
            .state
            .entry(provider_id.to_string())
            .or_insert(CircuitState {
                consecutive_failures: 0,
                opened_at: None,
                open: false,
            });
        entry.consecutive_failures += 1;
        if entry.consecutive_failures >= self.failure_threshold {
            entry.open = true;
            entry.opened_at = Some(now);
        }
    }

    /// Whether requests may be routed to the provider now. A circuit past its
    /// cooldown half-opens (returns true) so a probe can succeed/fail.
    pub fn allows(&mut self, provider_id: &str, now: Instant) -> bool {
        let Some(entry) = self.state.get_mut(provider_id) else {
            return true;
        };
        if !entry.open {
            return true;
        }
        // Half-open after cooldown.
        if let Some(opened) = entry.opened_at {
            if now.duration_since(opened) >= self.cooldown {
                return true;
            }
        }
        false
    }

    /// Snapshot a provider's health for diagnostics.
    pub fn health(&self, provider_id: &str, model_identity: &str) -> ProviderHealth {
        let entry = self.state.get(provider_id);
        let (consecutive_failures, circuit_open) = match entry {
            Some(e) => (e.consecutive_failures, e.open),
            None => (0, false),
        };
        let state = if circuit_open {
            ModelState::Failed
        } else if consecutive_failures > 0 {
            ModelState::Warm
        } else {
            ModelState::Hot
        };
        ProviderHealth {
            provider_id: provider_id.to_string(),
            model_identity: model_identity.to_string(),
            state,
            consecutive_failures,
            circuit_open,
        }
    }
}

// ---------------------------------------------------------------------------
// Hot/warm/cold model-lifecycle policy engine.
// ---------------------------------------------------------------------------

/// Decides model state transitions for a set of providers given which is the
/// selected primary and how recently each was used. Only the selected primary
/// is hot by default; backups follow their declared policy.
#[derive(Debug, Clone)]
pub struct ModelLifecycleEngine {
    /// Idle timeout before a hot model unloads.
    pub idle_timeout: Duration,
    /// Warm timeout before a warm model goes cold.
    pub warm_timeout: Duration,
}

impl Default for ModelLifecycleEngine {
    fn default() -> Self {
        Self {
            idle_timeout: Duration::from_secs(600),
            warm_timeout: Duration::from_secs(1800),
        }
    }
}

/// A provider's lifecycle observation at decision time.
#[derive(Debug, Clone)]
pub struct ProviderLifecycleObservation {
    pub provider_id: String,
    pub policy: ModelLifecyclePolicy,
    pub is_primary: bool,
    pub last_used: Instant,
}

impl ModelLifecycleEngine {
    /// Decide the model state for one provider.
    pub fn decide(&self, obs: &ProviderLifecycleObservation, now: Instant) -> ModelState {
        if obs.is_primary {
            return ModelState::Hot;
        }
        match obs.policy {
            ModelLifecyclePolicy::AlwaysHot => ModelState::Hot,
            ModelLifecyclePolicy::HotWithIdleUnload => {
                let idle = now.duration_since(obs.last_used);
                if idle >= self.warm_timeout {
                    ModelState::Cold
                } else if idle >= self.idle_timeout {
                    ModelState::Warm
                } else {
                    ModelState::Hot
                }
            }
            ModelLifecyclePolicy::ColdOnDemand => ModelState::Cold,
        }
    }
}

// ---------------------------------------------------------------------------
// Provider router.
// ---------------------------------------------------------------------------

/// Routes a request to the best provider given capability, health, and
/// circuit state. Falls back to the next provider if the primary's circuit is
/// open. Pure; the runtime applies the decision.
#[derive(Debug, Clone)]
pub struct ProviderRouter {
    /// Ordered preference: primary first, then fallbacks.
    pub preference: Vec<String>,
}

impl ProviderRouter {
    pub fn new(preference: Vec<String>) -> Self {
        Self { preference }
    }

    /// Pick the first provider whose circuit allows traffic. Returns None if
    /// every provider's circuit is open.
    pub fn route(&self, breaker: &mut CircuitBreaker, now: Instant) -> Option<String> {
        for provider_id in &self.preference {
            if breaker.allows(provider_id, now) {
                return Some(provider_id.clone());
            }
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(key: &str, size: u64, is_segment: bool, now: Instant) -> CacheEntry {
        CacheEntry {
            key: key.into(),
            size_bytes: size,
            inserted: now,
            is_segment,
        }
    }

    // ---- BoundedSpeechCache ----

    #[test]
    fn cache_insert_and_get_hits() {
        let mut cache = BoundedSpeechCache::new(SpeechCacheConfig {
            max_files: 10,
            max_bytes: 1024,
            ttl_seconds: 0,
            enable_segment_cache: false,
        });
        let now = Instant::now();
        let evicted = cache.insert(entry("k1", 100, false, now), now);
        assert!(evicted.is_empty());
        assert!(cache.get("k1", now).is_some());
        assert_eq!(cache.metrics().hits_full_output, 1);
        assert_eq!(cache.metrics().misses, 0);
    }

    #[test]
    fn cache_miss_on_unknown_key() {
        let mut cache = BoundedSpeechCache::new(SpeechCacheConfig::default());
        let now = Instant::now();
        assert!(cache.get("nope", now).is_none());
        assert_eq!(cache.metrics().misses, 1);
    }

    #[test]
    fn cache_enforces_max_files_lru_eviction() {
        let mut cache = BoundedSpeechCache::new(SpeechCacheConfig {
            max_files: 2,
            max_bytes: 0,
            ttl_seconds: 0,
            enable_segment_cache: false,
        });
        let now = Instant::now();
        cache.insert(entry("k1", 10, false, now), now);
        cache.insert(entry("k2", 10, false, now), now);
        // Touch k1 so k2 becomes LRU.
        cache.get("k1", now);
        let evicted = cache.insert(entry("k3", 10, false, now), now);
        assert_eq!(evicted, vec!["k2"]);
        assert_eq!(cache.len(), 2);
        assert!(cache.get("k1", now).is_some());
        assert!(cache.get("k3", now).is_some());
    }

    #[test]
    fn cache_enforces_max_bytes_eviction() {
        let mut cache = BoundedSpeechCache::new(SpeechCacheConfig {
            max_files: 0,
            max_bytes: 100,
            ttl_seconds: 0,
            enable_segment_cache: false,
        });
        let now = Instant::now();
        let ev = cache.insert(entry("k1", 60, false, now), now);
        assert!(ev.is_empty());
        let ev = cache.insert(entry("k2", 50, false, now), now);
        // 60 + 50 = 110 > 100 -> evict k1 (LRU).
        assert_eq!(ev, vec!["k1"]);
        assert!(cache.total_bytes() <= 100);
    }

    #[test]
    fn cache_ttl_expires_entries() {
        let mut cache = BoundedSpeechCache::new(SpeechCacheConfig {
            max_files: 10,
            max_bytes: 0,
            ttl_seconds: 1,
            enable_segment_cache: false,
        });
        let now = Instant::now();
        cache.insert(entry("k1", 10, false, now), now);
        // After TTL: get returns None and counts a miss.
        let later = now + Duration::from_secs(2);
        assert!(cache.get("k1", later).is_none());
        assert_eq!(cache.metrics().misses, 1);
    }

    #[test]
    fn cache_segment_entries_tracked_separately() {
        let mut cache = BoundedSpeechCache::new(SpeechCacheConfig {
            max_files: 10,
            max_bytes: 0,
            ttl_seconds: 0,
            enable_segment_cache: true,
        });
        let now = Instant::now();
        cache.insert(entry("full1", 10, false, now), now);
        cache.insert(entry("seg1", 10, true, now), now);
        assert_eq!(cache.metrics().files_full_output, 1);
        assert_eq!(cache.metrics().files_segment, 1);
    }

    // ---- CircuitBreaker ----

    #[test]
    fn breaker_opens_after_threshold_failures() {
        let mut b = CircuitBreaker::new(3, Duration::from_secs(30));
        let now = Instant::now();
        assert!(b.allows("p", now));
        b.record_failure("p", now);
        b.record_failure("p", now);
        assert!(b.allows("p", now)); // 2 < 3
        b.record_failure("p", now);
        assert!(!b.allows("p", now)); // circuit open
    }

    #[test]
    fn breaker_success_resets() {
        let mut b = CircuitBreaker::new(2, Duration::from_secs(30));
        let now = Instant::now();
        b.record_failure("p", now);
        b.record_success("p");
        assert!(b.allows("p", now));
        let h = b.health("p", "m");
        assert_eq!(h.state, ModelState::Hot);
        assert!(!h.circuit_open);
    }

    #[test]
    fn breaker_half_opens_after_cooldown() {
        let mut b = CircuitBreaker::new(1, Duration::from_millis(10));
        let now = Instant::now();
        b.record_failure("p", now);
        assert!(!b.allows("p", now));
        let later = now + Duration::from_millis(20);
        assert!(b.allows("p", later)); // half-open
    }

    // ---- ModelLifecycleEngine ----

    #[test]
    fn lifecycle_primary_always_hot() {
        let engine = ModelLifecycleEngine::default();
        let now = Instant::now();
        let obs = ProviderLifecycleObservation {
            provider_id: "p".into(),
            policy: ModelLifecyclePolicy::ColdOnDemand,
            is_primary: true,
            last_used: now - Duration::from_secs(9999),
        };
        assert_eq!(engine.decide(&obs, now), ModelState::Hot);
    }

    #[test]
    fn lifecycle_idle_unload_transitions_warm_then_cold() {
        let engine = ModelLifecycleEngine::default();
        let now = Instant::now();
        let obs = |idle: Duration| ProviderLifecycleObservation {
            provider_id: "p".into(),
            policy: ModelLifecyclePolicy::HotWithIdleUnload,
            is_primary: false,
            last_used: now - idle,
        };
        assert_eq!(
            engine.decide(&obs(Duration::from_secs(10)), now),
            ModelState::Hot
        );
        assert_eq!(
            engine.decide(&obs(engine.idle_timeout + Duration::from_secs(1)), now),
            ModelState::Warm
        );
        assert_eq!(
            engine.decide(&obs(engine.warm_timeout + Duration::from_secs(1)), now),
            ModelState::Cold
        );
    }

    // ---- ProviderRouter ----

    #[test]
    fn router_falls_back_when_primary_circuit_open() {
        let mut b = CircuitBreaker::new(1, Duration::from_secs(30));
        let now = Instant::now();
        b.record_failure("primary", now); // opens immediately (threshold 1)
        let router = ProviderRouter::new(vec!["primary".into(), "backup".into()]);
        assert_eq!(router.route(&mut b, now), Some("backup".into()));
    }

    #[test]
    fn router_returns_none_when_all_circuits_open() {
        let mut b = CircuitBreaker::new(1, Duration::from_secs(30));
        let now = Instant::now();
        b.record_failure("primary", now);
        b.record_failure("backup", now);
        let router = ProviderRouter::new(vec!["primary".into(), "backup".into()]);
        assert_eq!(router.route(&mut b, now), None);
    }
}
