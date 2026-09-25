//! Manual entry point using the same manifest and ownership as the application.
use elaina_core::infra::providers::local_tts::service::{
    get_manifest, is_port_online, service_spec,
};
use elaina_core::infra::supervisor::{ExternalProcessSupervisor, ProcessStatus};
use elaina_core::interface::bus::EventBus;
use std::time::{Duration, Instant};

async fn shutdown_signal() -> std::io::Result<()> {
    #[cfg(windows)]
    {
        let mut close = tokio::signal::windows::ctrl_close()?;
        let mut shutdown = tokio::signal::windows::ctrl_shutdown()?;
        tokio::select! {
            result = tokio::signal::ctrl_c() => result,
            _ = close.recv() => Ok(()),
            _ = shutdown.recv() => Ok(()),
        }
    }
    #[cfg(not(windows))]
    {
        tokio::signal::ctrl_c().await
    }
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    tracing_subscriber::fmt()
        .with_max_level(tracing::Level::INFO)
        .init();
    let args: Vec<_> = std::env::args().skip(1).collect();
    let provider = args
        .first()
        .map(String::as_str)
        .unwrap_or("Style-Bert-VITS2-JPEXTRA");
    let spec = service_spec(provider)?;
    let manifest = get_manifest(spec).map_err(anyhow::Error::msg)?;
    if args.iter().any(|arg| arg == "--print-command") {
        println!(
            "{}",
            serde_json::json!({"command":manifest.command,"args":manifest.args,"cwd":manifest.cwd})
        );
        return Ok(());
    }
    if is_port_online(spec.port) {
        anyhow::bail!("Port {} is already in use. Reuse that service or stop it through its owner before starting another.", spec.port);
    }
    let seconds = args
        .iter()
        .position(|arg| arg == "--duration-secs")
        .map(|index| {
            args.get(index + 1)
                .ok_or_else(|| anyhow::anyhow!("Missing duration"))?
                .parse::<u64>()
                .map_err(anyhow::Error::from)
        })
        .transpose()?;
    let (events, _receiver) = EventBus::new(32);
    let supervisor = ExternalProcessSupervisor::new(events);
    println!("Starting {}. Logs: {:?}", spec.label, manifest.log_path);
    supervisor.register(manifest)?;
    supervisor.start(spec.id).await?;
    let start = Instant::now();
    let result = async {
        let signal = shutdown_signal();
        tokio::pin!(signal);
        let mut ready = false;
        loop {
            tokio::select! {
                result = &mut signal => { result?; return Ok(()); }
                _ = tokio::time::sleep(Duration::from_millis(500)) => {}
            }
            let status = supervisor.status(spec.id)?;
            if matches!(
                status.status,
                ProcessStatus::Failed | ProcessStatus::Stopped
            ) {
                anyhow::bail!(
                    "Service exited: {:?}. Log: {:?}",
                    status.last_error,
                    status.log_path
                );
            }
            if !ready && status.status == ProcessStatus::Healthy {
                ready = true;
                println!(
                    "Ready: {} (WebUI: {}/ui/). Ctrl+C stops this service.",
                    spec.base_url(),
                    spec.base_url()
                );
            }
            if !ready && start.elapsed() > Duration::from_secs(120) {
                anyhow::bail!("Service was not ready within 120 seconds");
            }
            if seconds.is_some_and(|limit| start.elapsed() >= Duration::from_secs(limit)) {
                anyhow::ensure!(ready, "Service never became ready");
                return Ok(());
            }
        }
    }
    .await;
    supervisor.stop(spec.id).await?;
    result
}
