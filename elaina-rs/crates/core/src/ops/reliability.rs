//! Explicit, isolated local orchestration benchmark; not an automatic startup task.
use crate::infra::database::{
    postgres::{PgExecutor, PostgresDatabase},
    postgres_memory::PostgresMemoryRepository,
    MemoryRepo,
};
use crate::infra::loader::config::{save_runtime_config, ProviderConfig, RuntimeConfig};
use crate::service::{dialogue::service::LumosDialogueService, memory::MemoryService};
use crate::{AppError, Result};
use serde_json::{json, Value};
use std::{
    sync::{
        atomic::{AtomicUsize, Ordering},
        Arc,
    },
    time::{Duration, Instant},
};
use tokio::io::{AsyncReadExt, AsyncWriteExt};

const QUERY: &str = "还记得 amberobservatory 吗？";

struct FixtureRoot {
    path: std::path::PathBuf,
    previous: Option<std::ffi::OsString>,
}
impl FixtureRoot {
    fn new() -> Result<Self> {
        let path =
            std::env::temp_dir().join(crate::interface::new_protocol_id("elaina-reliability"));
        std::fs::create_dir_all(path.join("Config"))?;
        let previous = std::env::var_os("ELAINA_ROOT");
        std::env::set_var("ELAINA_ROOT", &path);
        Ok(Self { path, previous })
    }
}
impl Drop for FixtureRoot {
    fn drop(&mut self) {
        if let Some(previous) = &self.previous {
            std::env::set_var("ELAINA_ROOT", previous);
        } else {
            std::env::remove_var("ELAINA_ROOT");
        }
        let _ = std::fs::remove_dir_all(&self.path);
    }
}

struct FixtureServer {
    task: tokio::task::JoinHandle<()>,
    requests: Arc<AtomicUsize>,
}
impl Drop for FixtureServer {
    fn drop(&mut self) {
        self.task.abort();
    }
}

/// Run only in a dedicated diagnostic process: the fixture temporarily owns ELAINA_ROOT.
/// `quick` keeps the same behavior checks for an exact desktop artifact smoke.
pub async fn run(quick: bool) -> Result<Value> {
    let _root = FixtureRoot::new()?;
    #[cfg(debug_assertions)]
    let stardust_ownership = if quick {
        Some(crate::ops::stardust_ownership::run().await?)
    } else {
        None
    };
    #[cfg(not(debug_assertions))]
    let stardust_ownership: Option<Value> = None;
    #[cfg(debug_assertions)]
    let stardust_prompts = if quick {
        Some(crate::ops::stardust_prompts::run(&_root.path).await?)
    } else {
        None
    };
    #[cfg(not(debug_assertions))]
    let stardust_prompts: Option<Value> = None;
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await?;
    let address = listener.local_addr()?;
    let requests = Arc::new(AtomicUsize::new(0));
    let counter = requests.clone();
    let server = FixtureServer {
        requests,
        task: tokio::spawn(async move {
            while let Ok((stream, _)) = listener.accept().await {
                let counter = counter.clone();
                tokio::spawn(async move {
                    let _ = tokio::time::timeout(Duration::from_secs(10), respond(stream, counter))
                        .await;
                });
            }
        }),
    };
    let mut config = RuntimeConfig::default();
    config.providers.clear();
    config.providers.insert(
        "fixture".into(),
        ProviderConfig {
            model_parameters: Default::default(),
            api_type: Default::default(),
            base_url: format!("http://{address}/v1"),
            api_key: "local-fixture-only".into(),
            timeout_seconds: 5,
            max_tokens: 1024,
            temperature: 0.0,
        },
    );
    config.reason_primary.provider = "fixture".into();
    config.reason_primary.model = "gpt-4o".into();
    config.memory.embedding_provider = None;
    config.memory.context_window_tokens = 32768;
    config.companion.session_id = "reliability".into();
    config.companion.prewarm_tts = false;
    save_runtime_config(&config)?;
    let mut scales = Vec::new();
    let mut sustained = Value::Null;
    #[cfg(debug_assertions)]
    let mut stardust_image_cards = Value::Null;
    #[cfg(not(debug_assertions))]
    let stardust_image_cards = Value::Null;
    #[cfg(debug_assertions)]
    let mut stardust_global_settings = Value::Null;
    #[cfg(not(debug_assertions))]
    let stardust_global_settings = Value::Null;
    #[cfg(debug_assertions)]
    let mut stardust_workbench = Value::Null;
    #[cfg(not(debug_assertions))]
    let stardust_workbench = Value::Null;
    #[cfg(debug_assertions)]
    let mut stardust_quick_ask = Value::Null;
    #[cfg(not(debug_assertions))]
    let stardust_quick_ask = Value::Null;
    #[cfg(debug_assertions)]
    let mut stardust_workspaces = Value::Null;
    #[cfg(not(debug_assertions))]
    let stardust_workspaces = Value::Null;
    #[cfg(debug_assertions)]
    let mut stardust_resources = Value::Null;
    #[cfg(not(debug_assertions))]
    let stardust_resources = Value::Null;
    #[cfg(debug_assertions)]
    let mut stardust_drawing = Value::Null;
    #[cfg(not(debug_assertions))]
    let stardust_drawing = Value::Null;
    #[cfg(debug_assertions)]
    let mut stardust_agent_import = Value::Null;
    #[cfg(not(debug_assertions))]
    let stardust_agent_import = Value::Null;
    #[cfg(debug_assertions)]
    let mut hub_worker = Value::Null;
    #[cfg(not(debug_assertions))]
    let hub_worker = Value::Null;
    #[cfg(debug_assertions)]
    let mut stardust_hub = Value::Null;
    #[cfg(not(debug_assertions))]
    let stardust_hub = Value::Null;
    #[cfg(debug_assertions)]
    let mut hub_conductor = Value::Null;
    #[cfg(not(debug_assertions))]
    let hub_conductor = Value::Null;
    #[cfg(debug_assertions)]
    let mut stardust_backup = Value::Null;
    #[cfg(not(debug_assertions))]
    let stardust_backup = Value::Null;
    let row_counts: &[i64] = if quick {
        &[100]
    } else {
        &[1000, 10000, 100000]
    };
    for &rows in row_counts {
        let database = Arc::new(PostgresDatabase::isolated_from_env()?);
        let repo = Arc::new(PostgresMemoryRepository::new(database.clone()));
        seed(&repo, rows)?;
        if quick {
            use crate::interface::command::{AppCommand, CommandKind};
            let (bus, _events) = crate::interface::bus::EventBus::new(64);
            let fixture_vfs = Arc::new(crate::infra::vfs::VfsMount::new());
            fixture_vfs.mount(
                "/sys",
                Arc::new(crate::infra::vfs::LocalFsBackend::new(
                    _root.path.join("Config"),
                )),
            );
            #[cfg(debug_assertions)]
            crate::ops::stardust_agent_import::write_fixture(&_root.path)?;
            let runtime = Arc::new(crate::runtime::AppRuntime::new_with_root(
                config.clone(),
                repo.clone(),
                bus,
                fixture_vfs,
                &_root.path,
                Arc::new(
                    crate::infra::database::postgres_activity::PostgresActivityRepository::new(
                        database.clone(),
                    ),
                ),
            ));
            runtime.attach_stardust_workbench_store(
                Arc::new(
                    crate::infra::database::postgres_workbench::PostgresWorkbenchRepository::open(
                        database.clone(),
                        &_root.path,
                    )?,
                ),
                &_root.path,
            )?;
            runtime.attach_stardust_tool_host()?;
            #[cfg(debug_assertions)]
            runtime.attach_knowledge_indexer(
                Arc::new(crate::infra::embedding::fixture::FixtureEmbedder),
                std::time::Duration::ZERO,
            )?;
            let result = runtime
                .dispatch(
                    AppCommand::new(
                        "reliability-settings-read",
                        "ui.frontend",
                        "runtime.elaina",
                        CommandKind::SettingsRead,
                    )
                    .with_payload(json!({"scope":"memory_jobs"})),
                )
                .await?;
            if !result.ok {
                return Err(AppError::Other(format!(
                    "Runtime smoke command failed: {:?}",
                    result.error
                )));
            }
            #[cfg(debug_assertions)]
            {
                // Before the other smokes, which delete every topic they find.
                stardust_agent_import =
                    crate::ops::stardust_agent_import::verify(&runtime, &_root.path)?;
                stardust_image_cards =
                    crate::ops::stardust_image_cards::run(&runtime, &_root.path, &config).await?;
                stardust_global_settings =
                    crate::ops::stardust_global_settings::run(&runtime, &_root.path).await?;
                stardust_workbench =
                    crate::ops::stardust_workbench::run(&runtime, &_root.path).await?;
                stardust_quick_ask =
                    crate::ops::stardust_quick_ask::run(&runtime, &_root.path).await?;
                stardust_resources =
                    crate::ops::stardust_resources::run(&runtime, &_root.path).await?;
                stardust_drawing = crate::ops::stardust_drawing::run(&runtime, &_root.path).await?;
                stardust_workspaces =
                    crate::ops::stardust_workspaces::run(&runtime, &_root.path).await?;
                hub_worker = crate::ops::stardust_hub_worker::run(&_root.path).await?;
                stardust_hub = crate::ops::stardust_hub::run(&runtime, &_root.path).await?;
                hub_conductor =
                    crate::ops::stardust_hub_conductor::run(&runtime, &_root.path).await?;
                // Last, so the archive holds what the other smokes wrote.
                stardust_backup = crate::ops::stardust_backup::run(&runtime, &_root.path).await?;
            }
        }

        let memory = Arc::new(MemoryService::new(repo.clone(), config.clone()));
        let dialogue = LumosDialogueService::new(
            config.clone(),
            "You are Elaina. Follow the companion beat protocol.".into(),
            memory.clone(),
        );
        let recalled = memory.get_memory_context(QUERY).await?;
        if !recalled
            .relevant_history
            .iter()
            .any(|t| t.zh_text.contains("amberobservatory"))
            || recalled
                .relevant_history
                .iter()
                .any(|t| t.zh_text.contains("other_session_secret"))
        {
            return Err(AppError::Other(
                "Scale fixture failed old recall/session isolation".into(),
            ));
        }
        for _ in 0..3 {
            dialogue.reply(QUERY, "", "").await?;
        }
        let mut retrieval = Vec::new();
        let mut turns = Vec::new();
        for _ in 0..if quick { 3 } else { 20 } {
            let started = Instant::now();
            memory.get_memory_context(QUERY).await?;
            retrieval.push(started.elapsed().as_secs_f64() * 1000.0);
            let started = Instant::now();
            let reply = dialogue.reply(QUERY, "", "").await?;
            if reply.zh_text.is_empty() {
                return Err(AppError::Other("Empty fixture reply".into()));
            }
            turns.push(started.elapsed().as_secs_f64() * 1000.0);
        }
        drain(&repo).await?;
        scales.push(json!({"seed_rows":rows,"retrieval_ms":distribution(retrieval),"turn_ms":distribution(turns),"old_recall":true,"session_isolation":true}));
        if !quick && rows == 100000 {
            let mut samples = vec![json!({"turn":0,"memory":process_memory()})];
            let started = Instant::now();
            for turn in 1..=500 {
                dialogue.reply(QUERY, "", "").await?;
                if turn % 50 == 0 {
                    samples.push(json!({"turn":turn,"memory":process_memory()}));
                }
            }
            drain(&repo).await?;
            let raw_rows: i64 = database
                .connection()?
                .query_one(
                    "SELECT count(*) FROM dialogue_history WHERE session_id='reliability'",
                    &[],
                )?
                .get(0);
            // 100k seed + targeted pair, three warmups, 20 measured and 500 sustained exchanges.
            if raw_rows != rows + 2 + 2 * (3 + 20 + 500) {
                return Err(AppError::Other(format!(
                    "Raw dialogue count mismatch: {raw_rows}"
                )));
            }
            sustained = json!({"turns":500,"elapsed_seconds":started.elapsed().as_secs_f64(),"samples":samples,"final_memory":process_memory(),"raw_rows":raw_rows,"queue":repo.memory_consolidation_status(1)?});
        }
        // Weak idle workers release their last repository reference before schema cleanup.
        drop(dialogue);
        drop(memory);
        tokio::time::sleep(Duration::from_millis(2100)).await;
        drop(repo);
        drop(database);
    }
    Ok(
        json!({"platform":std::env::consts::OS,"profile":if cfg!(debug_assertions) {"debug"} else {"release"},"provider":"loopback deterministic fixture","embedding":"disabled (keyword retrieval)","http_requests":server.requests.load(Ordering::Relaxed),"scales":scales,"stardust_ownership":stardust_ownership,"stardust_prompts":stardust_prompts,"stardust_image_cards":stardust_image_cards,"stardust_global_settings":stardust_global_settings,"stardust_workbench":stardust_workbench,"stardust_quick_ask":stardust_quick_ask,"stardust_workspaces":stardust_workspaces,"stardust_resources":stardust_resources,"stardust_drawing":stardust_drawing,"stardust_agent_import":stardust_agent_import,"hub_worker":hub_worker,"stardust_hub":stardust_hub,"hub_conductor":hub_conductor,"stardust_backup":stardust_backup,"sustained":sustained,"scope":"local core orchestration; excludes GUI, audio, paid-provider and 24-hour acceptance"}),
    )
}

fn seed(repo: &PostgresMemoryRepository, rows: i64) -> Result<()> {
    repo.record_memory_exchange(
        "amberobservatory 是我以前提到的观星地点",
        "",
        "我记住这个观星地点了",
        "reliability",
        false,
    )?;
    repo.record_memory_exchange(
        "amberobservatory other_session_secret",
        "",
        "private",
        "other",
        false,
    )?;
    let mut conn = repo.database().connection()?;
    conn.execute(
        "UPDATE dialogue_history SET timestamp='2010-01-01T00:00:00Z'",
        &[],
    )?;
    conn.execute("INSERT INTO dialogue_history(session_id,sender,zh_text,timestamp) SELECT 'reliability',CASE WHEN n%2=0 THEN 'elaina' ELSE 'user' END,'ordinary historical record ' || n, '2020-01-01T00:00:00Z' FROM generate_series(1,$1::bigint) n", &[&rows])?;
    conn.batch_execute("ANALYZE dialogue_history")?;
    Ok(())
}

async fn drain(repo: &Arc<PostgresMemoryRepository>) -> Result<()> {
    let started = Instant::now();
    loop {
        let repo = repo.clone();
        let health = tokio::task::spawn_blocking(move || repo.memory_consolidation_status(1))
            .await
            .map_err(|e| AppError::Other(e.to_string()))??;
        if health["counts"]["failed"].as_i64().unwrap_or(0) > 0 {
            return Err(AppError::Other(format!(
                "Fixture derivation failed: {health}"
            )));
        }
        if health["counts"]["pending"] == 0 {
            return Ok(());
        }
        if started.elapsed() > Duration::from_secs(30) {
            return Err(AppError::Other("Fixture derivation did not drain".into()));
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
}

fn distribution(mut values: Vec<f64>) -> Value {
    values.sort_by(f64::total_cmp);
    let percentile = |p: f64| values[((values.len() as f64 * p).ceil() as usize).saturating_sub(1)];
    json!({"n":values.len(),"p50":percentile(0.50),"p95":percentile(0.95),"max":values.last()})
}

async fn respond(mut stream: tokio::net::TcpStream, counter: Arc<AtomicUsize>) -> Result<()> {
    let mut bytes = Vec::new();
    let (header_end, length) = loop {
        let mut chunk = [0; 4096];
        let count = stream.read(&mut chunk).await?;
        if count == 0 || bytes.len() > 2 * 1024 * 1024 {
            return Err(AppError::Other("Invalid fixture HTTP request".into()));
        }
        bytes.extend_from_slice(&chunk[..count]);
        if let Some(offset) = bytes.windows(4).position(|part| part == b"\r\n\r\n") {
            let headers = String::from_utf8_lossy(&bytes[..offset]);
            let length = headers
                .lines()
                .filter_map(|line| line.split_once(':'))
                .find(|(key, _)| key.eq_ignore_ascii_case("content-length"))
                .and_then(|(_, v)| v.trim().parse::<usize>().ok())
                .ok_or_else(|| AppError::Other("Missing fixture content length".into()))?;
            if length > 2 * 1024 * 1024 {
                return Err(AppError::Other("Fixture request too large".into()));
            }
            break (offset + 4, length);
        }
    };
    while bytes.len() < header_end + length {
        let mut chunk = [0; 4096];
        let count = stream.read(&mut chunk).await?;
        if count == 0 {
            return Err(AppError::Other("Truncated fixture request".into()));
        }
        bytes.extend_from_slice(&chunk[..count]);
    }
    let request: Value = serde_json::from_slice(&bytes[header_end..header_end + length])?;
    counter.fetch_add(1, Ordering::Relaxed);
    let is_memory = request["messages"][0]["content"]
        .as_str()
        .unwrap_or_default()
        .starts_with("You are a memory consolidation extractor");
    let content = if is_memory {
        json!({"intimacy_delta":0,"mood":"Normal","facts":[],"milestone":null})
    } else {
        json!({"type":"companion_beat","schemaId":crate::service::dialogue::companion::COMPANION_BEAT_SCHEMA_ID,"sequence":1,"spokenZh":"我当然记得你。","speech":"もちろん、あなたのことは覚えていますよ。","speechLanguage":"ja","emotion":"Happy","motion":"smile_proud","pauseAfterMs":180,"finalBeat":true})
    };
    let body = json!({"choices":[{"message":{"role":"assistant","content":content.to_string()},"finish_reason":"stop"}]}).to_string();
    let response = format!("HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",body.len());
    stream.write_all(response.as_bytes()).await?;
    Ok(())
}

#[cfg(target_os = "windows")]
fn process_memory() -> Value {
    #[repr(C)]
    #[derive(Default)]
    struct Counters {
        cb: u32,
        faults: u32,
        peak_rss: usize,
        rss: usize,
        peak_paged: usize,
        paged: usize,
        peak_nonpaged: usize,
        nonpaged: usize,
        pagefile: usize,
        peak_pagefile: usize,
        private_bytes: usize,
    }
    #[link(name = "kernel32")]
    extern "system" {
        fn GetCurrentProcess() -> *mut std::ffi::c_void;
        fn K32GetProcessMemoryInfo(
            process: *mut std::ffi::c_void,
            counters: *mut Counters,
            size: u32,
        ) -> i32;
    }
    let mut counters = Counters::default();
    counters.cb = std::mem::size_of::<Counters>() as u32;
    let ok = unsafe {
        K32GetProcessMemoryInfo(
            GetCurrentProcess(),
            &mut counters,
            std::mem::size_of::<Counters>() as u32,
        )
    };
    if ok == 0 {
        json!({"supported":true,"error":std::io::Error::last_os_error().to_string()})
    } else {
        json!({"supported":true,"rss_bytes":counters.rss,"private_bytes":counters.private_bytes})
    }
}
#[cfg(not(target_os = "windows"))]
fn process_memory() -> Value {
    json!({"supported":false,"rss_bytes":null,"private_bytes":null})
}
