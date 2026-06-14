//! Bundle error type.

use thiserror::Error;

pub type Result<T> = std::result::Result<T, BundleError>;

/// Errors produced by bundle compilation, validation, and loading.
#[derive(Debug, Error)]
pub enum BundleError {
    /// A required source asset (model_layout.json, a PNG layer, effects.json)
    /// was missing or unreadable.
    #[error("missing source asset `{what}` at {path}")]
    MissingSource { what: String, path: String },
    /// The source asset was present but malformed.
    #[error("invalid source asset `{what}`: {reason}")]
    InvalidSource { what: String, reason: String },
    /// A layer entry was missing a required field.
    #[error("layer `{name}` missing field `{field}`")]
    MissingLayerField { name: String, field: String },
    /// A texture atlas page reference could not be resolved relative to the
    /// bundle root.
    #[error("unresolved texture reference `{reference}`")]
    UnresolvedTexture { reference: String },
    /// The bundle schema version is incompatible with this build.
    #[error("incompatible bundle schema version: bundle={bundle:?} supported={supported:?}")]
    IncompatibleVersion {
        bundle: (u32, u32),
        supported: (u32, u32),
    },
    /// A declared optional expression capability is malformed.
    #[error("invalid optional capability `{capability}`: {reason}")]
    InvalidCapability { capability: String, reason: String },
    /// A JSON (de)serialization failure.
    #[error("json error: {0}")]
    Json(#[from] serde_json::Error),
    /// An IO failure while reading source assets.
    #[error("io error: {0}")]
    Io(#[from] std::io::Error),
}
