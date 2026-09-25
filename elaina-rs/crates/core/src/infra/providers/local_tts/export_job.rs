//! Runtime-owned, cancellable single-model offline export jobs.
use crate::{AppError, Result};
use serde::{Deserialize, Serialize};
use std::{
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
    time::Duration,
};
use tokio::{
    io::{AsyncBufReadExt, AsyncWriteExt, BufReader},
    process::Command,
    sync::watch,
};

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ExportStatus {
    pub id: String,
    pub model: String,
    pub status: String,
    pub phase: String,
    pub message: String,
    pub log_path: String,
    #[serde(default)]
    pub log_tail: String,
}
impl ExportStatus {
    pub fn running(&self) -> bool {
        self.status == "running"
    }
}
type Callback = Arc<dyn Fn(ExportStatus) + Send + Sync>;

pub struct ExportJobs {
    root: PathBuf,
    state: Arc<Mutex<Option<ExportStatus>>>,
    cancel: Mutex<Option<(String, watch::Sender<bool>)>>,
}
impl Drop for ExportJobs {
    fn drop(&mut self) {
        if let Some((_, sender)) = self.cancel.get_mut().unwrap().take() {
            let _ = sender.send(true);
        }
    }
}

pub fn source_for(root: &Path, identity: &str) -> Result<PathBuf> {
    let parts: Vec<_> = identity.split('/').collect();
    if parts.len() != 2
        || parts
            .iter()
            .any(|p| p.is_empty() || matches!(*p, "." | "..") || p.contains(['\\', ':', '\0']))
    {
        return Err(AppError::Config(
            "请选择已安装的模型权重，格式应为目录/权重名".into(),
        ));
    }
    let assets = root
        .join("Voice/Engines/Style-Bert-VITS2/model_assets")
        .canonicalize()?;
    let source = assets
        .join(format!("{identity}.safetensors"))
        .canonicalize()?;
    if !source.starts_with(&assets) || !source.is_file() {
        return Err(AppError::Config("权重路径超出模型目录".into()));
    }
    for name in ["config.json", "style_vectors.npy"] {
        let file = source.parent().unwrap().join(name).canonicalize()?;
        if !file.starts_with(&assets) || !file.is_file() {
            return Err(AppError::Config(format!("权重配置无效：{name}")));
        }
    }
    Ok(source)
}

impl ExportJobs {
    pub fn new(root: &Path) -> Self {
        Self {
            root: root.to_path_buf(),
            state: Arc::new(Mutex::new(None)),
            cancel: Mutex::new(None),
        }
    }
    pub fn snapshot(&self) -> Option<ExportStatus> {
        let mut state = self.state.lock().unwrap().clone()?;
        use std::io::{Read, Seek, SeekFrom};
        if let Ok(mut file) = std::fs::File::open(&state.log_path) {
            let length = file.metadata().map(|v| v.len()).unwrap_or(0);
            let _ = file.seek(SeekFrom::Start(length.saturating_sub(8192)));
            let mut bytes = vec![];
            let _ = file.take(8192).read_to_end(&mut bytes);
            state.log_tail = String::from_utf8_lossy(&bytes).into_owned();
        }
        Some(state)
    }
    pub fn start(&self, model: &str, callback: Callback) -> Result<ExportStatus> {
        source_for(&self.root, model)?;
        let engine = self.root.join("Voice/Engines/Style-Bert-VITS2");
        let python = super::service::get_python_executable(
            &super::service::PythonEnv::LocalVenv {
                relative_dir: "venv",
            },
            &engine,
            &self.root,
        );
        let script = self.root.join("elaina-rs/scripts/tts_onnx/export_model.py");
        if !python.is_file() || !script.is_file() {
            return Err(AppError::Config(
                "转换环境未就绪，请检查 Style-Bert-VITS2 原始 Python 环境和导出脚本".into(),
            ));
        }
        if prepared(&self.root, model) {
            return Err(AppError::Config("该权重已转换，无需重复导出".into()));
        }
        // Export alone cannot prepare the shared inference environment.
        if super::service::style_bert_onnx_command(&self.root, &engine, "onnx")
            .map_err(AppError::Config)?
            .is_none()
        {
            return Err(AppError::Config(
                "ONNX 运行环境未就绪，请先完成运行环境准备".into(),
            ));
        }
        let mut command = Command::new(python);
        command
            .args(["-u", "-B"])
            .arg(script)
            .arg("--engine-root")
            .arg(engine)
            .arg("--model")
            .arg(model);
        command
            .env("PYTHONIOENCODING", "utf-8")
            .env("PYTHONUTF8", "1");
        command.current_dir(&self.root);
        self.begin(model, command, callback)
    }
    fn begin(&self, model: &str, mut command: Command, callback: Callback) -> Result<ExportStatus> {
        let mut guard = self.state.lock().unwrap();
        if guard.as_ref().is_some_and(ExportStatus::running) {
            return Err(AppError::Config(
                "已有权重正在转换，请等待完成或取消".into(),
            ));
        }
        let id = crate::interface::new_protocol_id("export");
        let logs = self.root.join("Data/Runtime/tts_exports");
        std::fs::create_dir_all(&logs)?;
        let log_path = logs.join(format!("{id}.log"));
        let stderr = std::fs::OpenOptions::new()
            .append(true)
            .create_new(true)
            .open(&log_path)?;
        command
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::piped())
            .stderr(stderr)
            .kill_on_drop(true);
        #[cfg(target_os = "windows")]
        command.creation_flags(0x08000000);
        let process = super::export_process::ExportProcess::new(&mut command, &id)?;
        let child = command
            .spawn()
            .map_err(|e| AppError::Other(format!("无法启动权重转换：{e}")))?;
        let state = ExportStatus {
            id: id.clone(),
            model: model.into(),
            status: "running".into(),
            phase: "queued".into(),
            message: "正在准备转换".into(),
            log_path: log_path.to_string_lossy().into_owned(),
            log_tail: String::new(),
        };
        let (sender, receiver) = watch::channel(false);
        *self.cancel.lock().unwrap() = Some((id.clone(), sender));
        *guard = Some(state.clone());
        drop(guard);
        callback(state.clone());
        tokio::spawn(run(
            child,
            process,
            receiver,
            self.state.clone(),
            self.root.clone(),
            state.clone(),
            callback,
        ));
        Ok(state)
    }
    pub fn cancel(&self, id: &str) -> Result<()> {
        let active = self.state.lock().unwrap();
        if !active.as_ref().is_some_and(|s| s.id == id && s.running()) {
            return Err(AppError::Config("此转换任务已结束或已被替换".into()));
        }
        if let Some((job, sender)) = &*self.cancel.lock().unwrap() {
            if job == id {
                let _ = sender.send(true);
            }
        }
        Ok(())
    }
}
fn prepared(root: &Path, model: &str) -> bool {
    let graph = root
        .join("Voice/Engines/Style-Bert-VITS2/onnx-runtime/models")
        .join(format!("{model}.onnx"));
    [graph.clone(), graph.with_extension("onnx.data")]
        .iter()
        .all(|p| std::fs::metadata(p).is_ok_and(|m| m.is_file() && m.len() > 0))
}
fn update(shared: &Mutex<Option<ExportStatus>>, state: &ExportStatus, callback: &Callback) {
    let mut guard = shared.lock().unwrap();
    if !guard
        .as_ref()
        .is_some_and(|s| s.id == state.id && s.running())
    {
        return;
    }
    *guard = Some(state.clone());
    drop(guard);
    callback(state.clone());
}
async fn run(
    mut child: tokio::process::Child,
    mut process: super::export_process::ExportProcess,
    mut cancel: watch::Receiver<bool>,
    shared: Arc<Mutex<Option<ExportStatus>>>,
    root: PathBuf,
    mut state: ExportStatus,
    callback: Callback,
) {
    let stdout = child.stdout.take().unwrap();
    let reader_state = shared.clone();
    let reader_callback = callback.clone();
    let mut progress_state = state.clone();
    let reader = tokio::spawn(async move {
        let mut lines = BufReader::new(stdout).lines();
        let mut log = tokio::fs::OpenOptions::new()
            .append(true)
            .open(&progress_state.log_path)
            .await
            .ok();
        let mut written = 0;
        while let Ok(Some(line)) = lines.next_line().await {
            if written < 2 * 1024 * 1024 {
                if let Some(log) = log.as_mut() {
                    let _ = log.write_all(format!("{line}\n").as_bytes()).await;
                    written += line.len();
                }
            }
            if let Some(json) = line.strip_prefix("ELAINA_EXPORT ") {
                if let Ok(value) = serde_json::from_str::<serde_json::Value>(json) {
                    if let Some(phase) = value["phase"].as_str() {
                        progress_state.phase = phase.into();
                    }
                    if let Some(message) = value["message"].as_str() {
                        progress_state.message = message.into();
                    }
                    update(&reader_state, &progress_state, &reader_callback);
                }
            }
        }
    });
    let outcome = tokio::select! {
        exit = child.wait() => match exit { Ok(code) if code.success() => "finished", _ => "failed" },
        _ = cancel.changed() => { process.stop(); let _ = child.kill().await; let _ = child.wait().await; "cancelled" },
        _ = tokio::time::sleep(Duration::from_secs(1800)) => { process.stop(); let _ = child.kill().await; let _ = child.wait().await; "timeout" },
    };
    process.stop();
    let _ = reader.await;
    if let Some(latest) = shared.lock().unwrap().clone() {
        state.message = latest.message;
    }
    let success = prepared(&root, &state.model);
    state.status = if success {
        "finished"
    } else if outcome == "cancelled" {
        "cancelled"
    } else {
        "failed"
    }
    .into();
    state.phase = state.status.clone();
    state.message = match state.status.as_str() {
        "finished" => "转换完成，权重已可使用".into(),
        "cancelled" => "已取消转换，原始权重保持不变".into(),
        _ if outcome == "timeout" => "转换超过 30 分钟，已停止；请查看日志后重试".into(),
        _ => format!("转换失败：{}。可展开日志查看原因并重试", state.message),
    };
    update(&shared, &state, &callback);
}

#[cfg(test)]
mod tests {
    use super::*;
    fn fixture_root() -> PathBuf {
        let root =
            std::env::temp_dir().join(crate::interface::new_protocol_id("elaina_export_test"));
        std::fs::create_dir_all(&root).unwrap();
        root
    }
    fn child(root: &Path, mode: &str) -> Command {
        let mut command = Command::new(std::env::current_exe().unwrap());
        command
            .args([
                "--exact",
                "infra::providers::local_tts::export_job::tests::export_child_fixture",
                "--nocapture",
            ])
            .env("ELAINA_EXPORT_FIXTURE_ROOT", root)
            .env("ELAINA_EXPORT_FIXTURE_MODE", mode);
        command
    }
    async fn terminal(jobs: &ExportJobs) -> ExportStatus {
        tokio::time::timeout(Duration::from_secs(10), async {
            loop {
                if let Some(state) = jobs.snapshot() {
                    if !state.running() {
                        break state;
                    }
                }
                tokio::time::sleep(Duration::from_millis(20)).await;
            }
        })
        .await
        .unwrap()
    }
    #[test]
    fn export_child_fixture() {
        let Ok(root) = std::env::var("ELAINA_EXPORT_FIXTURE_ROOT") else {
            return;
        };
        println!("ELAINA_EXPORT {{\"phase\":\"exporting\",\"message\":\"fixture running\"}}");
        match std::env::var("ELAINA_EXPORT_FIXTURE_MODE")
            .unwrap()
            .as_str()
        {
            "success" => {
                let path = PathBuf::from(root)
                    .join("Voice/Engines/Style-Bert-VITS2/onnx-runtime/models/Elaina/fixture.onnx");
                std::fs::create_dir_all(path.parent().unwrap()).unwrap();
                std::fs::write(&path, b"graph").unwrap();
                std::fs::write(path.with_extension("onnx.data"), b"data").unwrap();
            }
            "failed" => std::process::exit(3),
            _ => std::thread::sleep(Duration::from_secs(60)),
        }
    }
    #[tokio::test]
    async fn owned_job_cancels_serializes_retries_and_finishes_once() {
        let root = fixture_root();
        let jobs = ExportJobs::new(&root);
        let events = Arc::new(Mutex::new(vec![]));
        let copy = events.clone();
        let callback: Callback = Arc::new(move |s| copy.lock().unwrap().push(s));
        let first = jobs
            .begin("Elaina/fixture", child(&root, "wait"), callback.clone())
            .unwrap();
        assert!(jobs
            .begin("Elaina/fixture", child(&root, "wait"), callback.clone())
            .is_err());
        assert!(jobs.cancel("old-job").is_err());
        jobs.cancel(&first.id).unwrap();
        assert_eq!(terminal(&jobs).await.status, "cancelled");
        let second = jobs
            .begin("Elaina/fixture", child(&root, "failed"), callback.clone())
            .unwrap();
        assert_eq!(terminal(&jobs).await.status, "failed");
        let third = jobs
            .begin("Elaina/fixture", child(&root, "success"), callback)
            .unwrap();
        let done = terminal(&jobs).await;
        assert_eq!(done.status, "finished");
        assert!(done.log_tail.contains("fixture running"));
        for id in [first.id, second.id, third.id] {
            assert_eq!(
                events
                    .lock()
                    .unwrap()
                    .iter()
                    .filter(|s| s.id == id && !s.running())
                    .count(),
                1
            );
        }
        drop(jobs);
        std::fs::remove_dir_all(root).unwrap();
    }
    #[test]
    fn model_source_rejects_escape_and_missing_metadata() {
        let root = fixture_root();
        let assets = root.join("Voice/Engines/Style-Bert-VITS2/model_assets/Elaina");
        std::fs::create_dir_all(&assets).unwrap();
        for name in ["voice.safetensors", "config.json", "style_vectors.npy"] {
            std::fs::write(assets.join(name), b"fixture").unwrap();
        }
        assert!(source_for(&root, "Elaina/voice").is_ok());
        for bad in [
            "../voice",
            "Elaina/../../voice",
            "C:/voice",
            "Elaina\\voice",
            "Elaina/missing",
        ] {
            assert!(source_for(&root, bad).is_err());
        }
        std::fs::remove_file(assets.join("config.json")).unwrap();
        assert!(source_for(&root, "Elaina/voice").is_err());
        std::fs::remove_dir_all(root).unwrap();
    }

    #[cfg(windows)]
    #[tokio::test]
    async fn real_python_redirector_and_descendant_stop_on_cancel_and_owner_drop() {
        let Ok(python) = std::env::var("ELAINA_EXPORT_TEST_PYTHON") else {
            eprintln!("Set ELAINA_EXPORT_TEST_PYTHON to exercise a real Windows venv");
            return;
        };
        use windows_sys::Win32::{
            Foundation::CloseHandle,
            System::Threading::{OpenProcess, WaitForSingleObject},
        };
        let script_dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../scripts/tts_onnx");
        for owner_drop in [false, true] {
            let root = fixture_root();
            let pid_path = root.join("pids.json");
            let mut command = Command::new(&python);
            command
                .args([
                    "-u",
                    "-B",
                    "-c",
                    r#"
import sys, os, subprocess, json, time
sys.path.insert(0, sys.argv[1])
from export_model import join_export_job
join_export_job()
child = subprocess.Popen([sys.executable, '-c', 'import time;time.sleep(60)'])
with open(sys.argv[2], 'w') as f: json.dump([os.getpid(), child.pid], f)
print('ELAINA_EXPORT {"phase":"exporting","message":"joined actual worker"}', flush=True)
time.sleep(60)
"#,
                ])
                .arg(&script_dir)
                .arg(&pid_path);
            let jobs = ExportJobs::new(&root);
            let shared = jobs.state.clone();
            let job = jobs
                .begin("Elaina/fixture", command, Arc::new(|_| {}))
                .unwrap();
            let pids: Vec<u32> = tokio::time::timeout(Duration::from_secs(10), async {
                loop {
                    if let Ok(bytes) = std::fs::read(&pid_path) {
                        if let Ok(pids) = serde_json::from_slice(&bytes) {
                            break pids;
                        }
                    }
                    tokio::time::sleep(Duration::from_millis(20)).await;
                }
            })
            .await
            .unwrap();
            let handles: Vec<_> = pids
                .into_iter()
                .map(|pid| unsafe { OpenProcess(0x00100000, 0, pid) })
                .collect();
            assert!(handles.iter().all(|handle| !handle.is_null()));
            if !owner_drop {
                jobs.cancel(&job.id).unwrap();
            }
            drop(jobs);
            tokio::time::timeout(Duration::from_secs(10), async {
                while shared.lock().unwrap().as_ref().unwrap().running() {
                    tokio::time::sleep(Duration::from_millis(20)).await;
                }
            })
            .await
            .unwrap();
            assert_eq!(shared.lock().unwrap().as_ref().unwrap().status, "cancelled");
            for handle in handles {
                let exited = unsafe { WaitForSingleObject(handle, 1000) };
                unsafe {
                    CloseHandle(handle);
                }
                assert_eq!(exited, 0, "actual worker or descendant survived");
            }
            std::fs::remove_dir_all(root).unwrap();
        }
    }
}
