//! Runs only on a private Windows desktop supplied by the acceptance launcher.
use std::sync::{
    atomic::{AtomicBool, Ordering},
    Arc,
};
use tauri::{Listener, WebviewUrl, WebviewWindowBuilder};

pub(crate) fn run() -> i32 {
    let Ok(script_path) = std::env::var("ELAINA_LAYOUT_SMOKE_SCRIPT") else {
        return 2;
    };
    let Ok(expected) = std::env::var("ELAINA_PRIVATE_DESKTOP") else {
        return 2;
    };
    if !expected.starts_with("elaina_layout_") || desktop_name().as_deref() != Some(&expected) {
        return 2;
    }
    println!("PRIVATE_DESKTOP {expected}");
    let Ok(script) = std::fs::read_to_string(script_path) else {
        return 2;
    };
    let profile = std::env::temp_dir().join(format!("elaina-layout-smoke-{}", std::process::id()));
    std::env::set_var("WEBVIEW2_USER_DATA_FOLDER", &profile);
    let mut context = tauri::generate_context!();
    context.config_mut().app.windows.clear();
    let done = Arc::new(AtomicBool::new(false));
    let result = tauri::Builder::default()
        .setup(move |app| {
            let handle = app.handle().clone();
            let finished = done.clone();
            app.listen("layout-smoke-result", move |event| {
                println!("{}", event.payload());
                let ok = serde_json::from_str::<serde_json::Value>(event.payload())
                    .ok()
                    .and_then(|v| v["passed"].as_bool())
                    .unwrap_or(false);
                finished.store(true, Ordering::SeqCst);
                handle.exit(if ok { 0 } else { 1 });
            });
            app.listen("layout-smoke-memory", |event| {
                println!("MEMORY {}", serde_json::json!({"phase":event.payload(),
                    "group":crate::memory_release::process_group_memory()}));
            });
            app.listen("layout-smoke-step", |event| {
                println!("STEP {}", event.payload());
            });
            WebviewWindowBuilder::new(
                app,
                "main",
                WebviewUrl::App("index.html?window=layout_smoke".into()),
            )
            .initialization_script("window.__ELAINA_WINDOW_ID__ = 'provider_setup';")
            .visible(false)
            .focused(false)
            .skip_taskbar(true)
            .transparent(true)
            .decorations(false)
            .inner_size(850.0, 650.0)
            .min_inner_size(480.0, 360.0)
            .on_page_load(move |window, payload| {
                if matches!(payload.event(), tauri::webview::PageLoadEvent::Finished) {
                    let _ = window.eval(&script);
                }
            })
            .build()?;
            let handle = app.handle().clone();
            std::thread::spawn(move || {
                for _ in 0..180 {
                    if done.load(Ordering::SeqCst) {
                        return;
                    }
                    std::thread::sleep(std::time::Duration::from_millis(250));
                }
                eprintln!("Native layout smoke timed out");
                handle.exit(1);
            });
            Ok(())
        })
        .build(context);
    let code = match result {
        Ok(app) => app.run_return(|_, _| {}),
        Err(e) => {
            eprintln!("{e}");
            1
        }
    };
    std::env::remove_var("WEBVIEW2_USER_DATA_FOLDER");
    let _ = std::fs::remove_dir_all(profile);
    code
}

fn desktop_name() -> Option<String> {
    #[link(name = "user32")]
    extern "system" {
        fn GetThreadDesktop(id: u32) -> *mut std::ffi::c_void;
        fn GetUserObjectInformationW(
            handle: *mut std::ffi::c_void,
            index: i32,
            info: *mut std::ffi::c_void,
            len: u32,
            needed: *mut u32,
        ) -> i32;
    }
    #[link(name = "kernel32")]
    extern "system" {
        fn GetCurrentThreadId() -> u32;
    }
    let mut name = [0_u16; 256];
    let mut needed = 0;
    unsafe {
        let desktop = GetThreadDesktop(GetCurrentThreadId());
        if GetUserObjectInformationW(desktop, 2, name.as_mut_ptr().cast(), 512, &mut needed) == 0 {
            return None;
        }
    }
    Some(String::from_utf16_lossy(
        &name[..name.iter().position(|c| *c == 0)?],
    ))
}
