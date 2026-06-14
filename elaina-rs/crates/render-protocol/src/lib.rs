//! Pure versioned protocol for the Elaina native renderer.
//!
//! This crate contains only data-transfer objects, framing, and compatibility
//! helpers for the renderer command/event protocol. It deliberately has no
//! dependency on `wgpu`, `winit`, a platform-window crate, Tauri, child-process
//! APIs, or any proprietary runtime. The renderer host, supervisor, and
//! embedding application depend on this crate; this crate depends on nothing
//! except `serde`, `serde_json`, and `thiserror`.
//!
//! See `Docs/programs/NATIVE_REALTIME_RENDERER_EXECUTION_PLAN.md` and
//! `Docs/reference/RENDERER_DEPENDENCY_POLICY.md` for the contract and the
//! dependency policy.
//!
//! Wire format: every command and event is wrapped in a versioned
//! [`Envelope`], serialized as JSON, and framed on the wire as a
//! length-prefixed message (see [`framing`](crate::framing)). The initial
//! transport is length-prefixed JSON over child stdin/stdout. Renderer logs use
//! stderr; stderr must never be mixed onto the stdout framing stream.

pub mod command;
pub mod envelope;
pub mod error;
pub mod event;
pub mod framing;
pub mod snapshot;

pub use command::{Command, CommandKind, SpeechControl};
pub use envelope::{Envelope, ProtocolVersion};
pub use error::{ProtocolError, Result};
pub use event::{Event, EventKind};
pub use framing::{decode_frame, encode_frame, FrameReader, PollFrame, MAX_FRAME_BYTES};
pub use snapshot::SceneSnapshot;
