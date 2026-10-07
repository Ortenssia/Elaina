//! Text embedding adapters behind `interface::embedding`.
#[cfg(any(test, debug_assertions))]
pub mod fixture;
pub mod local_e5;
