use crate::infra::{
    blob_store::content_hash,
    database::postgres_workbench::{
        drawing::{DrawingChange, MAX_DRAWING_IMAGE_BYTES},
        PostgresWorkbenchRepository,
    },
    loader::config::RuntimeConfig,
    providers::image_generation::{generate_for_route, validate_request},
};
use crate::interface::{new_protocol_id, stardust_drawing::*};
use crate::{AppError, Result};
use base64::{engine::general_purpose::STANDARD, Engine};
use image::{ImageDecoder, ImageFormat, ImageReader, Limits};
use std::{
    collections::HashMap,
    io::Cursor,
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, Mutex,
    },
};
use tokio::sync::{Notify, Semaphore};
type Configuration = Arc<dyn Fn() -> RuntimeConfig + Send + Sync>;
/// Error of a job whose worker is gone although the application kept running.
const LOST_WORKER: &str =
    "Drawing stopped before its final result could be saved. Retry explicitly to create a new job.";
struct Cancellation {
    flag: AtomicBool,
    notify: Notify,
}
impl Cancellation {
    fn cancel(&self) {
        self.flag.store(true, Ordering::Release);
        self.notify.notify_one();
    }
    async fn cancelled(&self) {
        loop {
            let notified = self.notify.notified();
            if self.flag.load(Ordering::Acquire) {
                return;
            }
            notified.await;
        }
    }
}
/// Drawing jobs stored in PostgreSQL; images live in the repository's blob
/// store. Constructing the service interrupts jobs a previous run left active.
pub struct StardustDrawingService {
    store: Arc<PostgresWorkbenchRepository>,
    config: Configuration,
    operations: Mutex<HashMap<String, Arc<Cancellation>>>,
    decode_slots: Arc<Semaphore>,
}
impl StardustDrawingService {
    pub fn new(store: Arc<PostgresWorkbenchRepository>, config: Configuration) -> Result<Arc<Self>> {
        let interrupted = store.interrupt_active_drawing_jobs(DRAWING_RESTART_INTERRUPTED)?;
        if interrupted > 0 {
            tracing::info!(interrupted, "Interrupted drawing jobs left active by the last run");
        }
        Ok(Arc::new(Self {
            store,
            config,
            operations: Mutex::new(HashMap::new()),
            decode_slots: Arc::new(Semaphore::new(2)),
        }))
    }
    pub fn list_jobs(&self) -> Result<Vec<DrawingJob>> {
        let operations = self.operations.lock().map_err(lock_error)?;
        let jobs = self.store.list_drawing_jobs()?;
        if !jobs
            .iter()
            .any(|job| job.status.is_active() && !operations.contains_key(&job.id))
        {
            return Ok(jobs);
        }
        for job in &jobs {
            self.reconcile(&job.id, &operations)?;
        }
        self.store.list_drawing_jobs()
    }
    pub fn read_job(&self, id: &str) -> Result<DrawingJob> {
        let operations = self.operations.lock().map_err(lock_error)?;
        self.reconcile(id, &operations)
    }
    pub fn read_image(&self, id: &str) -> Result<DrawingImage> {
        let operations = self.operations.lock().map_err(lock_error)?;
        let job = self.reconcile(id, &operations)?;
        if job.status != DrawingStatus::Completed {
            return Err(AppError::Config(
                "Drawing image is available only for a completed job".into(),
            ));
        }
        let artifact = job
            .artifact
            .as_ref()
            .ok_or_else(|| AppError::Config("Drawing image metadata missing".into()))?;
        let bytes = self
            .store
            .read_blob(&artifact.content_hash, MAX_DRAWING_IMAGE_BYTES)?;
        if bytes.len() != artifact.byte_len {
            return Err(AppError::Config("Drawing image size mismatch".into()));
        }
        Ok(DrawingImage {
            job,
            original_base64: STANDARD.encode(bytes),
        })
    }
    /// The stored job; an active job without a worker in this service is
    /// interrupted first.
    fn reconcile(
        &self,
        id: &str,
        operations: &HashMap<String, Arc<Cancellation>>,
    ) -> Result<DrawingJob> {
        let job = self.job(id)?;
        if job.status.is_active() && !operations.contains_key(id) {
            self.store
                .transition_drawing_job(id, DrawingChange::Interrupt(LOST_WORKER.into()))
        } else {
            Ok(job)
        }
    }
    fn job(&self, id: &str) -> Result<DrawingJob> {
        self.store
            .drawing_job(id)?
            .ok_or_else(|| AppError::NotFound(format!("Drawing job '{id}' not found")))
    }
    pub async fn start(self: &Arc<Self>, request: &DrawingRequest) -> Result<DrawingJob> {
        self.start_in_workspace(request, crate::domain::stardust::workspaces::DEFAULT_WORKSPACE_ID)
            .await
    }
    pub async fn start_in_workspace(
        self: &Arc<Self>,
        request: &DrawingRequest,
        workspace_id: &str,
    ) -> Result<DrawingJob> {
        crate::domain::stardust::workspaces::validate_workspace_id(workspace_id)?;
        let config = (self.config)();
        validate_request(&config, &request.route, &request.options, &request.prompt)?;
        let mut operations = self.operations.lock().map_err(lock_error)?;
        if operations.len() >= 4 {
            return Err(AppError::Other(
                "Four drawing jobs are already active; cancel or wait before starting another."
                    .into(),
            ));
        }
        let now = chrono::Utc::now().to_rfc3339();
        let job = DrawingJob {
            id: new_protocol_id("drawing"),
            workspace_id: workspace_id.into(),
            prompt: request.prompt.clone(),
            route: request.route.clone(),
            options: request.options.clone(),
            status: DrawingStatus::Queued,
            seq: 0,
            revision: 1,
            error: None,
            artifact: None,
            created_at: now.clone(),
            updated_at: now,
        };
        self.store.insert_drawing_job(&job)?;
        let token = Arc::new(Cancellation {
            flag: AtomicBool::new(false),
            notify: Notify::new(),
        });
        operations.insert(job.id.clone(), token.clone());
        drop(operations);
        let service = self.clone();
        let id = job.id.clone();
        let request = request.clone();
        tokio::spawn(async move {
            service.run(&id, &token, &config, &request).await;
            if let Ok(mut operations) = service.operations.lock() {
                if operations
                    .get(&id)
                    .is_some_and(|old| Arc::ptr_eq(old, &token))
                {
                    operations.remove(&id);
                }
            }
        });
        Ok(job)
    }
    pub fn cancel(&self, id: &str) -> Result<DrawingJob> {
        let operations = self.operations.lock().map_err(lock_error)?;
        let job = self.job(id)?;
        if !job.status.is_active() {
            return Ok(job);
        }
        let job = self
            .store
            .transition_drawing_job(id, DrawingChange::Cancel)?;
        if let Some(token) = operations.get(id) {
            token.cancel();
        }
        Ok(job)
    }
    pub fn delete(&self, id: &str) -> Result<bool> {
        let operations = self.operations.lock().map_err(lock_error)?;
        let deleted = self.store.delete_drawing_job(id)?;
        if deleted {
            if let Some(token) = operations.get(id) {
                token.cancel();
            }
        }
        Ok(deleted)
    }
    async fn run(
        &self,
        id: &str,
        token: &Cancellation,
        config: &RuntimeConfig,
        request: &DrawingRequest,
    ) {
        if token.flag.load(Ordering::Acquire) {
            return;
        }
        let started = (|| -> Result<()> {
            let _operations = self.operations.lock().map_err(lock_error)?;
            if token.flag.load(Ordering::Acquire) {
                return Err(AppError::Other("Drawing cancelled".into()));
            }
            self.store
                .transition_drawing_job(id, DrawingChange::Start)?;
            Ok(())
        })();
        if started.is_err() {
            return;
        }
        let result = tokio::select! {biased;_=token.cancelled()=>return,result=self.generate(config,request,token)=>result};
        let Ok(_operations) = self.operations.lock() else {
            return;
        };
        if token.flag.load(Ordering::Acquire) {
            return;
        }
        let outcome = result.and_then(|(bytes, artifact)| {
            self.store.complete_drawing_job(id, &bytes, artifact)
        });
        if let Err(error) = outcome {
            let message = error.to_string().chars().take(2000).collect();
            let _ = self
                .store
                .transition_drawing_job(id, DrawingChange::Fail(message));
        }
    }
    async fn generate(
        &self,
        config: &RuntimeConfig,
        request: &DrawingRequest,
        token: &Cancellation,
    ) -> Result<(Vec<u8>, DrawingArtifact)> {
        let image =
            generate_for_route(config, &request.route, &request.options, &request.prompt).await?;
        let permit = tokio::select! {biased;_=token.cancelled()=>return Err(AppError::Other("Drawing cancelled".into())),permit=self.decode_slots.clone().acquire_owned()=>permit.map_err(|_|AppError::Other("Drawing decoder unavailable".into()))?};
        tokio::task::spawn_blocking(move || {
            let _permit = permit;
            let result = std::panic::catch_unwind(|| decode(&image.bytes))
                .map_err(|_| invalid("Image decoder failed for malformed data"))??;
            Ok((image.bytes, result))
        })
        .await
        .map_err(|e| invalid(&format!("Drawing decode worker failed: {e}")))?
    }
    #[cfg(test)]
    pub(super) fn active_operation_count(&self) -> usize {
        self.operations.lock().unwrap().len()
    }
}
pub(super) fn decode(bytes: &[u8]) -> Result<DrawingArtifact> {
    if bytes.is_empty() || bytes.len() > 16 * 1024 * 1024 {
        return Err(invalid("Generated image exceeds16MiB or is empty"));
    }
    let format = image::guess_format(bytes).map_err(|e| invalid(&e.to_string()))?;
    let mime = match format {
        ImageFormat::Png => "image/png",
        ImageFormat::Jpeg => "image/jpeg",
        ImageFormat::WebP => "image/webp",
        _ => {
            return Err(invalid(
                "Only static PNG/JPEG/WebP drawing images are supported",
            ));
        }
    };
    validate_chunks(bytes, format)?;
    let mut reader = ImageReader::with_format(Cursor::new(bytes), format);
    let mut limits = Limits::default();
    limits.max_image_width = Some(8192);
    limits.max_image_height = Some(8192);
    limits.max_alloc = Some(64 * 1024 * 1024);
    reader.limits(limits);
    let decoder = reader.into_decoder().map_err(|e| invalid(&e.to_string()))?;
    let (width, height) = decoder.dimensions();
    let total = decoder.total_bytes();
    if width == 0
        || height == 0
        || width > 8192
        || height > 8192
        || u64::from(width) * u64::from(height) > 16 * 1024 * 1024
        || total > 64 * 1024 * 1024
    {
        return Err(invalid(
            "Drawing dimensions/pixel allocation exceed decoding limits",
        ));
    }
    let mut pixels = vec![0; total as usize];
    decoder
        .read_image(&mut pixels)
        .map_err(|e| invalid(&e.to_string()))?;
    Ok(DrawingArtifact {
        mime_type: mime.into(),
        width,
        height,
        content_hash: content_hash(bytes),
        byte_len: bytes.len(),
    })
}
fn validate_chunks(bytes: &[u8], format: ImageFormat) -> Result<()> {
    let (mut position, padding) = match format {
        ImageFormat::Png => (8, 0),
        ImageFormat::WebP => (12, 1),
        _ => return Ok(()),
    };
    if format == ImageFormat::WebP
        && bytes
            .get(4..8)
            .map(|b| u32::from_le_bytes(b.try_into().unwrap()) as usize + 8)
            != Some(bytes.len())
    {
        return Err(invalid("WebP RIFF size mismatch"));
    }
    let mut png_end = false;
    while position < bytes.len() {
        let header = bytes
            .get(position..position + 8)
            .ok_or_else(|| invalid("Truncated drawing chunk"))?;
        let (length, kind) = if format == ImageFormat::Png {
            (
                u32::from_be_bytes(header[..4].try_into().unwrap()) as usize,
                &header[4..],
            )
        } else {
            (
                u32::from_le_bytes(header[4..].try_into().unwrap()) as usize,
                &header[..4],
            )
        };
        if matches!(kind, b"acTL" | b"ANIM" | b"ANMF") {
            return Err(invalid("Animated drawing output is unsupported"));
        }
        if format == ImageFormat::Png {
            if position == 8 && (kind != b"IHDR" || length != 13) {
                return Err(invalid("Drawing PNG must start with one IHDR"));
            }
            if position != 8 && kind == b"IHDR" {
                return Err(invalid("Drawing PNG has duplicate IHDR"));
            }
            if png_end || kind == b"IEND" && length != 0 {
                return Err(invalid("Drawing PNG has invalid final IEND"));
            }
            png_end = kind == b"IEND";
        }
        position = position
            .checked_add(if format == ImageFormat::Png { 12 } else { 8 })
            .and_then(|p| p.checked_add(length))
            .and_then(|p| p.checked_add(length & padding))
            .ok_or_else(|| invalid("Drawing chunk overflow"))?;
        if position > bytes.len() {
            return Err(invalid("Truncated drawing data"));
        }
        if format == ImageFormat::Png {
            let crc_start = position - 4;
            let crc = u32::from_be_bytes(bytes[crc_start..position].try_into().unwrap());
            if crc32fast::hash(&bytes[crc_start - length - 4..crc_start]) != crc {
                return Err(invalid("Drawing PNG CRC mismatch"));
            }
        }
    }
    if format == ImageFormat::Png && !png_end {
        return Err(invalid("Drawing PNG is missing final IEND"));
    }
    Ok(())
}
fn invalid(message: &str) -> AppError {
    AppError::Parse(format!("drawing_image_invalid: {message}"))
}
fn lock_error<T>(_: std::sync::PoisonError<T>) -> AppError {
    AppError::Other("Drawing operation lock poisoned".into())
}
