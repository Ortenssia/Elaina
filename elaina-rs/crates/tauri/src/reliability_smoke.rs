//! Debug artifact acceptance with an isolated hidden window and local fixtures.
#[cfg(target_os = "windows")]
struct BrowserFixtureProfile {
    path: std::path::PathBuf,
    previous: Option<std::ffi::OsString>,
}

#[cfg(target_os = "windows")]
impl BrowserFixtureProfile {
    fn new() -> Self {
        let path =
            std::env::temp_dir().join(format!("elaina-reliability-webview-{}", std::process::id()));
        let previous = std::env::var_os("WEBVIEW2_USER_DATA_FOLDER");
        std::env::set_var("WEBVIEW2_USER_DATA_FOLDER", &path);
        Self { path, previous }
    }
}

#[cfg(target_os = "windows")]
impl Drop for BrowserFixtureProfile {
    fn drop(&mut self) {
        match &self.previous {
            Some(value) => std::env::set_var("WEBVIEW2_USER_DATA_FOLDER", value),
            None => std::env::remove_var("WEBVIEW2_USER_DATA_FOLDER"),
        }
        for _ in 0..10 {
            if std::fs::remove_dir_all(&self.path).is_ok() || !self.path.exists() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(100));
        }
    }
}

pub fn run() -> i32 {
    #[cfg(target_os = "windows")]
    let _profile = BrowserFixtureProfile::new();
    let mut context = elaina_tauri::app_context();
    context.config_mut().app.windows.clear();
    let names: std::collections::HashSet<_> = context
        .assets()
        .iter()
        .map(|(name, _)| name.trim_start_matches('/').to_string())
        .collect();
    let Some(index) = context.assets().get(&"index.html".into()) else {
        eprintln!("Reliability smoke failed: embedded index.html missing");
        return 1;
    };
    let html = String::from_utf8_lossy(&index);
    let mut references = Vec::new();
    for attribute in ["src=\"", "href=\""] {
        for part in html.split(attribute).skip(1) {
            let value = part
                .split('"')
                .next()
                .unwrap_or_default()
                .trim_start_matches('/');
            if value.starts_with("assets/") {
                references.push(value.to_string());
            }
        }
    }
    if references.is_empty() || references.iter().any(|name| !names.contains(name)) {
        eprintln!("Reliability smoke failed: embedded frontend references missing bundles");
        return 1;
    }
    drop(index);
    let asset_count = names.len();
    let outcome = std::sync::Arc::new(std::sync::atomic::AtomicI32::new(1));
    let reported_outcome = outcome.clone();
    let application = tauri::Builder::default().setup(move |app| {
        let native_frame = elaina_tauri::window_manager::verify_stardust_frame(app.handle())
            .map_err(std::io::Error::other)?;
        let handle = app.handle().clone();
        let reported_outcome = reported_outcome.clone();
        tauri::async_runtime::spawn(async move {
            let seconds = if std::env::var_os("ELAINA_CODE_HARNESS_FIXTURE_ROOT").is_some() { 600 } else { 60 };
            let result = tokio::time::timeout(std::time::Duration::from_secs(seconds), elaina_core::ops::reliability::run(true)).await;
            let (code, report) = match result {
                Ok(Ok(core)) => (0, serde_json::json!({"ok":true,"embedded_assets":asset_count,"frontend_references":references,"governed_settings_read":true,"native_stardust_frame":native_frame,"core":core})),
                Ok(Err(error)) => (1, serde_json::json!({"ok":false,"error":error.to_string()})),
                Err(_) => (1, serde_json::json!({"ok":false,"error":"Native fixture timed out"})),
            };
            println!("{}", report);
            reported_outcome.store(code, std::sync::atomic::Ordering::Release);
            handle.exit(code);
        });
        Ok(())
    }).build(context);
    match application {
        Ok(app) => {
            app.run_return(|_, _| {});
            outcome.load(std::sync::atomic::Ordering::Acquire)
        }
        Err(error) => {
            eprintln!("Reliability smoke failed to build native app: {error}");
            1
        }
    }
}
