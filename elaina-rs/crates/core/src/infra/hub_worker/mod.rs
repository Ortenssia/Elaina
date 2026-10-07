//! Coding worker adapters behind the worker port
//! (`interface::hub_worker`): Pi RPC and ACP over a retained JSON-lines
//! process whose whole tree ends with the session.
mod acp;
mod connection;
pub mod detect;
pub mod fixture;
pub mod installer;
pub mod launch;
pub(crate) mod paths;
pub(crate) mod pi_rpc;
pub(crate) mod platform;
pub mod presets;
pub(crate) mod process;


use crate::interface::hub_worker::{
    WorkerCommand, WorkerLaunch, WorkerObserver, WorkerPort, WorkerSession,
};
use crate::{AppError, Result};
use futures::{future::BoxFuture, FutureExt};
use std::sync::Arc;
use std::time::Duration;

/// Opens worker sessions on real processes.
pub struct HubWorkers;

impl WorkerPort for HubWorkers {
    fn open<'a>(
        &'a self,
        launch: WorkerLaunch,
        observer: WorkerObserver,
    ) -> BoxFuture<'a, Result<Arc<dyn WorkerSession>>> {
        async move {
            let connection = connection::WorkerConnection::open(launch, observer)
                .await
                .map_err(connection::app)?;
            Ok(connection as Arc<dyn WorkerSession>)
        }
        .boxed()
    }
}

/// Starts the command and completes an ACP `initialize` handshake without
/// opening a session, then closes the process.
pub(crate) async fn acp_initialize(command: &WorkerCommand) -> Result<()> {
    let mut native = tokio::process::Command::new(&command.program);
    native
        .args(&command.args)
        .current_dir(paths::external_path(&command.cwd))
        .env_clear()
        .envs(&command.env);
    let (process, mut events) = process::JsonProcess::spawn(native, vec![])
        .await
        .map_err(connection::app)?;
    let drain = tokio::spawn(async move {
        while let Some(frame) = events.recv().await {
            if let process::Frame::Barrier(ack) = frame {
                let _ = ack.send(());
            }
        }
    });
    let initialized = process
        .acp(
            "initialize",
            acp::initialize_request(),
            Duration::from_secs(45),
        )
        .await;
    let closed = process.close().await;
    drain.abort();
    acp::capabilities(&initialized.map_err(connection::app)?)
        .map_err(|error| AppError::Unsupported(error.to_string()))?;
    closed.map_err(connection::app)
}

#[cfg(test)]
pub(crate) mod test_support;
#[cfg(test)]
mod tests;
