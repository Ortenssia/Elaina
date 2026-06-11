use elaina_core::ops::lumos_release::write_lumos_release_evidence;

fn main() -> elaina_core::Result<()> {
    tracing_subscriber::fmt()
        .with_max_level(tracing::Level::INFO)
        .with_target(false)
        .init();

    let result = write_lumos_release_evidence()?;
    println!(
        "lumos_release_smoke ready={} evidence_id={} path={} hash={}",
        result.evidence.ready,
        result.evidence.evidence_id,
        result.path,
        result.evidence.simulation.durable_hash
    );
    if !result.evidence.ready {
        return Err(elaina_core::AppError::Other(format!(
            "Lumos v5 release evidence failed; inspect {}",
            result.path
        )));
    }
    Ok(())
}
