//! Exact-artifact worker lifecycle probe; no database, UI, TTS or remote provider.
use crate::memory_release::process_group_memory;
use elaina_core::infra::embedding::local_e5::LocalE5Embedder;
use std::time::Duration;

pub fn run() -> i32 {
    let runtime = tokio::runtime::Runtime::new().expect("probe runtime");
    match runtime.block_on(probe()) {
        Ok(()) => 0,
        Err(error) => {
            eprintln!("E5_MEMORY_SMOKE {error}");
            1
        }
    }
}
async fn probe() -> Result<(), String> {
    let local = LocalE5Embedder::new();
    let cold = process_group_memory();
    if local.is_ready() || local.is_index_ready() {
        return Err("unexpected cold readiness".into());
    }
    let mut cycles = Vec::new();
    for _ in 0..2 {
        local.begin_indexing().ok_or("load not admitted")?;
        tokio::time::timeout(Duration::from_secs(125), async {
            while !local.is_ready() {
                tokio::time::sleep(Duration::from_millis(100)).await;
            }
        })
        .await
        .map_err(|_| "model load timed out")?;
        let vectors = local
            .embed_batch(&["query: 伊蕾娜为什么成为魔女".into()])
            .await
            .map_err(|e| e.to_string())?;
        if vectors.len() != 1
            || vectors[0].len() != 384
            || vectors[0].iter().any(|v| !v.is_finite())
        {
            return Err("invalid real embeddings".into());
        }
        let loaded = process_group_memory();
        let release = local.release();
        tokio::time::timeout(Duration::from_secs(10), async {
            loop {
                let group = process_group_memory();
                if group.descendant_count == cold.descendant_count {
                    break;
                }
                tokio::time::sleep(Duration::from_millis(50)).await;
            }
        })
        .await
        .map_err(|_| "owned worker did not exit")?;
        cycles.push(
            serde_json::json!({"loaded":loaded,"release":release,"after":process_group_memory()}),
        );
    }
    println!(
        "{}",
        serde_json::json!({"passed":true,"cold":cold,"cycles":cycles,
        "scope":"exact Debug E5 load/inference/release/reload with owned process group; no GUI/TTS/database"})
    );
    Ok(())
}
