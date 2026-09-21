use serde::Serialize;
use std::collections::HashMap;
use std::io::Read;
use std::path::PathBuf;
use std::process::Stdio;
use std::sync::{Arc, RwLock};
use tokio::process::Command;
use tokio::sync::Mutex;

use crate::interface::bus::EventBus;
use crate::{AppError, Result};

#[derive(Debug, Clone)]
pub struct ExternalServiceManifest {
    pub id: String,
    pub kind: String,
    pub label: String,
    pub command: String,
    pub args: Vec<String>,
    pub cwd: PathBuf,
    pub env: HashMap<String, String>,
    pub health_check_url: Option<String>,
    pub expected_port: Option<u16>,
    pub restart: RestartPolicy,
    pub log_path: Option<PathBuf>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RestartPolicy {
    Never,
    OnFailure,
}

impl Default for RestartPolicy {
    fn default() -> Self {
        Self::OnFailure
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ProcessStatus {
    Starting,
    Healthy,
    Degraded,
    Stopped,
    Failed,
    Stopping,
}

#[derive(Debug, Clone, Serialize)]
pub struct ExternalServiceStatus {
    pub id: String,
    pub kind: String,
    pub label: String,
    pub status: ProcessStatus,
    pub pid: Option<u32>,
    pub restart_attempts: u32,
    pub max_restart_attempts: u32,
    pub restart_limited: bool,
    pub expected_port: Option<u16>,
    pub health_check_url: Option<String>,
    pub last_error: Option<String>,
    pub log_path: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct ExternalServiceLogTail {
    pub id: String,
    pub log_path: Option<String>,
    pub tail: String,
}

pub struct ManagedProcess {
    manifest: ExternalServiceManifest,
    status: RwLock<ProcessStatus>,
    pid: RwLock<Option<u32>>,
    last_error: RwLock<Option<String>>,
    restart_attempts: RwLock<u32>,
    max_restart_attempts: u32,
    child_opt: Mutex<Option<tokio::process::Child>>,
}

impl ManagedProcess {
    pub fn new(manifest: ExternalServiceManifest) -> Self {
        Self {
            manifest,
            status: RwLock::new(ProcessStatus::Stopped),
            pid: RwLock::new(None),
            last_error: RwLock::new(None),
            restart_attempts: RwLock::new(0),
            max_restart_attempts: 3,
            child_opt: Mutex::new(None),
        }
    }

    pub fn status(&self) -> ProcessStatus {
        let stored = self.status.read().unwrap().clone();
        if matches!(
            stored,
            ProcessStatus::Starting | ProcessStatus::Degraded | ProcessStatus::Healthy
        ) {
            if let Some(port) = self.manifest.expected_port {
                if is_port_online(port) {
                    ProcessStatus::Healthy
                } else {
                    ProcessStatus::Degraded
                }
            } else {
                ProcessStatus::Healthy
            }
        } else {
            stored
        }
    }

    pub fn service_status(&self) -> ExternalServiceStatus {
        ExternalServiceStatus {
            id: self.manifest.id.clone(),
            kind: self.manifest.kind.clone(),
            label: self.manifest.label.clone(),
            status: self.status(),
            pid: *self.pid.read().unwrap(),
            restart_attempts: *self.restart_attempts.read().unwrap(),
            max_restart_attempts: self.max_restart_attempts,
            restart_limited: *self.restart_attempts.read().unwrap() >= self.max_restart_attempts,
            expected_port: self.manifest.expected_port,
            health_check_url: self.manifest.health_check_url.clone(),
            last_error: self.last_error.read().unwrap().clone(),
            log_path: self
                .manifest
                .log_path
                .as_ref()
                .map(|path| path.to_string_lossy().to_string()),
        }
    }
}

pub struct ExternalProcessSupervisor {
    processes: RwLock<HashMap<String, Arc<ManagedProcess>>>,
    event_bus: EventBus,
}

impl ExternalProcessSupervisor {
    pub fn new(event_bus: EventBus) -> Self {
        Self {
            processes: RwLock::new(HashMap::new()),
            event_bus,
        }
    }

    pub fn register(&self, manifest: ExternalServiceManifest) -> Result<()> {
        let id = manifest.id.clone();
        let mut procs = self.processes.write().unwrap();
        if procs.contains_key(&id) {
            return Err(AppError::Other(format!(
                "Process {} already registered",
                id
            )));
        }
        procs.insert(id, Arc::new(ManagedProcess::new(manifest)));
        Ok(())
    }

    pub async fn start(&self, id: &str) -> Result<()> {
        let proc = {
            let procs = self.processes.read().unwrap();
            procs
                .get(id)
                .cloned()
                .ok_or_else(|| AppError::NotFound(id.to_string()))?
        };

        let mut child_guard = proc.child_opt.lock().await;
        if child_guard.is_some() {
            return Ok(()); // Already running
        }
        if *proc.restart_attempts.read().unwrap() >= proc.max_restart_attempts {
            *proc.status.write().unwrap() = ProcessStatus::Failed;
            *proc.last_error.write().unwrap() = Some(format!(
                "Restart limit reached ({}/{})",
                *proc.restart_attempts.read().unwrap(),
                proc.max_restart_attempts
            ));
            return Err(AppError::Other(format!(
                "Restart limit reached for {}",
                proc.manifest.id
            )));
        }

        *proc.status.write().unwrap() = ProcessStatus::Starting;

        let mut cmd = Command::new(&proc.manifest.command);
        cmd.args(&proc.manifest.args);
        cmd.current_dir(&proc.manifest.cwd);
        for (k, v) in &proc.manifest.env {
            cmd.env(k, v);
        }
        if let Some(log_path) = &proc.manifest.log_path {
            if let Some(parent) = log_path.parent() {
                std::fs::create_dir_all(parent)?;
            }
            let stdout = std::fs::OpenOptions::new()
                .create(true)
                .append(true)
                .open(log_path)?;
            let stderr = std::fs::OpenOptions::new()
                .create(true)
                .append(true)
                .open(log_path)?;
            cmd.stdout(Stdio::from(stdout));
            cmd.stderr(Stdio::from(stderr));
        }

        #[cfg(target_os = "windows")]
        {
            const CREATE_NO_WINDOW: u32 = 0x08000000;
            cmd.creation_flags(CREATE_NO_WINDOW);
        }

        match cmd.spawn() {
            Ok(child) => {
                *proc.pid.write().unwrap() = child.id();
                *proc.last_error.write().unwrap() = None;
                *proc.restart_attempts.write().unwrap() += 1;
                *child_guard = Some(child);
                *proc.status.write().unwrap() = ProcessStatus::Degraded;

                // Fire and forget a monitor task
                let proc_clone = proc.clone();
                let event_bus = self.event_bus.clone();
                let id_clone = id.to_string();
                tokio::spawn(async move {
                    Self::monitor_process(id_clone, proc_clone, event_bus).await;
                });

                Ok(())
            }
            Err(e) => {
                *proc.status.write().unwrap() = ProcessStatus::Failed;
                *proc.last_error.write().unwrap() = Some(e.to_string());
                Err(AppError::Io(e))
            }
        }
    }

    pub async fn stop(&self, id: &str) -> Result<()> {
        self.stop_internal(id, true).await
    }

    async fn stop_internal(&self, id: &str, reset_retry_budget: bool) -> Result<()> {
        let proc = {
            let procs = self.processes.read().unwrap();
            procs
                .get(id)
                .cloned()
                .ok_or_else(|| AppError::NotFound(id.to_string()))?
        };

        let mut child_guard = proc.child_opt.lock().await;
        if let Some(mut child) = child_guard.take() {
            *proc.status.write().unwrap() = ProcessStatus::Stopping;
            #[cfg(target_os = "windows")]
            {
                if let Some(pid) = child.id() {
                    let mut kill_cmd = std::process::Command::new("taskkill");
                    kill_cmd.args(&["/F", "/T", "/PID", &pid.to_string()]);
                    use std::os::windows::process::CommandExt;
                    const CREATE_NO_WINDOW: u32 = 0x08000000;
                    kill_cmd.creation_flags(CREATE_NO_WINDOW);
                    let _ = kill_cmd.status();
                }
            }
            let _ = child.kill().await;
            let _ = child.wait().await;
            *proc.pid.write().unwrap() = None;
            *proc.status.write().unwrap() = ProcessStatus::Stopped;
        }
        if reset_retry_budget {
            // An intentional unload ends a service session. Its next cold
            // start is not another crash retry; repeated idle unload/wake
            // cycles must not exhaust the failure budget.
            *proc.restart_attempts.write().unwrap() = 0;
            *proc.last_error.write().unwrap() = None;
            *proc.status.write().unwrap() = ProcessStatus::Stopped;
        }
        Ok(())
    }

    pub async fn restart(&self, id: &str) -> Result<()> {
        let _ = self.stop_internal(id, false).await;
        self.start(id).await
    }

    pub async fn recover_failed(&self) -> Vec<ExternalServiceStatus> {
        let ids: Vec<String> = {
            let procs = self.processes.read().unwrap();
            procs
                .iter()
                .filter_map(|(id, proc)| {
                    if proc.manifest.restart == RestartPolicy::OnFailure
                        && proc.status() == ProcessStatus::Failed
                        && *proc.restart_attempts.read().unwrap() < proc.max_restart_attempts
                    {
                        Some(id.clone())
                    } else {
                        None
                    }
                })
                .collect()
        };

        for id in ids {
            let _ = self.restart(&id).await;
        }
        self.list_statuses()
    }

    pub fn status(&self, id: &str) -> Result<ExternalServiceStatus> {
        let procs = self.processes.read().unwrap();
        let proc = procs
            .get(id)
            .ok_or_else(|| AppError::NotFound(id.to_string()))?;
        Ok(proc.service_status())
    }

    pub fn list_statuses(&self) -> Vec<ExternalServiceStatus> {
        let procs = self.processes.read().unwrap();
        let mut statuses: Vec<ExternalServiceStatus> =
            procs.values().map(|proc| proc.service_status()).collect();
        statuses.sort_by(|a, b| a.id.cmp(&b.id));
        statuses
    }

    pub fn read_log_tail(&self, id: &str, max_bytes: usize) -> Result<ExternalServiceLogTail> {
        let proc = {
            let procs = self.processes.read().unwrap();
            procs
                .get(id)
                .cloned()
                .ok_or_else(|| AppError::NotFound(id.to_string()))?
        };
        let Some(log_path) = proc.manifest.log_path.clone() else {
            return Ok(ExternalServiceLogTail {
                id: id.to_string(),
                log_path: None,
                tail: String::new(),
            });
        };
        if !log_path.exists() {
            return Ok(ExternalServiceLogTail {
                id: id.to_string(),
                log_path: Some(log_path.to_string_lossy().to_string()),
                tail: String::new(),
            });
        }

        let mut file = std::fs::File::open(&log_path)?;
        let mut content = String::new();
        file.read_to_string(&mut content)?;
        let tail = if content.len() > max_bytes {
            let mut bytes = 0usize;
            let mut chars = Vec::new();
            for ch in content.chars().rev() {
                bytes += ch.len_utf8();
                if bytes > max_bytes {
                    break;
                }
                chars.push(ch);
            }
            chars.into_iter().rev().collect()
        } else {
            content
        };
        Ok(ExternalServiceLogTail {
            id: id.to_string(),
            log_path: Some(log_path.to_string_lossy().to_string()),
            tail,
        })
    }

    async fn monitor_process(id: String, proc: Arc<ManagedProcess>, event_bus: EventBus) {
        loop {
            tokio::time::sleep(std::time::Duration::from_secs(1)).await;

            let mut guard = proc.child_opt.lock().await;
            if let Some(child) = guard.as_mut() {
                if let Ok(Some(status)) = child.try_wait() {
                    tracing::warn!("Process {} exited with status {:?}", id, status);
                    *proc.status.write().unwrap() = ProcessStatus::Failed;
                    *proc.last_error.write().unwrap() =
                        Some(format!("Exited with status {status:?}"));
                    event_bus.emit(crate::interface::event_types::AppEvent::Ui(
                        crate::interface::event_types::UiEvent::ExternalProcessCrashed {
                            id: id.clone(),
                        },
                    ));
                    *proc.pid.write().unwrap() = None;
                    *guard = None;
                    break;
                }
            } else {
                break;
            }
        }
    }
    pub async fn stop_all(&self) {
        let ids: Vec<String> = {
            let procs = self.processes.read().unwrap();
            procs.keys().cloned().collect()
        };
        let mut futures = Vec::new();
        for id in ids {
            futures.push(async move {
                let _ = self.stop(&id).await;
            });
        }
        futures::future::join_all(futures).await;
    }
}

fn is_port_online(port: u16) -> bool {
    use std::net::{SocketAddr, TcpStream};
    use std::time::Duration;
    let addr = SocketAddr::from(([127, 0, 0, 1], port));
    TcpStream::connect_timeout(&addr, Duration::from_millis(450)).is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn registered_service_reports_stopped_status() {
        let (event_bus, _rx) = EventBus::new(8);
        let supervisor = ExternalProcessSupervisor::new(event_bus);
        supervisor
            .register(ExternalServiceManifest {
                id: "service.test".into(),
                kind: "test".into(),
                label: "Test Service".into(),
                command: "missing-command".into(),
                args: Vec::new(),
                cwd: PathBuf::from("."),
                env: HashMap::new(),
                health_check_url: None,
                expected_port: None,
                restart: RestartPolicy::Never,
                log_path: None,
            })
            .unwrap();

        let status = supervisor.status("service.test").unwrap();
        assert_eq!(status.status, ProcessStatus::Stopped);
        assert_eq!(status.kind, "test");
        assert_eq!(status.label, "Test Service");
        assert_eq!(status.max_restart_attempts, 3);
        assert!(!status.restart_limited);
    }

    #[test]
    fn registered_service_log_tail_reads_bounded_tail() {
        let (event_bus, _rx) = EventBus::new(8);
        let supervisor = ExternalProcessSupervisor::new(event_bus);
        let log_path =
            std::env::temp_dir().join(format!("elaina_supervisor_test_{}.log", std::process::id()));
        std::fs::write(&log_path, "first\nsecond\nthird\n").unwrap();
        supervisor
            .register(ExternalServiceManifest {
                id: "service.log".into(),
                kind: "test".into(),
                label: "Log Service".into(),
                command: "missing-command".into(),
                args: Vec::new(),
                cwd: PathBuf::from("."),
                env: HashMap::new(),
                health_check_url: None,
                expected_port: None,
                restart: RestartPolicy::Never,
                log_path: Some(log_path.clone()),
            })
            .unwrap();

        let status = supervisor.status("service.log").unwrap();
        assert_eq!(
            status.log_path.as_deref(),
            Some(log_path.to_string_lossy().as_ref())
        );
        let tail = supervisor.read_log_tail("service.log", 12).unwrap();
        assert_eq!(tail.tail, "econd\nthird\n");
        let _ = std::fs::remove_file(log_path);
    }

    #[tokio::test]
    async fn restart_limit_blocks_start_and_is_reported() {
        let (event_bus, _rx) = EventBus::new(8);
        let supervisor = ExternalProcessSupervisor::new(event_bus);
        supervisor
            .register(ExternalServiceManifest {
                id: "service.limited".into(),
                kind: "test".into(),
                label: "Limited Service".into(),
                command: "missing-command".into(),
                args: Vec::new(),
                cwd: PathBuf::from("."),
                env: HashMap::new(),
                health_check_url: None,
                expected_port: None,
                restart: RestartPolicy::OnFailure,
                log_path: None,
            })
            .unwrap();
        let proc = supervisor
            .processes
            .read()
            .unwrap()
            .get("service.limited")
            .cloned()
            .unwrap();
        *proc.restart_attempts.write().unwrap() = proc.max_restart_attempts;

        let result = supervisor.start("service.limited").await;
        assert!(result.is_err());
        let status = supervisor.status("service.limited").unwrap();
        assert_eq!(status.status, ProcessStatus::Failed);
        assert!(status.restart_limited);

        // Failure recovery must not silently reset its own retry budget.
        assert!(supervisor.restart("service.limited").await.is_err());
        assert!(supervisor.status("service.limited").unwrap().restart_limited);

        // Explicit stop (including idle unload) begins a fresh session.
        supervisor.stop("service.limited").await.unwrap();
        let stopped = supervisor.status("service.limited").unwrap();
        assert_eq!(stopped.status, ProcessStatus::Stopped);
        assert_eq!(stopped.restart_attempts, 0);
        assert!(!stopped.restart_limited);
    }
}
