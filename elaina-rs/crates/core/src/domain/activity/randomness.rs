//! Provider-neutral named random input for deterministic Activity transitions.

use super::RandomResult;

/// A source of named random values for an Activity instance.
///
/// Implementations can be backed by a CSPRNG for live play or fixed values for
/// deterministic replay and testing.
pub trait RandomProvider: Send + Sync {
    /// Request a random integer in `[0, max)` for the given name.
    fn random_int(&self, name: &str, max: u64) -> RandomResult;

    /// Request a shuffle permutation of `n` elements for the given name.
    fn random_permutation(&self, name: &str, n: usize) -> RandomResult;
}
