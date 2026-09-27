//! Managed local speech engines: provider transport and supporting adapters.

pub mod assets;
pub mod export_job;
mod export_process;
pub mod connection;
pub mod gpt_sovits;
pub mod identity;
pub mod orphan_process;
pub mod runtime_mode;
pub mod service;
pub mod style_bert;
pub mod style_bert_catalog;
pub mod text;

#[cfg(test)]
mod tests;
