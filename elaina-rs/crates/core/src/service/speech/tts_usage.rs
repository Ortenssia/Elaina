use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use tokio::sync::{OwnedRwLockReadGuard, OwnedRwLockWriteGuard, RwLock};

use crate::infra::providers::local_tts::service::TTS_SERVICES;

/// The session gate separates synthesis/startup from activation and explicit
/// release. Provider gates let the reaper reclaim B while A is still speaking.
/// Always acquire the session gate before a provider gate; never reacquire the
/// session gate inside an existing session (including fallback and prewarm).
pub(super) struct TtsRuntimeUsage {
    pub gate: Arc<RwLock<()>>,
    providers: HashMap<&'static str, Arc<ProviderUsage>>,
}

struct ProviderUsage {
    gate: Arc<RwLock<()>>,
    last_activity: Mutex<Instant>,
}

pub(super) struct ProviderLease {
    _guard: OwnedRwLockReadGuard<()>,
    usage: Arc<ProviderUsage>,
}

impl Drop for ProviderLease {
    fn drop(&mut self) {
        // Update before releasing the read guard, so the reaper cannot observe
        // a completed request with its old quiet-time timestamp.
        *self
            .usage
            .last_activity
            .lock()
            .unwrap_or_else(|e| e.into_inner()) = Instant::now();
    }
}

impl TtsRuntimeUsage {
    pub fn new() -> Self {
        Self {
            gate: Arc::new(RwLock::new(())),
            providers: TTS_SERVICES
                .iter()
                .map(|spec| {
                    (
                        spec.id,
                        Arc::new(ProviderUsage {
                            gate: Arc::new(RwLock::new(())),
                            last_activity: Mutex::new(Instant::now()),
                        }),
                    )
                })
                .collect(),
        }
    }

    pub async fn acquire_provider(&self, provider: &str) -> crate::Result<ProviderLease> {
        let usage = self
            .providers
            .get(provider)
            .cloned()
            .ok_or_else(|| crate::AppError::NotFound(format!("TTS provider '{provider}'")))?;
        let guard = usage.gate.clone().read_owned().await;
        *usage
            .last_activity
            .lock()
            .unwrap_or_else(|e| e.into_inner()) = Instant::now();
        Ok(ProviderLease {
            _guard: guard,
            usage,
        })
    }

    /// Called with the session write guard held, protecting both the target
    /// and previous provider throughout activation, probing, and rollback.
    pub async fn acquire_all(&self) -> Vec<ProviderLease> {
        let mut leases = Vec::with_capacity(TTS_SERVICES.len());
        for spec in TTS_SERVICES {
            leases.push(
                self.acquire_provider(spec.id)
                    .await
                    .expect("registered TTS usage"),
            );
        }
        leases
    }

    /// No waiting: a busy provider must not block reclamation of another one.
    /// Keep the returned guard alive until the supervised stop completes.
    pub fn try_reclaim(
        &self,
        provider: &str,
        quiet_window: Duration,
    ) -> Option<(OwnedRwLockWriteGuard<()>, Duration)> {
        let usage = self.providers.get(provider)?;
        let guard = usage.gate.clone().try_write_owned().ok()?;
        let idle_for = usage
            .last_activity
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .elapsed();
        (idle_for >= quiet_window).then_some((guard, idle_for))
    }

    #[cfg(test)]
    pub fn age_provider(&self, provider: &str, idle_for: Duration) {
        *self.providers[provider].last_activity.lock().unwrap() = Instant::now() - idle_for;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn active_provider_does_not_keep_another_provider_resident() {
        let usage = TtsRuntimeUsage::new();
        let a = TTS_SERVICES[0].id;
        let b = TTS_SERVICES[1].id;
        let quiet_window = Duration::from_secs(600);
        usage.age_provider(b, quiet_window);
        let _session = usage.gate.clone().read_owned().await;
        let active_a = usage.acquire_provider(a).await.unwrap();
        // Even a long-running synthesis cannot expire while its lease is held.
        usage.age_provider(a, quiet_window);
        assert!(usage.try_reclaim(a, quiet_window).is_none());
        assert!(usage.try_reclaim(b, quiet_window).is_some());
        drop(active_a);
        assert!(usage.try_reclaim(a, quiet_window).is_none());
        usage.age_provider(a, quiet_window);
        assert!(usage.try_reclaim(a, quiet_window).is_some());
    }

    #[tokio::test]
    async fn activation_protects_both_engines_and_restarts_their_quiet_windows() {
        let usage = TtsRuntimeUsage::new();
        let _session = usage.gate.clone().write_owned().await;
        let leases = usage.acquire_all().await;
        for spec in TTS_SERVICES {
            usage.age_provider(spec.id, Duration::from_secs(600));
            assert!(usage
                .try_reclaim(spec.id, Duration::from_secs(600))
                .is_none());
        }
        drop(leases);
        for spec in TTS_SERVICES {
            assert!(usage
                .try_reclaim(spec.id, Duration::from_secs(600))
                .is_none());
        }
    }
}
