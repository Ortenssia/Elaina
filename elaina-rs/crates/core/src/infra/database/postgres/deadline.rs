//! Client response deadlines also cover a silent/blackholed network. One timer
//! runtime serves all borrowed synchronous queries; no per-query threads.
use crate::{AppError, Result};
use futures::{executor::block_on, future::AbortHandle};
use std::future::Future;
use std::sync::{
    atomic::{AtomicBool, Ordering},
    OnceLock,
};
use std::time::Duration;

pub(super) fn operation_timeout() -> Result<Duration> {
    let milliseconds = match std::env::var("ELAINA_DATABASE_OPERATION_TIMEOUT_MS") {
        Ok(value) => value.parse::<u64>().map_err(|_| {
            AppError::Config(
                "ELAINA_DATABASE_OPERATION_TIMEOUT_MS must be an integer in 100..=300000".into(),
            )
        })?,
        Err(std::env::VarError::NotPresent) => 35_000,
        Err(_) => {
            return Err(AppError::Config(
                "Invalid database operation timeout".into(),
            ))
        }
    };
    if !(100..=300_000).contains(&milliseconds) {
        return Err(AppError::Config(
            "ELAINA_DATABASE_OPERATION_TIMEOUT_MS must be in 100..=300000".into(),
        ));
    }
    Ok(Duration::from_millis(milliseconds))
}

pub(super) fn bounded_wait<T>(
    timeout: Duration,
    reusable: &AtomicBool,
    abort: &AbortHandle,
    future: impl Future<Output = std::result::Result<T, tokio_postgres::Error>>,
) -> Result<T> {
    if !reusable.load(Ordering::Acquire) {
        return Err(AppError::Database(
            "PostgreSQL connection is no longer usable".into(),
        ));
    }
    static TIMER: OnceLock<std::result::Result<tokio::runtime::Runtime, String>> = OnceLock::new();
    let timer = TIMER
        .get_or_init(|| {
            tokio::runtime::Builder::new_multi_thread()
                .worker_threads(1)
                .thread_name("elaina-db-deadline")
                .enable_time()
                .build()
                .map_err(|error| error.to_string())
        })
        .as_ref()
        .map_err(|error| {
            AppError::Database(format!("PostgreSQL deadline timer failed: {error}"))
        })?;
    let _entered = timer.enter();
    match block_on(tokio::time::timeout(timeout, future)) {
        Ok(result) => super::track_result(reusable, result),
        Err(_) => {
            reusable.store(false, Ordering::Release);
            // Closing the driver drops the socket even if the peer never replies.
            // A write/COMMIT may already have reached the server: never replay it.
            abort.abort();
            Err(AppError::Database(format!(
                "PostgreSQL client response timed out after {} ms; connection discarded; write outcome may be unknown (not retried)", timeout.as_millis())))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn no_response_future_times_out_and_invalidates_connection() {
        let reusable = AtomicBool::new(true);
        let (abort, _) = AbortHandle::new_pair();
        let started = std::time::Instant::now();
        let result = bounded_wait::<()>(
            Duration::from_millis(30),
            &reusable,
            &abort,
            std::future::pending(),
        );
        assert!(result.unwrap_err().to_string().contains("not retried"));
        assert!(started.elapsed() < Duration::from_secs(1));
        assert!(!reusable.load(Ordering::Acquire));
        assert!(abort.is_aborted());
        assert!(bounded_wait(Duration::from_secs(1), &reusable, &abort, async { Ok(()) }).is_err());
    }
}
