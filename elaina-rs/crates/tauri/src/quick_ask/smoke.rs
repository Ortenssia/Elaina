//! No database, provider, real key press, or foreground window is needed.
use super::*;
use std::sync::atomic::AtomicUsize;
use tauri::Listener;

fn require(condition: bool, message: &str) -> Result<(), String> {
    if condition {
        Ok(())
    } else {
        Err(message.into())
    }
}

async fn verify(
    app: tauri::AppHandle,
    manager: Arc<WindowManager>,
) -> Result<serde_json::Value, String> {
    let fixture_manager = manager.clone();
    let destroyed = Arc::new(AtomicUsize::new(0));
    let destroyed_events = destroyed.clone();
    let native_identity = global_shortcuts::on_main_thread(&app, move |app| {
        let mut quick = descriptor();
        quick.url = "quick-ask-native-fixture.html".into();
        fixture_manager.open_window_visible(quick.clone(), false)?;
        let window = app
            .get_webview_window("quick_ask")
            .ok_or("Quick Ask fixture missing")?;
        require(
            !window.is_visible().map_err(|error| error.to_string())?,
            "New fixture became visible",
        )?;
        require(
            !window.is_focused().map_err(|error| error.to_string())?,
            "New fixture took focus",
        )?;
        let identity = window.hwnd().map_err(|error| error.to_string())?.0 as usize;
        window.on_window_event(move |event| {
            if matches!(event, tauri::WindowEvent::Destroyed) {
                destroyed_events.fetch_add(1, Ordering::SeqCst);
            }
        });
        fixture_manager.open_window_visible(quick, false)?;
        require(
            !window.is_visible().map_err(|error| error.to_string())?,
            "Hidden reuse became visible",
        )?;
        require(
            !window.is_focused().map_err(|error| error.to_string())?,
            "Hidden reuse took focus",
        )?;
        fixture_manager.close_window("quick_ask")?;
        require(
            app.get_webview_window("quick_ask").is_some(),
            "Close destroyed the retained window",
        )?;
        window.close().map_err(|error| error.to_string())?;
        Ok::<_, String>(identity)
    })
    .await??;
    // Let the native CloseRequested event run before checking that its default
    // destruction was prevented. No call here shows or focuses a window.
    tokio::time::sleep(std::time::Duration::from_millis(150)).await;
    let lifecycle = global_shortcuts::on_main_thread(&app, move |app| {
        let window = app.get_webview_window("quick_ask").ok_or("OS close destroyed Quick Ask")?;
        let same = window.hwnd().map_err(|error| error.to_string())?.0 as usize == native_identity;
        let hidden = !window.is_visible().map_err(|error| error.to_string())?;
        let unfocused = !window.is_focused().map_err(|error| error.to_string())?;
        require(same && hidden && unfocused && destroyed.load(Ordering::SeqCst) == 0, "Retained hidden window changed identity or focus")?;
        Ok::<_, String>(serde_json::json!({"same_native_window":same,"hidden":hidden,"unfocused":unfocused,"destroyed_events":0}))
    }).await??;

    let deliveries = Arc::new(Mutex::new(Vec::<serde_json::Value>::new()));
    let delivery_sink = deliveries.clone();
    global_shortcuts::on_main_thread(&app, move |app| {
        let mut platform = platform_descriptor();
        platform.url = "quick-ask-platform-fixture.html".into();
        platform.always_on_top = false;
        manager.open_window_visible(platform, false)?;
        let window = app
            .get_webview_window("platform")
            .ok_or("Platform fixture missing")?;
        window.listen("stardust-chat-handoff", move |event| {
            if let Ok(value) = serde_json::from_str(event.payload()) {
                delivery_sink.lock().unwrap().push(value);
            }
        });
        Ok::<_, String>(())
    })
    .await??;

    let reserved_rejected = global_shortcuts::validate_quick_ask(&app, "Control+Space").is_err();
    let invalid_rejected = global_shortcuts::validate_quick_ask(&app, "not+a+shortcut").is_err();
    let valid_preflight = global_shortcuts::validate_quick_ask(&app, "Ctrl+Shift+Space").is_ok();
    require(
        reserved_rejected
            && invalid_rejected
            && valid_preflight
            && global_shortcuts::snapshot(&app).is_empty(),
        "Preflight mutated registration or allowed a reserved/invalid chord",
    )?;
    let reserved =
        global_shortcuts::bind_async(&app, "quick_ask", "Control+Space", Arc::new(|_, _| {}))
            .await?;
    require(
        reserved.registration == "conflict" && reserved.active.is_none(),
        "Startup apply claimed the Companion reservation",
    )?;
    global_shortcuts::remove_async(&app, "quick_ask").await?;

    global_shortcuts::on_main_thread(&app, move |app| {
        let first = app
            .state::<QuickAskRuntime>()
            .mailbox
            .lock()
            .unwrap()
            .enqueue("assistant-1".into(), "topic-1".into());
        let platform_label = app
            .get_webview_window("platform")
            .unwrap()
            .label()
            .to_owned();
        let quick_label = app
            .get_webview_window("quick_ask")
            .unwrap()
            .label()
            .to_owned();
        let wrong_caller_rejected = mailbox_command(
            &app,
            &quick_label,
            "stardust_chat_handoff_ready",
            &serde_json::json!({}),
        )
        .unwrap()
        .is_err();
        mailbox_command(
            &app,
            &platform_label,
            "stardust_chat_handoff_ready",
            &serde_json::json!({}),
        )
        .unwrap()?;
        mailbox_command(
            &app,
            &platform_label,
            "stardust_chat_handoff_ready",
            &serde_json::json!({}),
        )
        .unwrap()?;
        let newest = app
            .state::<QuickAskRuntime>()
            .mailbox
            .lock()
            .unwrap()
            .enqueue("assistant-2".into(), "topic-2".into());
        let stale_ack = mailbox_command(
            &app,
            &platform_label,
            "stardust_chat_handoff_ack",
            &serde_json::json!({"request_id":first.request_id}),
        )
        .unwrap()?;
        let wrong_ack_rejected = mailbox_command(
            &app,
            &quick_label,
            "stardust_chat_handoff_ack",
            &serde_json::json!({"request_id":newest.request_id}),
        )
        .unwrap()
        .is_err();
        mailbox_command(
            &app,
            &platform_label,
            "stardust_chat_handoff_ready",
            &serde_json::json!({}),
        )
        .unwrap()?;
        let latest_retained = app
            .state::<QuickAskRuntime>()
            .mailbox
            .lock()
            .unwrap()
            .pending()
            .is_some_and(|request| request.request_id == newest.request_id);
        let ack = mailbox_command(
            &app,
            &platform_label,
            "stardust_chat_handoff_ack",
            &serde_json::json!({"request_id":newest.request_id}),
        )
        .unwrap()?;
        let empty = mailbox_command(
            &app,
            &platform_label,
            "stardust_chat_handoff_ready",
            &serde_json::json!({}),
        )
        .unwrap()?;
        let events = deliveries.lock().unwrap();
        let replayed = events.len() == 3
            && events[0]["requestId"] == first.request_id
            && events[1]["requestId"] == first.request_id
            && events[2]["requestId"] == newest.request_id;
        require(
            wrong_caller_rejected
                && wrong_ack_rejected
                && stale_ack["acknowledged"] == false
                && latest_retained
                && ack["acknowledged"] == true
                && empty["pending"] == false
                && replayed,
            "Mailbox readiness, replay or acknowledgement failed",
        )?;
        Ok::<_, String>(())
    })
    .await??;
    Ok(serde_json::json!({
        "ok":true,"method":"hidden_native_window_and_mailbox","main_thread_dispatch":true,
        "window":lifecycle,"reserved_and_invalid_preflight_rejected":true,"reserved_startup_apply_rejected":true,
        "ready_replay":true,"stale_ack_keeps_latest":true,"wrong_window_rejected":true,"matching_ack_clears":true,
        "foreground_input":false,"physical_focus_restore":"not_exercised; ordered behavior unit fixture",
        "persisted_topic_validation":"core acceptance and native identity validation tests"
    }))
}

pub(crate) fn run() -> i32 {
    let mut context = crate::app_context();
    context.config_mut().app.windows.clear();
    let result = tauri::Builder::default()
        .setup(|app| {
            global_shortcuts::setup(app);
            setup(app);
            let handle = app.handle().clone();
            let manager = Arc::new(WindowManager::new(handle.clone()));
            tauri::async_runtime::spawn(async move {
                match verify(handle.clone(), manager).await {
                    Ok(result) => {
                        println!("{result}");
                        handle.exit(0);
                    }
                    Err(error) => {
                        eprintln!("{}", serde_json::json!({"ok":false,"error":error}));
                        handle.exit(1);
                    }
                }
            });
            Ok(())
        })
        .build(context);
    match result {
        Ok(app) => app.run_return(|_, _| {}),
        Err(error) => {
            eprintln!("{error}");
            1
        }
    }
}
