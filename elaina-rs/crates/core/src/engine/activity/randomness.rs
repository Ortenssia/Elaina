//! Governed named random input for deterministic cartridge transitions.
//!
//! Cartridges request randomness by name; Stardust supplies the values through
//! this provider. The same named request in the same position of a replay
//! must return the same value, ensuring deterministic replay.

use std::collections::HashMap;

use crate::domain::activity::{RandomProvider, RandomResult};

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
