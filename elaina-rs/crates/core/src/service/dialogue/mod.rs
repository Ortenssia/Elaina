pub mod chat_runner;
pub mod coding_intent;
pub mod companion;
pub mod companion_stream;
pub mod fast_reply;
pub(crate) mod intent_policy;
pub mod json_parser;
pub mod language_guard;
pub mod prompt_builder;
pub mod prompt_contract;
pub mod reply_pipeline;
pub mod rp;
pub mod service;
pub mod stream_runner;
pub mod task_router;
pub mod turn_policy;

#[cfg(test)]
mod budget_tests;
