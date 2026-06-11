use elaina_core::ops::lumos_acceptance::write_lumos_acceptance_evidence;

#[tokio::main]
async fn main() -> elaina_core::Result<()> {
    tracing_subscriber::fmt()
        .with_max_level(tracing::Level::INFO)
        .with_target(false)
        .init();

    let result = write_lumos_acceptance_evidence().await?;
    println!(
        "lumos_acceptance_smoke ready={} evidence_id={} path={}",
        result.evidence.ready, result.evidence.evidence_id, result.path
    );
    if !result.evidence.ready {
        return Err(elaina_core::AppError::Other(format!(
            "Lumos acceptance failed; inspect {}",
            result.path
        )));
    }
    Ok(())
}
