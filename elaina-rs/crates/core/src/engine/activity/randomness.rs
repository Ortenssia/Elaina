//! Governed named random input for deterministic cartridge transitions.
//!
//! Cartridges request randomness by name; Stardust supplies the values through
//! this provider. The same named request in the same position of a replay
//! must return the same value, ensuring deterministic replay.

use std::collections::HashMap;

use crate::domain::activity::RandomResult;

/// A source of named random values for an Activity instance.
///
/// Implementations can be backed by a CSPRNG (for live play) or a
/// fixed-value map (for deterministic replay and testing).
pub trait RandomProvider: Send + Sync {
    /// Request a random integer in `[0, max)` for the given name.
    fn random_int(&self, name: &str, max: u64) -> RandomResult;

    /// Request a shuffle permutation of N elements for the given name.
    fn random_permutation(&self, name: &str, n: usize) -> RandomResult;
}

// ---------------------------------------------------------------------------
// CSPRNG-backed provider (live play)
// ---------------------------------------------------------------------------

/// Cryptographically secure random provider for live play.
pub struct CsprngRandomProvider {
    rng: std::sync::Mutex<rand::rngs::StdRng>,
}

impl CsprngRandomProvider {
    pub fn new() -> Self {
        use rand::SeedableRng;
        Self {
            rng: std::sync::Mutex::new(rand::rngs::StdRng::from_entropy()),
        }
    }
}

impl Default for CsprngRandomProvider {
    fn default() -> Self {
        Self::new()
    }
}

impl RandomProvider for CsprngRandomProvider {
    fn random_int(&self, name: &str, max: u64) -> RandomResult {
        use rand::Rng;
        let mut rng = self.rng.lock().unwrap();
        let value = rng.gen_range(0..max);
        RandomResult::new(name, serde_json::json!(value))
    }

    fn random_permutation(&self, name: &str, n: usize) -> RandomResult {
        use rand::Rng;
        let mut rng = self.rng.lock().unwrap();
        let mut perm: Vec<usize> = (0..n).collect();
        for i in (1..n).rev() {
            let j = rng.gen_range(0..=i);
            perm.swap(i, j);
        }
        RandomResult::new(name, serde_json::to_value(perm).unwrap_or_default())
    }
}

// ---------------------------------------------------------------------------
// Deterministic (replay) provider
// ---------------------------------------------------------------------------

/// A fixed-value random provider for deterministic replay.
pub struct ReplayRandomProvider {
    results: HashMap<String, RandomResult>,
}

impl ReplayRandomProvider {
    pub fn new(results: Vec<RandomResult>) -> Self {
        let map: HashMap<String, RandomResult> =
            results.into_iter().map(|r| (r.name.clone(), r)).collect();
        Self { results: map }
    }
}

impl RandomProvider for ReplayRandomProvider {
    fn random_int(&self, name: &str, _max: u64) -> RandomResult {
        self.results
            .get(name)
            .cloned()
            .unwrap_or_else(|| panic!("ReplayRandomProvider: no result for '{}'", name))
    }

    fn random_permutation(&self, name: &str, _n: usize) -> RandomResult {
        self.results
            .get(name)
            .cloned()
            .unwrap_or_else(|| panic!("ReplayRandomProvider: no result for '{}'", name))
    }
}

// ---------------------------------------------------------------------------
// Seeded (test) provider
// ---------------------------------------------------------------------------

/// Deterministic provider using a simple LCG seeded from a u64.
pub struct SeededRandomProvider {
    state: std::sync::Mutex<u64>,
}

impl SeededRandomProvider {
    pub fn new(seed: u64) -> Self {
        Self {
            state: std::sync::Mutex::new(seed),
        }
    }
}

impl RandomProvider for SeededRandomProvider {
    fn random_int(&self, name: &str, max: u64) -> RandomResult {
        let mut state = self.state.lock().unwrap();
        *state = state
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        let value = *state % max;
        RandomResult::new(name, serde_json::json!(value))
    }

    fn random_permutation(&self, name: &str, n: usize) -> RandomResult {
        let mut state = self.state.lock().unwrap();
        let mut perm: Vec<usize> = (0..n).collect();
        for i in (1..n).rev() {
            *state = state
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            let j = (*state as usize) % (i + 1);
            perm.swap(i, j);
        }
        RandomResult::new(name, serde_json::to_value(perm).unwrap_or_default())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn csprng_produces_results() {
        let provider = CsprngRandomProvider::new();
        let r1 = provider.random_int("a", 1_000_000);
        let r2 = provider.random_int("a", 1_000_000);
        assert_eq!(r1.name, "a");
        assert_eq!(r2.name, "a");
    }

    #[test]
    fn replay_provider_returns_fixed_values() {
        let results = vec![RandomResult::new("dice", serde_json::json!(4))];
        let provider = ReplayRandomProvider::new(results);

        let r1 = provider.random_int("dice", 6);
        assert_eq!(r1.value, serde_json::json!(4));
    }

    #[test]
    fn seeded_provider_is_deterministic() {
        let p1 = SeededRandomProvider::new(42);
        let p2 = SeededRandomProvider::new(42);

        let results1: Vec<_> = (0..5)
            .map(|i| {
                p1.random_int(&format!("r{}", i), 100)
                    .value
                    .as_i64()
                    .unwrap()
            })
            .collect();
        let results2: Vec<_> = (0..5)
            .map(|i| {
                p2.random_int(&format!("r{}", i), 100)
                    .value
                    .as_i64()
                    .unwrap()
            })
            .collect();

        assert_eq!(results1, results2);
    }

    #[test]
    fn random_permutation_produces_correct_length() {
        let provider = SeededRandomProvider::new(1);
        let result = provider.random_permutation("shuffle", 10);
        let perm: Vec<usize> = serde_json::from_value(result.value).unwrap();
        assert_eq!(perm.len(), 10);
        let mut sorted = perm.clone();
        sorted.sort();
        let expected: Vec<usize> = (0..10).collect();
        assert_eq!(sorted, expected);
    }

    #[test]
    fn seeded_producer_same_seed_same_permutation() {
        let p1 = SeededRandomProvider::new(99);
        let p2 = SeededRandomProvider::new(99);
        let perm1: Vec<usize> =
            serde_json::from_value(p1.random_permutation("p", 5).value).unwrap();
        let perm2: Vec<usize> =
            serde_json::from_value(p2.random_permutation("p", 5).value).unwrap();
        assert_eq!(perm1, perm2);
    }
}
