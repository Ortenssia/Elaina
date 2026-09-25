//! Hidden native window acceptance. No production bootstrap, DB or credentials.
use crate::window_manager::{WindowDescriptor, WindowManager};
use std::sync::{
    atomic::{AtomicBool, Ordering},
    Arc,
};
use std::time::Duration;
use tauri::{Emitter, Listener, Manager, WebviewUrl, WebviewWindowBuilder, WindowEvent};

pub(crate) fn run() -> i32 {
    let profile =
        std::env::temp_dir().join(format!("elaina-settings-smoke-{}", std::process::id()));
    let previous = std::env::var_os("WEBVIEW2_USER_DATA_FOLDER");
    std::env::set_var("WEBVIEW2_USER_DATA_FOLDER", &profile);
    let mut context = tauri::generate_context!();
    context.config_mut().app.windows.clear();
    let result = tauri::Builder::default()
        .register_uri_scheme_protocol("settings-fixture", |_, _| {
            tauri::http::Response::builder().header("Content-Type", "text/html")
                .body(b"<html><head><title>hidden parent</title></head></html>".to_vec()).unwrap()
        })
        .setup(|app| {
            let parent = WebviewWindowBuilder::new(app, "settings", WebviewUrl::External("settings-fixture://localhost/".parse()?))
                .visible(false).focused(false).skip_taskbar(true)
                .additional_browser_args("--autoplay-policy=no-user-gesture-required").build()?;
            let submitted = Arc::new(AtomicBool::new(false));
            let ui_proof = Arc::new(AtomicBool::new(false));
            let proof = ui_proof.clone();
            parent.listen("provider-setup-ui-proof", move |_| { proof.store(true, Ordering::SeqCst); });
            let done = Arc::new(AtomicBool::new(false));
            let handle = app.handle().clone();
            parent.listen("provider-setup-ready", move |event| {
                let Ok(value) = serde_json::from_str::<serde_json::Value>(event.payload()) else { return; };
                let _ = handle.emit_to("provider_setup", "provider-setup-context", serde_json::json!({
                    "session":value["session"], "names":["Existing"], "requestLimit":null
                }));
                if let Some(child) = handle.get_webview_window("provider_setup") {
                    let _ = child.eval(r#"
                      if (!window.__providerSmokeStarted) {
                        window.__providerSmokeStarted = true;
                        const poll = setInterval(async () => {
                          const name = document.getElementById('provider-name');
                          const button = document.querySelector('button[type=submit]');
                          if (!name || !button || button.disabled) return;
                          clearInterval(poll);
                          const input = async (id, value) => {
                            const element = document.getElementById(id);
                            Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value').set.call(element, value);
                            element.dispatchEvent(new Event('input', { bubbles:true }));
                            await new Promise(resolve => setTimeout(resolve, 30));
                          };
                          const apiType = document.getElementById('provider-api-type');
                          if (!apiType || apiType.options.length !== 6) return;
                          apiType.value = 'anthropic';
                          apiType.dispatchEvent(new Event('change', { bubbles:true }));
                          await new Promise(resolve => setTimeout(resolve, 30));
                          await input('provider-name', 'NativeFixture');
                          await input('provider-url', 'http://127.0.0.1:12345/v1');
                          await input('provider-key', 'fixture-only');
                          if (document.getElementById('provider-key').type !== 'password') return;
                          await window.__TAURI_INTERNALS__.invoke('plugin:event|emit_to', {
                            target: {kind:'AnyLabel', label:'settings'}, event:'provider-setup-ui-proof', payload:{masked:true}
                          });
                          document.querySelector('form').dispatchEvent(new Event('submit', { bubbles:true, cancelable:true }));
                        }, 50);
                      }
                    "#);
                }
            });
            let valid_submission = submitted.clone();
            let handle = app.handle().clone();
            parent.listen("provider-setup-submit", move |event| {
                let Ok(value) = serde_json::from_str::<serde_json::Value>(event.payload()) else { return; };
                let valid = value["name"] == "NativeFixture"
                    && value["config"]["base_url"] == "http://127.0.0.1:12345/v1"
                    && value["config"]["api_key"] == "fixture-only"
                    && value["config"]["max_tokens"] == 2048
                    && value["config"]["api_type"] == "anthropic"
                    && ui_proof.load(Ordering::SeqCst);
                valid_submission.store(valid, Ordering::SeqCst);
                let _ = handle.emit_to("provider_setup", "provider-setup-result", serde_json::json!({ "request":value["request"] }));
            });
            let manager = WindowManager::new(app.handle().clone());
            manager.open_window_visible(WindowDescriptor {
                id:"provider_setup".into(), title:"Elaina · Provider smoke".into(),
                url:"index.html?window=provider_setup".into(), width:560.0, height:730.0,
                min_width:Some(480.0), min_height:Some(560.0), resizable:true,
                transparent:true, decorations:false, always_on_top:false,
            }, false).map_err(std::io::Error::other)?;
            let child = app.get_webview_window("provider_setup").ok_or("Missing child")?;
            let owner = unsafe { windows_sys::Win32::UI::WindowsAndMessaging::GetWindow(
                child.hwnd()?.0 as _, windows_sys::Win32::UI::WindowsAndMessaging::GW_OWNER
            ) };
            let owned = owner == parent.hwnd()?.0 as _;
            let hidden = !child.is_visible()? && !parent.is_visible()?;
            let completed = done.clone();
            let handle = app.handle().clone();
            child.on_window_event(move |event| {
                if matches!(event, WindowEvent::Destroyed) {
                    completed.store(true, Ordering::SeqCst);
                    let ok = owned && hidden && submitted.load(Ordering::SeqCst);
                    println!("{}", serde_json::json!({"ok":ok,"method":"hidden_native_provider_window", "native_parent":owned,"hidden":hidden,"real_form_submission":submitted.load(Ordering::SeqCst),"acknowledged_close":true}));
                    handle.exit(if ok { 0 } else { 1 });
                }
            });
            let handle = app.handle().clone();
            std::thread::spawn(move || {
                for _ in 0..120 {
                    if done.load(Ordering::SeqCst) { return; }
                    std::thread::sleep(Duration::from_millis(250));
                }
                eprintln!("Hidden provider window acceptance timed out");
                handle.exit(1);
            });
            Ok(())
        }).build(context);
    let code = match result {
        Ok(app) => app.run_return(|_, _| {}),
        Err(error) => {
            eprintln!("{error}");
            1
        }
    };
    match previous {
        Some(value) => std::env::set_var("WEBVIEW2_USER_DATA_FOLDER", value),
        None => std::env::remove_var("WEBVIEW2_USER_DATA_FOLDER"),
    }
    for _ in 0..10 {
        if std::fs::remove_dir_all(&profile).is_ok() {
            break;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    code
}
