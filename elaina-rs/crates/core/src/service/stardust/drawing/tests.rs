use super::service::*;
use crate::infra::database::json_stardust_drawing::{hash, JsonStardustDrawingStore};
use crate::infra::loader::config::{ProviderApiType, ProviderConfig, RuntimeConfig};
use crate::interface::{new_protocol_id, stardust_drawing::*};
use base64::{engine::general_purpose::STANDARD, Engine};
use image::{codecs::png::PngEncoder, ExtendedColorType, ImageEncoder};
use serde_json::{json, Value};
use std::{
    path::PathBuf,
    sync::{
        atomic::{AtomicUsize, Ordering},
        Arc, Mutex,
    },
    time::Duration,
};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::TcpListener,
    sync::{mpsc, oneshot},
    task::JoinSet,
};

struct Captured {
    body: Value,
    headers: String,
    answer: oneshot::Sender<(u16, Vec<u8>)>,
}
struct HttpFixture {
    url: String,
    requests: mpsc::UnboundedReceiver<Captured>,
    count: Arc<AtomicUsize>,
    task: tokio::task::JoinHandle<()>,
}
impl HttpFixture {
    async fn new() -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}/v1", listener.local_addr().unwrap());
        let (tx, requests) = mpsc::unbounded_channel();
        let count = Arc::new(AtomicUsize::new(0));
        let counter = count.clone();
        let task = tokio::spawn(async move {
            let mut children = JoinSet::new();
            loop {
                tokio::select! {
                    accepted=listener.accept()=>{let Ok((mut socket,_))=accepted else {break};let tx=tx.clone();let counter=counter.clone();children.spawn(async move {
                        let mut bytes=Vec::new();let mut buffer=[0;4096];
                        let(headers,body)=loop {
                            let read=socket.read(&mut buffer).await.unwrap();if read==0{return;}bytes.extend_from_slice(&buffer[..read]);assert!(bytes.len()<=512*1024);
                            let Some(end)=bytes.windows(4).position(|w|w==b"\r\n\r\n")else{continue};
                            let headers=String::from_utf8(bytes[..end].to_vec()).unwrap();let length=headers.lines().find_map(|l|l.to_ascii_lowercase().strip_prefix("content-length: ").map(str::to_owned)).unwrap().parse::<usize>().unwrap();
                            if bytes.len()<end+4+length{continue;}break(headers,serde_json::from_slice::<Value>(&bytes[end+4..end+4+length]).unwrap());
                        };
                        counter.fetch_add(1,Ordering::SeqCst);let(answer,rx)=oneshot::channel();if tx.send(Captured{body,headers,answer}).is_err(){return;}
                        let Ok((status,body))=rx.await else{return};
                        let head=format!("HTTP/1.1 {status} Result\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",body.len());
                        let _=socket.write_all(head.as_bytes()).await;let _=socket.write_all(&body).await;
                    });},
                    _=children.join_next(),if !children.is_empty()=>{}
                }
            }
        });
        Self {
            url,
            requests,
            count,
            task,
        }
    }
    async fn next(&mut self) -> Captured {
        tokio::time::timeout(Duration::from_secs(5), self.requests.recv())
            .await
            .unwrap()
            .unwrap()
    }
}
impl Drop for HttpFixture {
    fn drop(&mut self) {
        self.task.abort();
    }
}
struct LocalRoot {
    path: PathBuf,
    marker: String,
}
impl LocalRoot {
    fn new() -> Self {
        let marker = new_protocol_id("elaina-drawing-test");
        let path = std::env::temp_dir().join(&marker);
        std::fs::create_dir(&path).unwrap();
        std::fs::write(path.join("owned-test-root"), &marker).unwrap();
        Self { path, marker }
    }
}
impl Drop for LocalRoot {
    fn drop(&mut self) {
        if self.path.parent() == Some(std::env::temp_dir().as_path())
            && std::fs::read_to_string(self.path.join("owned-test-root"))
                .ok()
                .as_deref()
                == Some(self.marker.as_str())
        {
            let _ = std::fs::remove_dir_all(&self.path);
        }
    }
}
struct Fixture {
    root: LocalRoot,
    config: Arc<Mutex<RuntimeConfig>>,
    service: Arc<StardustDrawingService>,
}
impl Fixture {
    fn new(url: &str) -> Self {
        let root = LocalRoot::new();
        let mut config = RuntimeConfig::default();
        config.providers.clear();
        config.image_primary.provider = "LumosOnly".into();
        config.image_primary.model = "must-not-be-used".into();
        config
            .providers
            .insert("Fixture".into(), provider(url, "fixture-key"));
        let config = Arc::new(Mutex::new(config));
        let source = config.clone();
        let service = StardustDrawingService::new(
            &root.path,
            Arc::new(move || source.lock().unwrap().clone()),
        )
        .unwrap();
        Self {
            root,
            config,
            service,
        }
    }
    fn jobs_path(&self) -> PathBuf {
        self.root
            .path
            .join("Data/Runtime/Stardust/drawing/jobs.json")
    }
    async fn idle(&self) {
        tokio::time::timeout(Duration::from_secs(5), async {
            while self.service.active_operation_count() > 0 {
                tokio::task::yield_now().await
            }
        })
        .await
        .unwrap();
    }
    async fn terminal(&self, id: &str) -> DrawingJob {
        self.idle().await;
        self.service.read_job(id).unwrap()
    }
}
fn provider(url: &str, key: &str) -> ProviderConfig {
    ProviderConfig {
        base_url: url.into(),
        api_key: key.into(),
        api_type: ProviderApiType::OpenaiChat,
        timeout_seconds: 5,
        max_tokens: 10,
        temperature: 0.5,
        model_parameters: Default::default(),
    }
}
fn request(prompt: &str) -> DrawingRequest {
    DrawingRequest {
        prompt: prompt.into(),
        route: DrawingRoute {
            provider: "Fixture".into(),
            model: "image-fixture".into(),
        },
        options: DrawingOptions {
            size: Some("1024x1024".into()),
            quality: Some("standard".into()),
        },
    }
}
fn png() -> Vec<u8> {
    let mut bytes = Vec::new();
    PngEncoder::new(&mut bytes)
        .write_image(&[200, 30, 50], 1, 1, ExtendedColorType::Rgb8)
        .unwrap();
    bytes
}
fn answer(request: Captured, bytes: &[u8]) {
    let _ = request.answer.send((
        200,
        serde_json::to_vec(&json!({"data":[{"b64_json":STANDARD.encode(bytes)}]})).unwrap(),
    ));
}

#[tokio::test]
async fn real_selected_route_literal_prompt_artifact_and_next_provider_snapshot() {
    let mut first = HttpFixture::new().await;
    let mut second = HttpFixture::new().await;
    let fixture = Fixture::new(&first.url);
    let prompt = "  exact drawing\n第二行  ";
    let queued = fixture.service.start(&request(prompt)).await.unwrap();
    assert_eq!(queued.status, DrawingStatus::Queued);
    assert_eq!((queued.seq, queued.revision), (0, 1));
    let captured = first.next().await;
    assert_eq!(captured.body["prompt"], prompt);
    assert_eq!(captured.body["model"], "image-fixture");
    assert_eq!(captured.body["n"], 1);
    assert_eq!(captured.body["size"], "1024x1024");
    assert_eq!(captured.body["quality"], "standard");
    assert!(captured
        .headers
        .to_ascii_lowercase()
        .contains("authorization: bearer fixture-key"));
    assert!(!captured.body.to_string().contains("LumosOnly"));
    fixture
        .config
        .lock()
        .unwrap()
        .providers
        .insert("Fixture".into(), provider(&second.url, "rotated-key"));
    let bytes = png();
    answer(captured, &bytes);
    let completed = fixture.terminal(&queued.id).await;
    assert_eq!(completed.status, DrawingStatus::Completed);
    assert_eq!((completed.seq, completed.revision), (2, 3));
    let image = fixture.service.read_image(&queued.id).unwrap();
    assert_eq!(image.job, completed);
    assert_eq!(STANDARD.decode(image.original_base64).unwrap(), bytes);
    assert_eq!(
        completed.artifact.as_ref().unwrap().content_hash,
        hash(&bytes)
    );
    let mut next_request = request("new request");
    next_request.route.model = "m".repeat(512);
    let second_job = fixture.service.start(&next_request).await.unwrap();
    let captured = second.next().await;
    assert_eq!(captured.body["model"], next_request.route.model);
    assert!(captured
        .headers
        .to_ascii_lowercase()
        .contains("authorization: bearer rotated-key"));
    answer(captured, &bytes);
    assert_eq!(
        fixture.terminal(&second_job.id).await.status,
        DrawingStatus::Completed
    );
    assert_eq!(first.count.load(Ordering::SeqCst), 1);
    assert_eq!(second.count.load(Ordering::SeqCst), 1);
    assert_eq!(
        fixture.service.cancel(&queued.id).unwrap(),
        completed,
        "completed job stays immutable"
    );
    let source = fixture.config.clone();
    let reopened = StardustDrawingService::new(
        &fixture.root.path,
        Arc::new(move || source.lock().unwrap().clone()),
    )
    .unwrap();
    assert_eq!(reopened.read_job(&queued.id).unwrap(), completed);
    assert!(reopened.read_image(&queued.id).is_ok());
}

#[tokio::test]
async fn invalid_routes_options_and_prompt_never_admit_or_call_provider() {
    let http = HttpFixture::new().await;
    let fixture = Fixture::new(&http.url);
    for invalid in [
        request(" "),
        request(&"x".repeat(12001)),
        request("invalid\0prompt"),
        DrawingRequest {
            route: DrawingRoute {
                provider: "Fixture".into(),
                model: "m".repeat(513),
            },
            ..request("ok")
        },
        DrawingRequest {
            route: DrawingRoute {
                provider: "missing".into(),
                model: "m".into(),
            },
            ..request("ok")
        },
        DrawingRequest {
            options: DrawingOptions {
                size: Some("not-a-size".into()),
                quality: None,
            },
            ..request("ok")
        },
        DrawingRequest {
            options: DrawingOptions {
                quality: Some("not-a-quality".into()),
                size: None,
            },
            ..request("ok")
        },
    ] {
        assert!(fixture.service.start(&invalid).await.is_err());
    }
    fixture
        .config
        .lock()
        .unwrap()
        .providers
        .get_mut("Fixture")
        .unwrap()
        .api_type = ProviderApiType::Anthropic;
    assert!(fixture
        .service
        .start(&request("unsupported"))
        .await
        .is_err());
    assert!(fixture.service.list_jobs().unwrap().is_empty());
    assert!(!fixture.jobs_path().exists());
    assert_eq!(http.count.load(Ordering::SeqCst), 0);
}

#[tokio::test]
async fn cancel_and_delete_fence_late_images_without_stopping_another_job() {
    let mut http = HttpFixture::new().await;
    let fixture = Fixture::new(&http.url);
    let first = fixture.service.start(&request("cancel me")).await.unwrap();
    let held = http.next().await;
    let second = fixture.service.start(&request("keep me")).await.unwrap();
    let keep = http.next().await;
    assert_eq!(
        fixture.service.cancel(&first.id).unwrap().status,
        DrawingStatus::Cancelled
    );
    answer(held, &png());
    answer(keep, &png());
    fixture.idle().await;
    assert_eq!(
        fixture.service.read_job(&first.id).unwrap().status,
        DrawingStatus::Cancelled
    );
    assert!(fixture.service.read_image(&first.id).is_err());
    assert_eq!(
        fixture.service.read_job(&second.id).unwrap().status,
        DrawingStatus::Completed
    );
    let third = fixture
        .service
        .start(&request("delete running"))
        .await
        .unwrap();
    let late = http.next().await;
    assert!(fixture.service.delete(&third.id).unwrap());
    answer(late, &png());
    fixture.idle().await;
    assert!(fixture.service.read_job(&third.id).is_err());
    assert!(fixture.service.read_image(&second.id).is_ok());
    assert_eq!(http.count.load(Ordering::SeqCst), 3);
}

#[tokio::test]
async fn malformed_output_and_upstream_error_fail_once_with_explicit_retry_job() {
    let mut http = HttpFixture::new().await;
    let fixture = Fixture::new(&http.url);
    let first = fixture.service.start(&request("bad pixels")).await.unwrap();
    let captured = http.next().await;
    let mut invalid = png();
    invalid.truncate(invalid.len() - 12);
    answer(captured, &invalid);
    let failed = fixture.terminal(&first.id).await;
    assert_eq!(failed.status, DrawingStatus::Failed);
    assert!(failed.artifact.is_none());
    assert!(failed
        .error
        .as_deref()
        .unwrap()
        .contains("drawing_image_invalid"));
    assert!(fixture.service.read_image(&first.id).is_err());
    let second = fixture
        .service
        .start(&request("bad service"))
        .await
        .unwrap();
    http.next()
        .await
        .answer
        .send((500, b"failure".to_vec()))
        .unwrap();
    assert_eq!(
        fixture.terminal(&second.id).await.status,
        DrawingStatus::Failed
    );
    let retry = fixture.service.start(&request("bad pixels")).await.unwrap();
    assert_ne!(retry.id, first.id);
    answer(http.next().await, &png());
    assert_eq!(
        fixture.terminal(&retry.id).await.status,
        DrawingStatus::Completed
    );
    assert_eq!(http.count.load(Ordering::SeqCst), 3);
}

#[tokio::test]
async fn active_limit_and_restart_interruption_never_replay_generation() {
    let mut http = HttpFixture::new().await;
    let fixture = Fixture::new(&http.url);
    let mut jobs = vec![];
    let mut held = vec![];
    for _ in 0..4 {
        jobs.push(fixture.service.start(&request("held")).await.unwrap());
        held.push(http.next().await);
    }
    let before = std::fs::read(fixture.jobs_path()).unwrap();
    assert!(fixture.service.start(&request("fifth")).await.is_err());
    assert_eq!(std::fs::read(fixture.jobs_path()).unwrap(), before);
    // Simulate the persisted state encountered by a new process in a different,
    // isolated root; the first service and its exact drivers remain untouched.
    let restarted = LocalRoot::new();
    let root = restarted.path.join("Data/Runtime/Stardust/drawing");
    std::fs::create_dir_all(&root).unwrap();
    std::fs::write(root.join("jobs.json"), &before).unwrap();
    let cfg = fixture.config.clone();
    let reopened = StardustDrawingService::new(
        &restarted.path,
        Arc::new(move || cfg.lock().unwrap().clone()),
    )
    .unwrap();
    for job in reopened.list_jobs().unwrap() {
        assert_eq!(job.status, DrawingStatus::Interrupted);
        assert!(job.error.is_some());
        assert_eq!(job.revision, job.seq + 1);
    }
    assert_eq!(http.count.load(Ordering::SeqCst), 4);
    for job in jobs {
        fixture.service.cancel(&job.id).unwrap();
    }
    drop(held);
    fixture.idle().await;
}

#[tokio::test]
async fn disk_failure_orphan_recovers_after_restore_without_replay_and_failed_create_preserves_bytes(
) {
    let mut http = HttpFixture::new().await;
    let fixture = Fixture::new(&http.url);
    let job = fixture
        .service
        .start(&request("blocked disk"))
        .await
        .unwrap();
    let captured = http.next().await;
    let path = fixture.jobs_path();
    let before = std::fs::read(&path).unwrap();
    std::fs::remove_file(&path).unwrap();
    std::fs::create_dir(&path).unwrap();
    answer(captured, &png());
    fixture.idle().await;
    assert!(fixture.service.read_job(&job.id).is_err());
    assert!(fixture
        .service
        .start(&request("blocked create"))
        .await
        .is_err());
    assert!(path.is_dir());
    std::fs::remove_dir(&path).unwrap();
    std::fs::write(&path, &before).unwrap();
    let recovered = fixture.service.read_job(&job.id).unwrap();
    assert_eq!(recovered.status, DrawingStatus::Interrupted);
    assert_eq!(http.count.load(Ordering::SeqCst), 1);
    assert!(!fixture
        .root
        .path
        .join("Data/Runtime/Stardust/drawing/artifacts")
        .read_dir()
        .unwrap()
        .any(|entry| entry
            .unwrap()
            .path()
            .extension()
            .is_some_and(|e| e == "blob")));
    let stable = std::fs::read(&path).unwrap();
    assert_eq!(fixture.service.read_job(&job.id).unwrap(), recovered);
    assert_eq!(std::fs::read(&path).unwrap(), stable);
    let retry = fixture
        .service
        .start(&request("explicit retry"))
        .await
        .unwrap();
    answer(http.next().await, &png());
    assert_eq!(
        fixture.terminal(&retry.id).await.status,
        DrawingStatus::Completed
    );
}

#[tokio::test]
async fn shared_artifact_delete_and_failed_catalog_replace_preserve_other_job() {
    let mut http = HttpFixture::new().await;
    let fixture = Fixture::new(&http.url);
    let bytes = png();
    let mut jobs = vec![];
    for _ in 0..2 {
        let job = fixture
            .service
            .start(&request("same output"))
            .await
            .unwrap();
        answer(http.next().await, &bytes);
        fixture.terminal(&job.id).await;
        jobs.push(job);
    }
    assert!(fixture.service.delete(&jobs[0].id).unwrap());
    assert_eq!(
        STANDARD
            .decode(
                fixture
                    .service
                    .read_image(&jobs[1].id)
                    .unwrap()
                    .original_base64
            )
            .unwrap(),
        bytes
    );
    let path = fixture.jobs_path();
    let before = std::fs::read(&path).unwrap();
    std::fs::remove_file(&path).unwrap();
    std::fs::create_dir(&path).unwrap();
    assert!(fixture
        .service
        .start(&request("failed durable create"))
        .await
        .is_err());
    assert_eq!(fixture.service.list_jobs().unwrap().len(), 1);
    assert_eq!(http.count.load(Ordering::SeqCst), 2);
    assert!(fixture.service.delete(&jobs[1].id).is_err());
    assert!(fixture.service.read_image(&jobs[1].id).is_ok());
    std::fs::remove_dir(&path).unwrap();
    std::fs::write(&path, before).unwrap();
    assert!(fixture.service.delete(&jobs[1].id).unwrap());
    assert!(fixture.service.list_jobs().unwrap().is_empty());
    assert_eq!(
        fixture
            .root
            .path
            .join("Data/Runtime/Stardust/drawing/artifacts")
            .read_dir()
            .unwrap()
            .count(),
        0
    );
}

#[test]
fn corrupt_catalog_and_artifact_do_not_reset_drawing_storage() {
    let root = LocalRoot::new();
    let directory = root.path.join("Data/Runtime/Stardust/drawing");
    std::fs::create_dir_all(&directory).unwrap();
    let path = directory.join("jobs.json");
    std::fs::write(&path, b"corrupt").unwrap();
    assert!(StardustDrawingService::new(&root.path, Arc::new(RuntimeConfig::default)).is_err());
    assert_eq!(std::fs::read(path).unwrap(), b"corrupt");
    let other = LocalRoot::new();
    let directory = other.path.join("Data/Runtime/Stardust/drawing");
    let store = JsonStardustDrawingStore::open(&directory).unwrap();
    let job = seed_job();
    store.create(job.clone()).unwrap();
    let bytes = png();
    let artifact = super::service::decode(&bytes).unwrap();
    store.complete(&job.id, &bytes, artifact.clone()).unwrap();
    let original = directory
        .join("artifacts")
        .join(format!("{}.blob", artifact.content_hash));
    std::fs::write(&original, b"damaged").unwrap();
    let catalog = std::fs::read(directory.join("jobs.json")).unwrap();
    assert!(StardustDrawingService::new(&other.path, Arc::new(RuntimeConfig::default)).is_err());
    assert_eq!(std::fs::read(original).unwrap(), b"damaged");
    assert_eq!(std::fs::read(directory.join("jobs.json")).unwrap(), catalog);
}

fn seed_job() -> DrawingJob {
    let now = chrono::Utc::now().to_rfc3339();
    DrawingJob {
        id: new_protocol_id("drawing"),
        workspace_id: "default".into(),
        prompt: "seed fixture".into(),
        route: request("seed").route,
        options: DrawingOptions::default(),
        status: DrawingStatus::Queued,
        seq: 0,
        revision: 1,
        error: None,
        artifact: None,
        created_at: now.clone(),
        updated_at: now,
    }
}

#[test]
fn workspace_ownership_is_immutable_and_legacy_images_resolve_to_default() {
    let root = LocalRoot::new();
    let store =
        JsonStardustDrawingStore::open(root.path.join("Data/Runtime/Stardust/drawing")).unwrap();
    let mut job = seed_job();
    job.workspace_id = "named-gallery".into();
    store.create(job.clone()).unwrap();
    assert!(store
        .update(&job.id, |job| {
            job.workspace_id = "different-gallery".into();
            Ok(())
        })
        .is_err());
    assert_eq!(store.get(&job.id).unwrap(), job);
    let mut legacy = serde_json::to_value(&job).unwrap();
    legacy.as_object_mut().unwrap().remove("workspaceId");
    let legacy: DrawingJob = serde_json::from_value(legacy).unwrap();
    assert_eq!(legacy.workspace_id, "default");
}

#[test]
fn staged_delete_restart_recovers_only_its_owned_artifact() {
    let root = LocalRoot::new();
    let directory = root.path.join("Data/Runtime/Stardust/drawing");
    let store = JsonStardustDrawingStore::open(&directory).unwrap();
    let job = seed_job();
    store.create(job.clone()).unwrap();
    let bytes = png();
    let artifact = super::service::decode(&bytes).unwrap();
    store.complete(&job.id, &bytes, artifact.clone()).unwrap();
    let original = directory
        .join("artifacts")
        .join(format!("{}.blob", artifact.content_hash));
    let staged = directory.join("artifacts").join(format!(
        "{}.drawing-delete_fixture.deleted",
        artifact.content_hash
    ));
    std::fs::rename(&original, &staged).unwrap();
    drop(store);
    let reopened = JsonStardustDrawingStore::open(&directory).unwrap();
    assert_eq!(
        STANDARD
            .decode(reopened.read_image(&job.id).unwrap().original_base64)
            .unwrap(),
        bytes
    );
    assert!(!staged.exists());
    assert!(original.exists());
}

#[test]
fn artifact_quota_rejects_completion_without_publishing_or_altering_job_bytes() {
    let root = LocalRoot::new();
    let directory = root.path.join("Data/Runtime/Stardust/drawing");
    let store = JsonStardustDrawingStore::open(&directory).unwrap();
    let job = seed_job();
    store.create(job.clone()).unwrap();
    let before = std::fs::read(directory.join("jobs.json")).unwrap();
    // Orphan files still occupy the owned quota (e.g. interrupted catalog
    // publication). Sparse-size fixtures exercise actual directory accounting.
    for index in 0..16 {
        let path = directory.join("artifacts").join(format!(
            "{}.blob",
            hash(format!("quota-{index}").as_bytes())
        ));
        std::fs::File::create(path)
            .unwrap()
            .set_len(16 * 1024 * 1024)
            .unwrap();
    }
    let bytes = png();
    let artifact = super::service::decode(&bytes).unwrap();
    assert!(store
        .complete(&job.id, &bytes, artifact.clone())
        .unwrap_err()
        .to_string()
        .contains("quota"));
    assert_eq!(store.get(&job.id).unwrap(), job);
    assert_eq!(std::fs::read(directory.join("jobs.json")).unwrap(), before);
    assert!(!directory
        .join("artifacts")
        .join(format!("{}.blob", artifact.content_hash))
        .exists());
}

#[test]
fn static_images_fully_decode_and_reject_animation_truncation_crc_and_dimensions() {
    let original = png();
    assert_eq!(decode(&original).unwrap().mime_type, "image/png");
    let mut jpeg = vec![];
    image::codecs::jpeg::JpegEncoder::new(&mut jpeg)
        .write_image(&[120, 40, 60], 1, 1, ExtendedColorType::Rgb8)
        .unwrap();
    assert_eq!(decode(&jpeg).unwrap().mime_type, "image/jpeg");
    let mut webp = vec![];
    image::codecs::webp::WebPEncoder::new_lossless(&mut webp)
        .write_image(&[120, 40, 60, 255], 1, 1, ExtendedColorType::Rgba8)
        .unwrap();
    assert_eq!(decode(&webp).unwrap().mime_type, "image/webp");

    let mut missing_end = original.clone();
    missing_end.truncate(missing_end.len() - 12);
    assert!(decode(&missing_end)
        .unwrap_err()
        .to_string()
        .contains("IEND"));
    let mut crc = original.clone();
    crc[32] ^= 1;
    assert!(decode(&crc).unwrap_err().to_string().contains("CRC"));
    let mut animated = original.clone();
    let mut animation_chunk = Vec::from(8u32.to_be_bytes());
    animation_chunk.extend_from_slice(b"acTL");
    animation_chunk.extend_from_slice(&1u32.to_be_bytes());
    animation_chunk.extend_from_slice(&0u32.to_be_bytes());
    animation_chunk.extend_from_slice(&crc32fast::hash(&animation_chunk[4..]).to_be_bytes());
    animated.splice(33..33, animation_chunk);
    assert!(decode(&animated)
        .unwrap_err()
        .to_string()
        .contains("Animated"));
    for (width, height) in [(8193u32, 1u32), (8192, 4096)] {
        let mut huge = original.clone();
        huge[16..20].copy_from_slice(&width.to_be_bytes());
        huge[20..24].copy_from_slice(&height.to_be_bytes());
        let crc = crc32fast::hash(&huge[12..29]);
        huge[29..33].copy_from_slice(&crc.to_be_bytes());
        assert!(decode(&huge).is_err());
    }
    assert!(decode(&vec![0; 16 * 1024 * 1024 + 1]).is_err());
    webp.pop();
    assert!(decode(&webp).unwrap_err().to_string().contains("RIFF"));
}

#[test]
fn abandoned_atomic_publications_are_discarded_without_replacing_committed_data() {
    let root = LocalRoot::new();
    let directory = root.path.join("Data/Runtime/Stardust/drawing");
    let store = JsonStardustDrawingStore::open(&directory).unwrap();
    let completed = seed_job();
    store.create(completed.clone()).unwrap();
    let bytes = png();
    let artifact = decode(&bytes).unwrap();
    let completed = store
        .complete(&completed.id, &bytes, artifact.clone())
        .unwrap();
    let interrupted = seed_job();
    store.create(interrupted.clone()).unwrap();
    let catalog_temp = directory
        .join("jobs.json")
        .with_extension(format!("{}.tmp", new_protocol_id("drawing-save")));
    let artifact_temp = directory
        .join("artifacts")
        .join(format!("{}.blob", artifact.content_hash))
        .with_extension(format!("{}.tmp", new_protocol_id("drawing-save")));
    std::fs::write(&catalog_temp, b"unfinished replacement catalog").unwrap();
    std::fs::write(&artifact_temp, b"unfinished image bytes").unwrap();
    let unrelated = directory.join("jobs.drawing-save_fixture.tmp");
    std::fs::write(&unrelated, b"unrelated file").unwrap();
    drop(store);

    let reopened = JsonStardustDrawingStore::open(&directory).unwrap();
    assert!(!catalog_temp.exists());
    assert!(!artifact_temp.exists());
    assert_eq!(std::fs::read(&unrelated).unwrap(), b"unrelated file");
    assert_eq!(reopened.get(&completed.id).unwrap(), completed);
    assert_eq!(
        STANDARD
            .decode(reopened.read_image(&completed.id).unwrap().original_base64)
            .unwrap(),
        bytes
    );
    let recovered = reopened.get(&interrupted.id).unwrap();
    assert_eq!(recovered.status, DrawingStatus::Interrupted);
    assert_eq!((recovered.seq, recovered.revision), (1, 2));
    let stable = std::fs::read(directory.join("jobs.json")).unwrap();
    drop(reopened);
    let reopened = JsonStardustDrawingStore::open(&directory).unwrap();
    assert_eq!(reopened.get(&interrupted.id).unwrap(), recovered);
    assert_eq!(std::fs::read(directory.join("jobs.json")).unwrap(), stable);
}

#[test]
fn startup_preserves_unrelated_and_oversized_temporary_files() {
    for artifact in [false, true] {
        let root = LocalRoot::new();
        let directory = root.path.join("Data/Runtime/Stardust/drawing");
        let store = JsonStardustDrawingStore::open(&directory).unwrap();
        store.create(seed_job()).unwrap();
        let catalog = std::fs::read(directory.join("jobs.json")).unwrap();
        drop(store);
        let target = if artifact {
            directory
                .join("artifacts")
                .join(format!("{}.blob", hash(b"oversized")))
        } else {
            directory.join("jobs.json")
        };
        let temporary = target.with_extension(format!("{}.tmp", new_protocol_id("drawing-save")));
        let length = (if artifact { 16 } else { 32 }) * 1024 * 1024 + 1;
        std::fs::File::create(&temporary)
            .unwrap()
            .set_len(length)
            .unwrap();
        assert!(JsonStardustDrawingStore::open(&directory).is_err());
        assert_eq!(std::fs::metadata(&temporary).unwrap().len(), length);
        assert_eq!(std::fs::read(directory.join("jobs.json")).unwrap(), catalog);
    }
    let root = LocalRoot::new();
    let directory = root.path.join("Data/Runtime/Stardust/drawing");
    drop(JsonStardustDrawingStore::open(&directory).unwrap());
    let unrelated = directory
        .join("artifacts")
        .join(format!("{}.drawing-save_fixture.tmp", hash(b"unrelated")));
    std::fs::write(&unrelated, b"preserve me").unwrap();
    assert!(JsonStardustDrawingStore::open(&directory).is_err());
    assert_eq!(std::fs::read(unrelated).unwrap(), b"preserve me");
}

#[cfg(any(unix, windows))]
#[test]
fn startup_rejects_publication_symlinks_without_deleting_them_or_their_target() {
    let root = LocalRoot::new();
    let directory = root.path.join("Data/Runtime/Stardust/drawing");
    drop(JsonStardustDrawingStore::open(&directory).unwrap());
    let original = root.path.join("guarded-original");
    std::fs::write(&original, b"original outside drawing").unwrap();
    let temporary = directory
        .join("jobs.json")
        .with_extension(format!("{}.tmp", new_protocol_id("drawing-save")));
    #[cfg(unix)]
    std::os::unix::fs::symlink(&original, &temporary).unwrap();
    #[cfg(windows)]
    if let Err(error) = std::os::windows::fs::symlink_file(&original, &temporary) {
        assert!(
            error.kind() == std::io::ErrorKind::PermissionDenied
                || error.raw_os_error() == Some(1314),
            "unexpected symlink fixture error: {error}"
        );
        eprintln!(
            "Drawing symlink fixture unavailable: Windows did not grant symlink creation ({error})"
        );
        assert_eq!(
            std::fs::read(&original).unwrap(),
            b"original outside drawing"
        );
        return;
    }
    assert!(JsonStardustDrawingStore::open(&directory).is_err());
    assert!(std::fs::symlink_metadata(&temporary)
        .unwrap()
        .file_type()
        .is_symlink());
    assert_eq!(
        std::fs::read(&original).unwrap(),
        b"original outside drawing"
    );
    std::fs::remove_file(temporary).unwrap();
    let temporary = directory
        .join("artifacts")
        .join(format!("{}.blob", hash(b"link")))
        .with_extension(format!("{}.tmp", new_protocol_id("drawing-save")));
    #[cfg(unix)]
    std::os::unix::fs::symlink(&original, &temporary).unwrap();
    #[cfg(windows)]
    std::os::windows::fs::symlink_file(&original, &temporary).unwrap();
    assert!(JsonStardustDrawingStore::open(&directory).is_err());
    assert!(std::fs::symlink_metadata(&temporary)
        .unwrap()
        .file_type()
        .is_symlink());
    assert_eq!(
        std::fs::read(original).unwrap(),
        b"original outside drawing"
    );
}
