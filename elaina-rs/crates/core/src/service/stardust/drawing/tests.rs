use super::service::*;
use crate::infra::blob_store::content_hash as hash;
use crate::infra::database::postgres_workbench::PostgresWorkbenchRepository;
use crate::infra::loader::config::{ProviderApiType, ProviderConfig, RuntimeConfig};
use crate::domain::stardust::workspaces::DrawingWorkspaceCatalog;
use crate::interface::{new_protocol_id, stardust_drawing::*};
use base64::{engine::general_purpose::STANDARD, Engine};
use image::{codecs::png::PngEncoder, ExtendedColorType, ImageEncoder};
use serde_json::{json, Value};
use std::{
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
/// An isolated schema with the default drawing catalog. A new service over the
/// same store stands for an application restart.
struct Fixture {
    store: Arc<PostgresWorkbenchRepository>,
    config: Arc<Mutex<RuntimeConfig>>,
    service: Arc<StardustDrawingService>,
}
impl Fixture {
    fn new(url: &str) -> Self {
        let store = Arc::new(PostgresWorkbenchRepository::new_for_tests().unwrap());
        store
            .import_drawing_catalog(&DrawingWorkspaceCatalog::default())
            .unwrap();
        let mut config = RuntimeConfig::default();
        config.providers.clear();
        config.image_primary.provider = "LumosOnly".into();
        config.image_primary.model = "must-not-be-used".into();
        config
            .providers
            .insert("Fixture".into(), provider(url, "fixture-key"));
        let config = Arc::new(Mutex::new(config));
        let service = Self::service_over(&store, &config);
        Self {
            store,
            config,
            service,
        }
    }
    fn service_over(
        store: &Arc<PostgresWorkbenchRepository>,
        config: &Arc<Mutex<RuntimeConfig>>,
    ) -> Arc<StardustDrawingService> {
        let source = config.clone();
        StardustDrawingService::new(
            store.clone(),
            Arc::new(move || source.lock().unwrap().clone()),
        )
        .unwrap()
    }
    /// Every stored job, for "nothing changed" checks.
    fn stored(&self) -> Value {
        serde_json::to_value(self.store.list_drawing_jobs().unwrap()).unwrap()
    }
    /// Makes `event` on `table` fail inside the database, or stops doing so.
    fn reject(&self, name: &str, event: &str, table: &str, rejected: bool) {
        self.store
            .execute_for_tests(&if rejected {
                format!(
                    "CREATE FUNCTION {name}() RETURNS trigger LANGUAGE plpgsql AS
                     $$ BEGIN RAISE EXCEPTION 'storage unavailable'; END $$;
                     CREATE TRIGGER {name} BEFORE {event} ON {table}
                     FOR EACH ROW EXECUTE FUNCTION {name}();"
                )
            } else {
                format!("DROP TRIGGER {name} ON {table}; DROP FUNCTION {name}();")
            })
            .unwrap();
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
    let reopened = Fixture::service_over(&fixture.store, &fixture.config);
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
    let before = fixture.stored();
    assert!(fixture.service.start(&request("fifth")).await.is_err());
    assert_eq!(fixture.stored(), before);
    // A new service over the same store stands for the next process; the
    // first service's drivers stay held and never reach the provider again.
    let reopened = Fixture::service_over(&fixture.store, &fixture.config);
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
async fn storage_failure_fails_the_job_once_and_a_failed_create_admits_nothing() {
    let mut http = HttpFixture::new().await;
    let fixture = Fixture::new(&http.url);
    let job = fixture
        .service
        .start(&request("blocked storage"))
        .await
        .unwrap();
    let captured = http.next().await;
    fixture.reject("reject_blobs", "INSERT", "workbench_blobs", true);
    answer(captured, &png());
    let failed = fixture.terminal(&job.id).await;
    assert_eq!(failed.status, DrawingStatus::Failed);
    assert!(failed.artifact.is_none());
    assert!(failed
        .error
        .as_deref()
        .unwrap()
        .contains("storage unavailable"));
    assert!(std::fs::read_dir(fixture.store.blob_root_for_tests())
        .unwrap()
        .next()
        .is_none());
    fixture.reject("reject_blobs", "INSERT", "workbench_blobs", false);
    fixture.reject("reject_jobs", "INSERT", "workbench_drawing_jobs", true);
    let before = fixture.stored();
    assert!(fixture
        .service
        .start(&request("blocked create"))
        .await
        .is_err());
    assert_eq!(fixture.stored(), before);
    assert_eq!(fixture.service.active_operation_count(), 0);
    fixture.reject("reject_jobs", "INSERT", "workbench_drawing_jobs", false);
    assert_eq!(http.count.load(Ordering::SeqCst), 1);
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
async fn shared_artifact_delete_and_failed_storage_preserve_other_job() {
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
    fixture.reject("reject_jobs", "INSERT", "workbench_drawing_jobs", true);
    assert!(fixture
        .service
        .start(&request("failed durable create"))
        .await
        .is_err());
    fixture.reject("reject_jobs", "INSERT", "workbench_drawing_jobs", false);
    assert_eq!(fixture.service.list_jobs().unwrap().len(), 1);
    assert_eq!(http.count.load(Ordering::SeqCst), 2);
    fixture.reject("reject_deletes", "DELETE", "workbench_drawing_jobs", true);
    assert!(fixture.service.delete(&jobs[1].id).is_err());
    assert!(fixture.service.read_image(&jobs[1].id).is_ok());
    fixture.reject("reject_deletes", "DELETE", "workbench_drawing_jobs", false);
    assert!(fixture.service.delete(&jobs[1].id).unwrap());
    assert!(fixture.service.list_jobs().unwrap().is_empty());
    assert_eq!(
        std::fs::read_dir(fixture.store.blob_root_for_tests())
            .unwrap()
            .count(),
        0
    );
}

#[tokio::test]
async fn tampered_image_is_an_error_and_the_job_stays_unchanged() {
    let mut http = HttpFixture::new().await;
    let fixture = Fixture::new(&http.url);
    let job = fixture.service.start(&request("kept")).await.unwrap();
    let bytes = png();
    answer(http.next().await, &bytes);
    let completed = fixture.terminal(&job.id).await;
    let blob = fixture
        .store
        .blob_root_for_tests()
        .join(format!("{}.blob", hash(&bytes)));
    std::fs::write(&blob, b"damaged").unwrap();
    assert!(fixture.service.read_image(&job.id).is_err());
    assert_eq!(fixture.service.read_job(&job.id).unwrap(), completed);
    assert_eq!(std::fs::read(blob).unwrap(), b"damaged");
}

#[test]
fn legacy_jobs_without_a_workspace_belong_to_default() {
    let now = chrono::Utc::now().to_rfc3339();
    let job = DrawingJob {
        id: new_protocol_id("drawing"),
        workspace_id: "named-gallery".into(),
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
    };
    let mut legacy = serde_json::to_value(&job).unwrap();
    legacy.as_object_mut().unwrap().remove("workspaceId");
    let legacy: DrawingJob = serde_json::from_value(legacy).unwrap();
    assert_eq!(legacy.workspace_id, "default");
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
