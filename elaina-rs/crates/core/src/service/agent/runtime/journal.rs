//! Explicit owner journal boundary. Every observer is synchronous and fallible:
//! returning successfully means the caller has durably committed that event.
use super::ToolReceipt;
use crate::{AppError, Result};
use serde_json::Value;
use std::sync::{
    atomic::{AtomicBool, Ordering},
    Arc,
};
use tokio::sync::Notify;

#[derive(Debug, Clone)]
pub(crate) struct ExplicitToolCall {
    pub call_id: String,
    pub tool: String,
    pub arguments: String,
}

#[derive(Debug, Clone)]
pub(crate) enum ExplicitAgentEvent {
    Content { delta: String },
    Proposal { calls: Vec<ExplicitToolCall> },
    Attempt { call_id: String },
    Receipt { receipt: ToolReceipt },
    /// The usage reports one model request streamed, in order; reported after
    /// the request completes and only when it carried any.
    Usage { reports: Vec<Value> },
}

#[derive(Debug, Clone)]
pub(crate) struct ExplicitAgentOutcome {
    pub completed: bool,
    pub model_requests: usize,
    pub executed_tool_calls: usize,
    pub stop_reason: Option<String>,
}

#[derive(Debug, Clone)]
pub(crate) struct ExplicitAgentLimits {
    pub max_model_requests: usize,
    pub max_batch_calls: usize,
    pub max_call_id_bytes: usize,
    pub max_tool_name_bytes: usize,
    pub max_arguments_bytes: usize,
    pub max_total_arguments_bytes: usize,
    pub max_content_bytes: usize,
    pub max_reasoning_bytes: usize,
    pub max_receipt_bytes: usize,
    pub max_total_receipt_bytes: usize,
    pub max_transcript_bytes: usize,
    pub content_batch_bytes: usize,
}

impl Default for ExplicitAgentLimits {
    fn default() -> Self {
        Self {
            max_content_bytes: 64 * 1024,
            max_transcript_bytes: 1024 * 1024,
            ..Self::ceilings()
        }
    }
}

impl ExplicitAgentLimits {
    /// The largest values `validate` accepts. Visible content and the
    /// transcript may grow past the defaults up to a chat answer's bounds.
    pub(crate) fn ceilings() -> Self {
        Self {
            max_model_requests: 33,
            max_batch_calls: 16,
            max_call_id_bytes: 128,
            max_tool_name_bytes: 128,
            max_arguments_bytes: 16 * 1024,
            max_total_arguments_bytes: 256 * 1024,
            max_content_bytes: 1024 * 1024,
            max_reasoning_bytes: 128 * 1024,
            max_receipt_bytes: 64 * 1024,
            max_total_receipt_bytes: 256 * 1024,
            max_transcript_bytes: 24 * 1024 * 1024,
            content_batch_bytes: 4 * 1024,
        }
    }
    pub(crate) fn validate(&self) -> Result<()> {
        let hard = Self::ceilings();
        let pairs = [
            (self.max_model_requests, hard.max_model_requests),
            (self.max_batch_calls, hard.max_batch_calls),
            (self.max_call_id_bytes, hard.max_call_id_bytes),
            (self.max_tool_name_bytes, hard.max_tool_name_bytes),
            (self.max_arguments_bytes, hard.max_arguments_bytes),
            (
                self.max_total_arguments_bytes,
                hard.max_total_arguments_bytes,
            ),
            (self.max_content_bytes, hard.max_content_bytes),
            (self.max_reasoning_bytes, hard.max_reasoning_bytes),
            (self.max_receipt_bytes, hard.max_receipt_bytes),
            (self.max_total_receipt_bytes, hard.max_total_receipt_bytes),
            (self.max_transcript_bytes, hard.max_transcript_bytes),
            (self.content_batch_bytes, hard.content_batch_bytes),
        ];
        if pairs
            .iter()
            .any(|(value, ceiling)| *value == 0 || value > ceiling)
            || self.content_batch_bytes > self.max_content_bytes
            || self.content_batch_bytes < 4
        {
            return Err(AppError::Config(
                "Explicit agent limits must be positive and within the supported bounds".into(),
            ));
        }
        Ok(())
    }
}

#[derive(Default)]
struct CancelState {
    cancelled: AtomicBool,
    notify: Notify,
}

#[derive(Clone, Default)]
pub(crate) struct ExplicitAgentCancellation(Arc<CancelState>);

impl ExplicitAgentCancellation {
    pub(crate) fn new() -> Self {
        Self::default()
    }
    pub(crate) fn cancel(&self) {
        self.0.cancelled.store(true, Ordering::Release);
        self.0.notify.notify_waiters();
    }
    pub(crate) fn is_cancelled(&self) -> bool {
        self.0.cancelled.load(Ordering::Acquire)
    }
    pub(crate) async fn cancelled(&self) {
        let notified = self.0.notify.notified();
        tokio::pin!(notified);
        notified.as_mut().enable();
        if self.is_cancelled() {
            return;
        }
        notified.await;
    }
}
