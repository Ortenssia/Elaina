//! Open versioned character render bundle.
//!
//! This crate owns the renderer bundle contract: a typed, versioned, validated
//! artifact produced deterministically from PSD/cache-v3 source assets. The
//! bundle is the runtime representation the renderer consumes; the source
//! `model_layout.json` + PNG layers + `effects.json` remain the authoring
//! source of truth and stay inspectable.
//!
//! Design invariants (mirrors the planning record):
//! - All resource references are **relative** to the approved bundle root.
//!   The bundle never contains absolute or workspace paths.
//! - Bundle generation is **deterministic**: the same source produces the same
//!   bundle byte-for-byte (modulo canonical JSON serialization).
//! - The v1 schema supports **sprite nodes** from the first release. Optional
//!   mesh, bone, mask, constraint, parameter-graph, and physics node contracts
//!   are **declared** so later slices can implement them without changing the
//!   base format; a sprite-only bundle must behave identically without them.
//! - Unsupported optional capabilities **degrade visibly** rather than fail.
//!
//! See:
//! - `Docs/programs/NATIVE_REALTIME_RENDERER_EXECUTION_PLAN.md`
//!   (Slice 3, Character Render Asset Strategy)
//! - `Docs/reference/RENDERER_DEPENDENCY_POLICY.md`

pub mod compiler;
pub mod error;
pub mod expression;
pub mod schema;
pub mod validator;

pub use compiler::{compile_cache_v3, load_and_compile, serialize_bundle, CacheV3Source};
pub use error::{BundleError, Result};
pub use schema::{
    BlendMode, BundleManifest, CharacterRenderBundle, HitMask, LayerNode, NodeId, NodeKind,
    OptionalExpression, ParameterDefinition, Pivot, SceneNode, SchemaVersion, TextureAtlasPage,
    SCHEMA_VERSION,
};
pub use validator::validate;
