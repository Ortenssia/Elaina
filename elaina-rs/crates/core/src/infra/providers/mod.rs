pub(crate) mod auxiliary_http;
pub mod comfyui_image;
pub mod deepseek_search;
pub mod image_generation;
pub mod catalog;
pub mod client_factory;
pub mod key_pool;
pub mod model_catalog;
pub mod openai_compat_client;
pub mod openai_stream;
pub mod tts_elaina_native;
pub mod tts_indextts25;
pub mod tts_kokoro_zh;

#[cfg(test)]
mod auxiliary_tests;
