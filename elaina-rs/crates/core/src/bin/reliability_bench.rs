//! Run explicitly with a disposable ELAINA_DATABASE_URL. Never uses real model credentials.
fn main() -> anyhow::Result<()> {
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()?;
    let report = runtime.block_on(elaina_core::ops::reliability::run(false))?;
    println!("{}", serde_json::to_string_pretty(&report)?);
    Ok(())
}
