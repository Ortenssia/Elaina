//! Real drawing commands, restricted to the disposable reliability root.
use super::stardust_workbench::{command, memory_domain_snapshot, rejected, write};
use crate::infra::database::json_stardust_drawing::{hash, JsonStardustDrawingStore};
use crate::infra::loader::config::{load_runtime_config, RuntimeConfig};
use crate::interface::{command::CommandKind, new_protocol_id, stardust_drawing::*};
use crate::runtime::AppRuntime;
use crate::{AppError, Result};
use base64::{engine::general_purpose::STANDARD, Engine};
use serde_json::{json, Value};
use std::{
    path::Path,
    sync::{
        atomic::{AtomicUsize, Ordering},
        Arc,
    },
    time::Duration,
};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::{TcpListener, TcpStream},
    sync::{mpsc, oneshot},
    task::{JoinHandle, JoinSet},
};

fn require(value: bool, message: &str) -> Result<()> {
    if value {
        Ok(())
    } else {
        Err(AppError::Other(format!(
            "Stardust drawing fixture: {message}"
        )))
    }
}
struct Captured {
    headers: String,
    body: Value,
    reply: oneshot::Sender<Vec<u8>>,
    delivery: oneshot::Receiver<()>,
}
struct Server {
    base_url: String,
    requests: mpsc::Receiver<Captured>,
    count: Arc<AtomicUsize>,
    task: JoinHandle<()>,
}
impl Drop for Server {
    fn drop(&mut self) {
        self.task.abort();
    }
}
impl Server {
    async fn new() -> Result<Self> {
        let listener = TcpListener::bind("127.0.0.1:0").await?;
        let base_url = format!("http://{}/v1", listener.local_addr()?);
        let (sender, requests) = mpsc::channel(16);
        let count = Arc::new(AtomicUsize::new(0));
        let counter = count.clone();
        let task = tokio::spawn(async move {
            let mut children = JoinSet::new();
            loop {
                tokio::select! {
                    socket=listener.accept()=>{let Ok((socket,_))=socket else{break};let sender=sender.clone();let counter=counter.clone();children.spawn(async move {let _=serve(socket,sender,counter).await;});}
                    _=children.join_next(),if !children.is_empty()=>{}
                }
            }
        });
        Ok(Self {
            base_url,
            requests,
            count,
            task,
        })
    }
    async fn next(&mut self) -> Result<Captured> {
        tokio::time::timeout(Duration::from_secs(5), self.requests.recv())
            .await
            .map_err(|_| AppError::Other("Drawing fixture received no request".into()))?
            .ok_or_else(|| AppError::Other("Drawing fixture server closed".into()))
    }
}
async fn serve(
    mut socket: TcpStream,
    sender: mpsc::Sender<Captured>,
    counter: Arc<AtomicUsize>,
) -> Result<()> {
    let mut bytes = Vec::new();
    let (headers, body) = loop {
        require(bytes.len() <= 128 * 1024, "request exceeded fixture bound")?;
        let mut buffer = [0; 4096];
        let read = socket.read(&mut buffer).await?;
        require(read != 0, "request ended before body")?;
        bytes.extend_from_slice(&buffer[..read]);
        let Some(split) = bytes.windows(4).position(|part| part == b"\r\n\r\n") else {
            continue;
        };
        let headers = String::from_utf8(bytes[..split].to_vec())
            .map_err(|e| AppError::Other(e.to_string()))?;
        let length: usize = headers
            .lines()
            .find_map(|line| {
                line.to_lowercase()
                    .strip_prefix("content-length: ")
                    .map(str::to_owned)
            })
            .ok_or_else(|| AppError::Other("Drawing request omitted sized body".into()))?
            .trim()
            .parse()
            .map_err(|e: std::num::ParseIntError| AppError::Other(e.to_string()))?;
        if bytes.len() < split + 4 + length {
            continue;
        }
        break (
            headers,
            serde_json::from_slice(&bytes[split + 4..split + 4 + length])?,
        );
    };
    counter.fetch_add(1, Ordering::SeqCst);
    let (reply_tx, reply_rx) = oneshot::channel();
    let (delivery_tx, delivery_rx) = oneshot::channel();
    sender
        .send(Captured {
            headers,
            body,
            reply: reply_tx,
            delivery: delivery_rx,
        })
        .await
        .map_err(|_| AppError::Other("Drawing fixture receiver closed".into()))?;
    if let Ok(body) = reply_rx.await {
        let headers = format!(
            "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
            body.len()
        );
        // A cancelled request may have closed its socket; delivery still fences
        // the fixture writer so the terminal snapshot can be checked afterwards.
        let _ = socket.write_all(headers.as_bytes()).await;
        let _ = socket.write_all(&body).await;
        let _ = socket.shutdown().await;
    }
    let _ = delivery_tx.send(());
    Ok(())
}
async fn answer(request: Captured, bytes: &[u8]) -> Result<()> {
    request
        .reply
        .send(serde_json::to_vec(
            &json!({"data":[{"b64_json":STANDARD.encode(bytes)}]}),
        )?)
        .map_err(|_| AppError::Other("Drawing reply waiter closed".into()))?;
    tokio::time::timeout(Duration::from_secs(5), request.delivery)
        .await
        .map_err(|_| AppError::Other("Drawing reply delivery timed out".into()))?
        .map_err(|_| AppError::Other("Drawing delivery channel closed".into()))
}
async fn read(runtime: &AppRuntime, id: &str) -> Result<DrawingJob> {
    Ok(serde_json::from_value(
        command(
            runtime,
            CommandKind::SettingsRead,
            json!({"scope":"stardust_drawing_job","job_id":id}),
        )
        .await?,
    )?)
}
async fn settled(runtime: &AppRuntime, id: &str) -> Result<DrawingJob> {
    tokio::time::timeout(Duration::from_secs(5), async {
        loop {
            let job = read(runtime, id).await?;
            if !job.status.is_active() {
                return Ok(job);
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .map_err(|_| AppError::Other("Drawing did not settle".into()))?
}
async fn start(
    runtime: &AppRuntime,
    model: &str,
    prompt: &str,
    options: Value,
    owned: &mut Vec<String>,
) -> Result<DrawingJob> {
    let job:DrawingJob=serde_json::from_value(write(runtime,json!({"action":"stardust_drawing_start","prompt":prompt,"route":{"provider":"fixture","model":model},"options":options})).await?)?;
    owned.push(job.id.clone());
    Ok(job)
}
fn optional_bytes(path: &Path) -> Result<Option<Vec<u8>>> {
    match std::fs::read(path) {
        Ok(bytes) => Ok(Some(bytes)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e.into()),
    }
}
async fn run_inner(
    runtime: &AppRuntime,
    root: &Path,
    baseline: &RuntimeConfig,
    owned: &mut Vec<String>,
    installed: &mut Option<Value>,
) -> Result<Value> {
    let memory_before = serde_json::to_value(runtime.repo.get_memory_snapshot(10)?)?;
    let characters_before = serde_json::to_value(runtime.repo.get_all_character_states()?)?;
    let workbench = root.join("Data/Runtime/Stardust/workbench.json");
    let resources = root.join("Data/Runtime/Stardust/resources/catalog.json");
    let unrelated_before = (optional_bytes(&workbench)?, optional_bytes(&resources)?);
    let mut server = Server::new().await?;
    let old = baseline
        .providers
        .get("fixture")
        .ok_or_else(|| AppError::Other("Reliability fixture provider missing".into()))?;
    let published=write(runtime,json!({"action":"upsert_provider_config","provider_id":"fixture","expected_provider":old,"provider":{"base_url":server.base_url,"api_key":"drawing-first-key","timeout_seconds":5,"max_tokens":512,"temperature":0.0}})).await?;
    *installed = Some(published["providers"]["fixture"].clone());
    let prompt = "  NATIVE_DRAWING_LITERAL violet comet\n ";
    let first = start(
        runtime,
        "native-image",
        prompt,
        json!({"size":"1024x1536","quality":"high"}),
        owned,
    )
    .await?;
    require(
        first.status == DrawingStatus::Queued
            && first.seq == 0
            && first.revision == 1
            && first.prompt == prompt,
        "queued acceptance changed input or IDs",
    )?;
    let job_root = root.join("Data/Runtime/Stardust/drawing");
    let catalog = job_root.join("jobs.json");
    let persisted: Value = serde_json::from_slice(&std::fs::read(&catalog)?)?;
    require(
        persisted["jobs"][&first.id]["prompt"] == prompt,
        "input not durable before provider result",
    )?;
    let request = server.next().await?;
    require(
        request.body
            == json!({"model":"native-image","prompt":prompt,"n":1,"size":"1024x1536","quality":"high"})
            && request
                .headers
                .to_lowercase()
                .contains("bearer drawing-first-key"),
        "explicit route/options/literal request changed",
    )?;
    let pixels = png();
    answer(request, &pixels).await?;
    let complete = settled(runtime, &first.id).await?;
    require(
        complete.status == DrawingStatus::Completed && complete.seq == 2 && complete.revision == 3,
        "valid drawing did not complete monotonically",
    )?;
    let image: DrawingImage = serde_json::from_value(
        command(
            runtime,
            CommandKind::SettingsRead,
            json!({"scope":"stardust_drawing_image","job_id":first.id}),
        )
        .await?,
    )?;
    let artifact = image
        .job
        .artifact
        .as_ref()
        .ok_or_else(|| AppError::Other("Drawing artifact missing".into()))?;
    require(
        image.job == complete
            && STANDARD
                .decode(image.original_base64)
                .map_err(|e| AppError::Other(e.to_string()))?
                == pixels
            && artifact.mime_type == "image/png"
            && artifact.width == 1
            && artifact.height == 1
            && artifact.byte_len == pixels.len()
            && artifact.content_hash == hash(&pixels),
        "original image/hash/dimensions preview mismatch",
    )?;
    let reopened = JsonStardustDrawingStore::open(&job_root)?;
    require(
        reopened.get(&first.id)? == complete && reopened.read_image(&first.id)?.job == complete,
        "reopen changed completed image",
    )?;
    drop(reopened);
    for invalid in [
        json!({"action":"stardust_drawing_start","prompt":"","route":{"provider":"fixture","model":"native-image"}}),
        json!({"action":"stardust_drawing_start","prompt":"bad","route":{"provider":"missing","model":"native-image"}}),
        json!({"action":"stardust_drawing_start","prompt":"bad","route":{"provider":"fixture","model":"native-image"},"options":{"size":"4096x4096"}}),
    ] {
        rejected(runtime, &catalog, invalid).await?;
    }
    require(
        server.count.load(Ordering::SeqCst) == 1,
        "rejected request used provider",
    )?;
    let malformed = start(runtime, "malformed-image", "bad pixels", json!({}), owned).await?;
    answer(server.next().await?, &pixels[..33]).await?;
    let failed = settled(runtime, &malformed.id).await?;
    require(
        failed.status == DrawingStatus::Failed
            && failed.artifact.is_none()
            && failed.error.is_some(),
        "truncated pixels were accepted or failure lost",
    )?;
    let rotated=write(runtime,json!({"action":"upsert_provider_config","provider_id":"fixture","expected_provider":installed.as_ref().unwrap(),"provider":{"base_url":server.base_url,"api_key":"drawing-rotated-key","timeout_seconds":5,"max_tokens":512,"temperature":0.0}})).await?;
    *installed = Some(rotated["providers"]["fixture"].clone());
    let second = start(
        runtime,
        "rotated-image",
        "second",
        json!({"size":"auto","quality":"auto"}),
        owned,
    )
    .await?;
    let request = server.next().await?;
    require(
        request.body == json!({"model":"rotated-image","prompt":"second","n":1})
            && request
                .headers
                .to_lowercase()
                .contains("bearer drawing-rotated-key"),
        "next job reused provider config or emittedauto",
    )?;
    answer(request, &pixels).await?;
    require(
        settled(runtime, &second.id).await?.status == DrawingStatus::Completed,
        "rotated generation failed",
    )?;
    let deleted = write(
        runtime,
        json!({"action":"stardust_drawing_delete","job_id":first.id}),
    )
    .await?;
    require(
        deleted["success"] == true
            && runtime.stardust.drawing()?.read_job(&first.id).is_err()
            && runtime.stardust.drawing()?.read_image(&second.id).is_ok(),
        "delete damaged another job sharing image",
    )?;
    let cancelled = start(runtime, "held-cancel", "cancel", json!({}), owned).await?;
    let held = server.next().await?;
    let independent = start(runtime, "independent", "survives", json!({}), owned).await?;
    let peer = server.next().await?;
    let cancel: DrawingJob = serde_json::from_value(
        write(
            runtime,
            json!({"action":"stardust_drawing_cancel","job_id":cancelled.id}),
        )
        .await?,
    )?;
    require(
        cancel.status == DrawingStatus::Cancelled && cancel.artifact.is_none(),
        "cancel was not durably terminal",
    )?;
    answer(held, &pixels).await?;
    answer(peer, &pixels).await?;
    require(
        settled(runtime, &independent.id).await?.status == DrawingStatus::Completed
            && read(runtime, &cancelled.id).await? == cancel,
        "late result changed cancelled job or cancelled peer",
    )?;
    let removed = start(runtime, "held-delete", "delete active", json!({}), owned).await?;
    let held = server.next().await?;
    write(
        runtime,
        json!({"action":"stardust_drawing_delete","job_id":removed.id}),
    )
    .await?;
    answer(held, &pixels).await?;
    require(
        runtime.stardust.drawing()?.read_job(&removed.id).is_err(),
        "late result resurrected deleted job",
    )?;
    // Simulate a crash in a separate owned ledger; reopening never executes it.
    let recovery_root = root.join("drawing-restart-proof");
    let recovery = JsonStardustDrawingStore::open(&recovery_root)?;
    let mut orphan = first.clone();
    orphan.id = new_protocol_id("drawing-crash");
    recovery.create(orphan.clone())?;
    drop(recovery);
    let before = server.count.load(Ordering::SeqCst);
    let recovery = JsonStardustDrawingStore::open(&recovery_root)?;
    let interrupted = recovery.get(&orphan.id)?;
    require(
        interrupted.status == DrawingStatus::Interrupted
            && interrupted.seq == 1
            && interrupted.revision == 2
            && interrupted.artifact.is_none()
            && server.count.load(Ordering::SeqCst) == before,
        "restart replayed generation or left active job",
    )?;
    drop(recovery);
    let jobs: Vec<DrawingJob> = serde_json::from_value(
        command(
            runtime,
            CommandKind::SettingsRead,
            json!({"scope":"stardust_drawing_jobs"}),
        )
        .await?,
    )?;
    require(
        jobs.iter().all(|job| !job.status.is_active())
            && jobs.iter().any(|job| job.id == second.id),
        "job list lost durable state",
    )?;
    write(
        runtime,
        json!({"action":"stardust_drawing_delete","job_id":second.id}),
    )
    .await?;
    require(
        runtime
            .stardust
            .drawing()?
            .read_image(&independent.id)
            .is_ok(),
        "shared image removed prematurely",
    )?;
    write(
        runtime,
        json!({"action":"stardust_drawing_delete","job_id":independent.id}),
    )
    .await?;
    require(
        !job_root
            .join("artifacts")
            .join(format!("{}.blob", hash(&pixels)))
            .exists(),
        "last owned image not reclaimed",
    )?;
    let memory_after = serde_json::to_value(runtime.repo.get_memory_snapshot(10)?)?;
    require(
        memory_after["counts"]["security_audit_log"]
            .as_i64()
            .unwrap_or(0)
            > memory_before["counts"]["security_audit_log"]
                .as_i64()
                .unwrap_or(0),
        "drawing bypassed audit",
    )?;
    require(
        memory_domain_snapshot(memory_after) == memory_domain_snapshot(memory_before)
            && serde_json::to_value(runtime.repo.get_all_character_states()?)? == characters_before
            && unrelated_before == (optional_bytes(&workbench)?, optional_bytes(&resources)?),
        "drawing changed other owner/workspace records",
    )?;
    let mut current = serde_json::to_value(runtime.current_runtime_config())?;
    let mut original = serde_json::to_value(baseline)?;
    current["providers"]
        .as_object_mut()
        .unwrap()
        .remove("fixture");
    original["providers"]
        .as_object_mut()
        .unwrap()
        .remove("fixture");
    require(
        current == original,
        "drawing changed unrelated settings/providers",
    )?;
    Ok(
        json!({"runtime_command_path":true,"literal_prompt_explicit_route_options":true,"fresh_provider_rotation":true,"queued_durable_acceptance":true,"real_png_hash_preview":true,"shared_artifact_delete_retains_other_job":true,"invalid_request_byte_identical_no_network":true,"malformed_pixels_failed_no_artifact":true,"cancel_late_result_fenced":true,"active_delete_late_result_fenced":true,"independent_job_survives_cancel":true,"reopen_preserves_completed_artifact":true,"restart_interrupts_without_replay":true,"artifact_delete_reclaims_owned_bytes":true,"lumos_memory_settings_unchanged":true,"authorization_audit_ledger_retained":true}),
    )
}
pub async fn run(runtime: &AppRuntime, root: &Path) -> Result<Value> {
    require(
        root.parent() == Some(std::env::temp_dir().as_path())
            && root
                .file_name()
                .is_some_and(|name| name.to_string_lossy().starts_with("elaina-reliability")),
        "root is not an owned disposable reliability fixture",
    )?;
    require(
        runtime.stardust.drawing()?.list_jobs()?.is_empty(),
        "fixture requires empty owned drawing ledger",
    )?;
    let baseline = load_runtime_config(&root.join("Config"))?;
    let mut owned = Vec::new();
    let mut installed = None;
    let result = run_inner(runtime, root, &baseline, &mut owned, &mut installed).await;
    let restore=async {
        for id in owned{runtime.stardust.drawing()?.delete(&id)?;}
        if let Some(expected)=installed{write(runtime,json!({"action":"upsert_provider_config","provider_id":"fixture","provider":baseline.providers["fixture"],"expected_provider":expected})).await?;}
        Ok::<(),AppError>(())
    }.await;
    match (result, restore) {
        (Ok(report), Ok(())) => Ok(report),
        (Err(error), Ok(())) | (Ok(_), Err(error)) => Err(error),
        (Err(error), Err(restore)) => Err(AppError::Other(format!(
            "{error}; drawing fixture restore failed: {restore}"
        ))),
    }
}
fn png() -> Vec<u8> {
    use std::io::Write;
    fn chunk(out: &mut Vec<u8>, kind: &[u8; 4], bytes: &[u8]) {
        out.extend((bytes.len() as u32).to_be_bytes());
        out.extend(kind);
        out.extend(bytes);
        let mut crc = crc32fast::Hasher::new();
        crc.update(kind);
        crc.update(bytes);
        out.extend(crc.finalize().to_be_bytes());
    }
    let mut out = b"\x89PNG\r\n\x1a\n".to_vec();
    chunk(&mut out, b"IHDR", &[0, 0, 0, 1, 0, 0, 0, 1, 8, 6, 0, 0, 0]);
    let mut z = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::default());
    z.write_all(&[0, 1, 2, 3, 255]).unwrap();
    chunk(&mut out, b"IDAT", &z.finish().unwrap());
    chunk(&mut out, b"IEND", &[]);
    out
}
