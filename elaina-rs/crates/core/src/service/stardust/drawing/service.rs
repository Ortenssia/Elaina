use crate::infra::{
    database::json_stardust_drawing::{hash, JsonStardustDrawingStore},
    loader::config::RuntimeConfig,
    providers::image_generation::{generate_for_route, validate_request},
};
use crate::interface::{new_protocol_id, stardust_drawing::*};
use crate::{AppError, Result};
use image::{ImageDecoder, ImageFormat, ImageReader, Limits};
use std::{
    collections::HashMap,
    io::Cursor,
    path::Path,
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, Mutex,
    },
};
use tokio::sync::{Notify, Semaphore};
type Configuration = Arc<dyn Fn() -> RuntimeConfig + Send + Sync>;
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
pub struct StardustDrawingService {
    pub store: Arc<JsonStardustDrawingStore>,
    config: Configuration,
    operations: Mutex<HashMap<String, Arc<Cancellation>>>,
    decode_slots: Arc<Semaphore>,
}
impl StardustDrawingService {
    pub fn new(root: &Path, config: Configuration) -> Result<Arc<Self>> {
        Ok(Arc::new(Self {
            store: Arc::new(JsonStardustDrawingStore::open(
                root.join("Data")
                    .join("Runtime")
                    .join("Stardust")
                    .join("drawing"),
            )?),
            config,
            operations: Mutex::new(HashMap::new()),
            decode_slots: Arc::new(Semaphore::new(2)),
        }))
    }
    pub fn list_jobs(&self) -> Result<Vec<DrawingJob>> {
        let operations = self.operations.lock().map_err(lock_error)?;
        for job in self.store.list()? {
            self.reconcile(&job.id, &operations)?;
        }
        self.store.list()
    }
    pub fn read_job(&self, id: &str) -> Result<DrawingJob> {
        let operations = self.operations.lock().map_err(lock_error)?;
        self.reconcile(id, &operations)
    }
    pub fn read_image(&self, id: &str) -> Result<DrawingImage> {
        let operations = self.operations.lock().map_err(lock_error)?;
        self.reconcile(id, &operations)?;
        self.store.read_image(id)
    }
    fn reconcile(
        &self,
        id: &str,
        operations: &HashMap<String, Arc<Cancellation>>,
    ) -> Result<DrawingJob> {
        let job = self.store.get(id)?;
        if job.status.is_active() && !operations.contains_key(id) {
            self.store.update(id,|job|{job.status=DrawingStatus::Interrupted;job.error=Some("Drawing stopped before its final result could be saved. Retry explicitly to create a new job.".into());Ok(())})
        } else {
            Ok(job)
        }
    }
    pub async fn start(self: &Arc<Self>, request: &DrawingRequest) -> Result<DrawingJob> {
        self.start_in_workspace(request, crate::infra::loader::config::DEFAULT_WORKSPACE_ID)
            .await
    }
    pub async fn start_in_workspace(
        self: &Arc<Self>,
        request: &DrawingRequest,
        workspace_id: &str,
    ) -> Result<DrawingJob> {
        crate::infra::loader::config::validate_workspace_id(workspace_id)?;
        let config = (self.config)();
        validate_request(&config, &request.route, &request.options, &request.prompt)?;
        let mut operations = self.operations.lock().map_err(lock_error)?;
        // Reconcile failed disk publications before admitting another job.
        for job in self.store.list()? {
            self.reconcile(&job.id, &operations)?;
        }
        if operations.len() >= 4 {
            return Err(AppError::Other(
                "Four drawing jobs are already active; cancel or wait before starting another."
                    .into(),
            ));
        }
        let now = chrono::Utc::now().to_rfc3339();
        let job = self.store.create(DrawingJob {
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
        })?;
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
        let job = self.store.get(id)?;
        if !job.status.is_active() {
            return Ok(job);
        }
        let job = self.store.update(id, |job| {
            job.status = DrawingStatus::Cancelled;
            job.error = None;
            Ok(())
        })?;
        if let Some(token) = operations.get(id) {
            token.cancel();
        }
        Ok(job)
    }
    pub fn delete(&self, id: &str) -> Result<bool> {
        let operations = self.operations.lock().map_err(lock_error)?;
        let deleted = self.store.delete(id)?;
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
            self.store.update(id, |job| {
                job.status = DrawingStatus::Running;
                Ok(())
            })?;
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
        match result {
            Ok((bytes, artifact)) => {
                if let Err(error) = self.store.complete(id, &bytes, artifact) {
                    let message = error.to_string().chars().take(2000).collect();
                    let _ = self.store.update(id, |job| {
                        job.status = DrawingStatus::Failed;
                        job.error = Some(message);
                        Ok(())
                    });
                }
            }
            Err(error) => {
                let message = error.to_string().chars().take(2000).collect();
                let _ = self.store.update(id, |job| {
                    job.status = DrawingStatus::Failed;
                    job.error = Some(message);
                    Ok(())
                });
            }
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
        content_hash: hash(bytes),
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
