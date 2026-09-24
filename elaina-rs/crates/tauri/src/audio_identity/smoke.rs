//! Explicit debug-only fixture: isolated hidden WebView, inaudible audio, no app bootstrap.
use super::*;
use tauri::{WebviewUrl, WebviewWindowBuilder};

#[derive(PartialEq)]
struct Metadata {
    name: String,
    icon: String,
    volume: f32,
    muted: bool,
}

fn snapshot() -> windows::core::Result<HashMap<String, (u32, Metadata)>> {
    let mut result = HashMap::new();
    for session in sessions()? {
        let id = take_string(unsafe { session.GetSessionInstanceIdentifier()? });
        let pid = unsafe { session.GetProcessId()? };
        let volume: windows::Win32::Media::Audio::ISimpleAudioVolume = session.cast()?;
        let metadata = Metadata {
            name: take_string(unsafe { session.GetDisplayName()? }),
            icon: take_string(unsafe { session.GetIconPath()? }),
            volume: unsafe { volume.GetMasterVolume()? },
            muted: unsafe { volume.GetMute()? }.as_bool(),
        };
        result.insert(id, (pid, metadata));
    }
    Ok(result)
}

fn verify() -> Result<serde_json::Value, String> {
    let _apartment = Apartment::new().map_err(|e| e.to_string())?;
    let icon = HSTRING::from(format!(
        "{},0",
        std::env::current_exe()
            .map_err(|e| e.to_string())?
            .display()
    ));
    // Wait for the actual WebView2 audio utility process to publish a stream.
    for _ in 0..40 {
        let processes = processes().map_err(|e| e.to_string())?;
        let before = snapshot().map_err(|e| e.to_string())?;
        let owned: Vec<_> = before
            .iter()
            .filter(|(_, (pid, _))| {
                *pid != std::process::id() && owned_process(*pid, std::process::id(), &processes)
            })
            .map(|(id, _)| id.clone())
            .collect();
        if owned.is_empty() {
            thread::sleep(Duration::from_millis(250));
            continue;
        }
        let guard = start().ok_or("Identity worker did not start")?;
        let mut after = HashMap::new();
        for _ in 0..20 {
            thread::sleep(Duration::from_millis(250));
            after = snapshot().map_err(|e| e.to_string())?;
            if owned.iter().all(|id| {
                after.get(id).is_some_and(|(_, value)| {
                    value.name == "Elaina" && value.icon == icon.to_string_lossy()
                })
            }) {
                break;
            }
        }
        drop(guard);
        for id in &owned {
            let (_, metadata) = after.get(id).ok_or("Fixture audio session disappeared")?;
            if metadata.name != "Elaina" || metadata.icon != icon.to_string_lossy() {
                return Err("Audio session name/icon did not round-trip".into());
            }
            let original = &before[id].1;
            if original.volume != metadata.volume || original.muted != metadata.muted {
                return Err("Identity worker changed audio volume/mute".into());
            }
        }
        let mut foreign_checked = 0;
        for (id, (pid, metadata)) in &before {
            if !owned_process(*pid, std::process::id(), &processes) {
                if let Some((_, current)) = after.get(id) {
                    if current != metadata {
                        return Err("Foreign audio metadata changed".into());
                    }
                    foreign_checked += 1;
                }
            }
        }
        if refresh(&icon).map_err(|e| e.to_string())? != 0 {
            return Err("Unchanged audio sessions were unnecessarily updated".into());
        }
        return Ok(serde_json::json!({
            "ok":true, "method":"hidden_webview2_zero_gain_core_audio_readback",
            "webview_sessions":owned.len(), "worker_applied":true, "volume_unchanged":true,
            "foreign_sessions_unchanged":foreign_checked, "display_name":"Elaina",
            "icon_path":icon.to_string_lossy(), "idempotent":true
        }));
    }
    let tree = processes().map_err(|e| e.to_string())?;
    let owned = tree
        .keys()
        .filter(|pid| owned_process(**pid, std::process::id(), &tree))
        .count();
    Err(format!(
        "No fixture audio session: {owned} owned processes, {} audio sessions",
        snapshot().map_err(|e| e.to_string())?.len()
    ))
}

pub(crate) fn run() -> i32 {
    let root = std::env::temp_dir().join(format!("elaina-audio-identity-{}", std::process::id()));
    if let Err(error) = std::fs::create_dir_all(&root) {
        eprintln!("{error}");
        return 1;
    }
    let previous = std::env::var_os("WEBVIEW2_USER_DATA_FOLDER");
    std::env::set_var("WEBVIEW2_USER_DATA_FOLDER", &root);
    let mut context = tauri::generate_context!();
    context.config_mut().app.windows.clear();
    let profile = root.clone();
    let app = tauri::Builder::default()
        .register_uri_scheme_protocol("audio-fixture", |_, _| {
            tauri::http::Response::builder()
                .header("Content-Type", "text/html; charset=utf-8")
                .body(b"<html><head><title>audio fixture</title></head><body></body></html>".to_vec())
                .expect("static fixture response")
        })
        .setup(move |app| {
            WebviewWindowBuilder::new(
                app,
                "audio-identity-fixture",
                WebviewUrl::External("audio-fixture://localhost/".parse()?),
            )
            .visible(false)
            .focused(false)
            .skip_taskbar(true)
            .data_directory(profile)
            .additional_browser_args("--autoplay-policy=no-user-gesture-required")
            .on_document_title_changed(|_, title| eprintln!("Audio fixture: {title}"))
            .initialization_script(
                r#"
                const startAudio = () => {
                    document.title = 'starting audio';
                    try {
                    const context = new AudioContext();
                    const oscillator = context.createOscillator();
                    const gain = context.createGain();
                    gain.gain.value = 0;
                    oscillator.connect(gain).connect(context.destination);
                    oscillator.start(); context.onstatechange = () => document.title = context.state;
                    context.resume().then(() => document.title = context.state).catch(e => document.title = String(e));
                    window.fixtureAudio = { context, oscillator, gain };
                    } catch(e) { document.title = String(e); }
                };
                if(document.readyState === "loading") window.addEventListener("DOMContentLoaded", startAudio);
                else startAudio();
            "#,
            )
            .build()?;
            let handle = app.handle().clone();
            thread::spawn(move || {
                let (code, report) = match verify() {
                    Ok(report) => (0, report),
                    Err(error) => (1, serde_json::json!({"ok":false,"error":error})),
                };
                println!("{report}");
                handle.exit(code);
            });
            Ok(())
        })
        .build(context);
    let result = match app {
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
    // WebView2 can briefly retain its profile after the hidden window closes.
    for _ in 0..10 {
        if std::fs::remove_dir_all(&root).is_ok() {
            break;
        }
        thread::sleep(Duration::from_millis(100));
    }
    result
}
