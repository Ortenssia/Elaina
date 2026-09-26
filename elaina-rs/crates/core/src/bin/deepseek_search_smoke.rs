//! Opt-in public-query probe using the production Windows/native HTTP adapter.
//! Never logs provider configuration, keys, history, or raw response bodies.
#[tokio::main]
async fn main() -> elaina_core::Result<()> {
    if !std::env::args().any(|arg| arg == "--live-public-query") {
        return Err(elaina_core::AppError::Config(
            "Pass --live-public-query to send one public search using the configured DeepSeek account.".into(),
        ));
    }
    let config = elaina_core::infra::loader::config::load_runtime_config(
        &elaina_core::infra::loader::paths::get_config_dir(),
    )?;
    let started = std::time::Instant::now();
    let result = elaina_core::infra::providers::deepseek_search::search(
        &config, "Rust programming language official website",
    ).await?;
    let result: serde_json::Value = serde_json::from_str(&result)?;
    let count = result["sources"].as_array().map_or(0, Vec::len);
    if count == 0 {
        return Err(elaina_core::AppError::Api("Public search returned no sources".into()));
    }
    println!("{}", serde_json::json!({"ok":true,"backend":"deepseek","source_count":count,"elapsed_ms":started.elapsed().as_millis()}));
    Ok(())
}
