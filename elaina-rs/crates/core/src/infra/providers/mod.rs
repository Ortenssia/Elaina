pub(crate) mod auxiliary_http;
pub mod deepseek_search;
pub mod image_generation;
pub mod catalog;
pub mod client_factory;
pub mod local_tts;
pub mod model_catalog;
pub mod openai_compat_client;
pub mod openai_stream;
pub mod tts_elaina_native;
pub mod tts_gpt_sovits;
pub mod tts_style_bert;

#[cfg(test)]
mod auxiliary_tests;
