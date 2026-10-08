#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

#[cfg(target_os = "windows")]
mod single_instance {
    use std::ffi::c_void;

    const ERROR_ALREADY_EXISTS: u32 = 183;
    const MUTEX_NAME: &str = "Local\\ElainaTauriDesktopShell";

    #[link(name = "kernel32")]
    extern "system" {
        fn CreateMutexW(
            attributes: *const c_void,
            initial_owner: i32,
            name: *const u16,
        ) -> *mut c_void;
        fn CloseHandle(handle: *mut c_void) -> i32;
        fn GetLastError() -> u32;
    }

    pub struct Guard(*mut c_void);

    impl Drop for Guard {
        fn drop(&mut self) {
            unsafe {
                CloseHandle(self.0);
            }
        }
    }

    pub fn acquire() -> Option<Guard> {
        let name = MUTEX_NAME
            .encode_utf16()
            .chain(std::iter::once(0))
            .collect::<Vec<_>>();
        let handle = unsafe { CreateMutexW(std::ptr::null(), 0, name.as_ptr()) };
        if handle.is_null() {
            return None;
        }
        if unsafe { GetLastError() } == ERROR_ALREADY_EXISTS {
            unsafe {
                CloseHandle(handle);
            }
            return None;
        }
        Some(Guard(handle))
    }
}

#[cfg(not(target_os = "windows"))]
mod single_instance {
    pub struct Guard;

    pub fn acquire() -> Option<Guard> {
        Some(Guard)
    }
}

/// Release log rotation ceiling. The log is append-only next to the
/// executable, so an uncapped file grows for the lifetime of the install.
/// Debug builds log to stdout, so this is only read by the release writer.
#[cfg_attr(debug_assertions, allow(dead_code))]
const MAX_LOG_BYTES: u64 = 8 * 1024 * 1024;

/// Resolve the tracing level for this launch.
///
/// `DEBUG` is no longer the default for debug builds: it emitted per-statement
/// SQL logging that dominated startup CPU and allocation churn. Opt in with
/// `--debug-log` / `--verbose` or `ELAINA_LOG_LEVEL=debug`.
fn resolve_log_level() -> tracing::Level {
    let flag =
        std::env::args_os().any(|argument| argument == "--debug-log" || argument == "--verbose");
    log_level_from(flag, std::env::var("ELAINA_LOG_LEVEL").ok().as_deref())
}

fn log_level_from(verbose_flag: bool, env_value: Option<&str>) -> tracing::Level {
    if verbose_flag {
        return tracing::Level::DEBUG;
    }
    match env_value.unwrap_or_default().to_ascii_lowercase().as_str() {
        "debug" | "trace" => tracing::Level::DEBUG,
        "warn" => tracing::Level::WARN,
        "error" => tracing::Level::ERROR,
        _ => tracing::Level::INFO,
    }
}

/// Rotate the log file once it exceeds `MAX_LOG_BYTES`, keeping one previous
/// file so a recent investigation is not lost. Only the release writer calls
/// this; it stays compiled in debug builds so the behaviour is unit tested.
#[cfg_attr(debug_assertions, allow(dead_code))]
fn rotate_log_if_needed(path: &std::path::Path) {
    let Ok(metadata) = std::fs::metadata(path) else {
        return;
    };
    if metadata.len() < MAX_LOG_BYTES {
        return;
    }
    let previous = path.with_extension("log.1");
    let _ = std::fs::remove_file(&previous);
    let _ = std::fs::rename(path, &previous);
}

#[cfg(debug_assertions)]
mod reliability_smoke;
mod workbench_restore;

fn main() {
    // Parse before any smoke/fixture entry point can bypass restore validation.
    // This does not load configuration or touch the database.
    let restore = match workbench_restore::parse(std::env::args_os().skip(1)) {
        Ok(request) => request,
        Err(error) => {
            eprintln!("Workbench restore refused: {error}");
            std::process::exit(2);
        }
    };

    #[cfg(debug_assertions)]
    if std::env::args().any(|arg| arg == "--e5-memory-smoke") {
        std::process::exit(elaina_tauri::run_e5_memory_smoke());
    }
    #[cfg(debug_assertions)]
    if std::env::args().any(|arg| arg == "--render-memory-smoke") {
        std::process::exit(elaina_tauri::run_render_memory_smoke());
    }
    #[cfg(all(debug_assertions, target_os = "windows"))]
    if std::env::args().any(|arg| arg == "--companion-layout-smoke") {
        std::process::exit(elaina_tauri::run_companion_layout_smoke());
    }

    #[cfg(all(debug_assertions, target_os = "windows"))]
    if std::env::args().any(|arg| arg == "--shortcut-smoke") {
        std::process::exit(elaina_tauri::run_shortcut_smoke());
    }
    #[cfg(all(debug_assertions, target_os = "windows"))]
    if std::env::args().any(|arg| arg == "--quick-ask-smoke") {
        std::process::exit(elaina_tauri::run_quick_ask_smoke());
    }
    #[cfg(all(debug_assertions, target_os = "windows"))]
    if std::env::args().any(|arg| arg == "--settings-window-smoke") {
        std::process::exit(elaina_tauri::run_settings_window_smoke());
    }
    #[cfg(all(debug_assertions, target_os = "windows"))]
    if std::env::args_os().any(|argument| argument == "--audio-identity-smoke") {
        std::process::exit(elaina_tauri::run_audio_identity_smoke());
    }

    // The reliability smoke starts this executable as its fixture MCP server
    // and as its fixture ACP coding agent.
    #[cfg(debug_assertions)]
    if std::env::args_os().any(|argument| argument == "--mcp-fixture-server") {
        std::process::exit(elaina_core::infra::mcp::fixture::serve_stdio());
    }
    #[cfg(debug_assertions)]
    if std::env::args_os().any(|argument| argument == "--acp-fixture-agent") {
        std::process::exit(elaina_core::infra::hub_worker::fixture::serve_stdio());
    }
    // Installs and handshakes the coding worker presets (downloads packages).
    #[cfg(debug_assertions)]
    if std::env::args_os().any(|argument| argument == "--hub-worker-preset-check") {
        let ids = std::env::args()
            .skip_while(|argument| argument != "--hub-worker-preset-check")
            .skip(1)
            .collect();
        std::process::exit(elaina_core::ops::hub_worker_presets::run(ids));
    }
    #[cfg(debug_assertions)]
    if std::env::args_os().any(|argument| argument == "--reliability-smoke") {
        std::process::exit(reliability_smoke::run());
    }

    let Some(_single_instance) = single_instance::acquire() else {
        if restore.is_some() {
            eprintln!("Workbench restore refused: Elaina is still running or its single-instance guard could not be acquired. Close Elaina before restoring.");
            std::process::exit(1);
        }
        return;
    };

    if let Some(request) = restore {
        std::process::exit(workbench_restore::run(request));
    }

    #[cfg(debug_assertions)]
    {
        // Debug: 输出到终端。默认 INFO，避免逐条 SQL 日志主导启动开销；
        // 需要详细日志时使用 --debug-log / --verbose 或 ELAINA_LOG_LEVEL=debug。
        tracing_subscriber::fmt()
            .with_max_level(resolve_log_level())
            .with_target(false)
            .init();
    }

    #[cfg(not(debug_assertions))]
    {
        // Release: 控制台已隐藏，将日志写入 exe 同目录的 elaina.log（带轮转）。
        use std::fs::OpenOptions;
        let log_dir = std::env::current_exe()
            .ok()
            .and_then(|p| p.parent().map(|d| d.to_path_buf()))
            .unwrap_or_else(|| std::path::PathBuf::from("."));
        let log_path = log_dir.join("elaina.log");
        rotate_log_if_needed(&log_path);
        if let Ok(file) = OpenOptions::new().create(true).append(true).open(&log_path) {
            tracing_subscriber::fmt()
                .with_max_level(resolve_log_level())
                .with_target(false)
                .with_ansi(false)
                .with_writer(std::sync::Mutex::new(file))
                .init();
        }
        // 若文件无法打开则完全静默运行
    }

    elaina_tauri::run()
}

#[cfg(test)]
mod tests {
    use super::{log_level_from, rotate_log_if_needed, MAX_LOG_BYTES};

    #[test]
    fn debug_logging_is_opt_in() {
        assert_eq!(log_level_from(false, None), tracing::Level::INFO);
        assert_eq!(log_level_from(false, Some("")), tracing::Level::INFO);
        assert_eq!(log_level_from(false, Some("info")), tracing::Level::INFO);
        assert_eq!(log_level_from(true, None), tracing::Level::DEBUG);
        assert_eq!(log_level_from(false, Some("DEBUG")), tracing::Level::DEBUG);
        assert_eq!(log_level_from(false, Some("warn")), tracing::Level::WARN);
        assert_eq!(log_level_from(false, Some("error")), tracing::Level::ERROR);
    }

    #[test]
    fn log_rotates_once_past_the_ceiling_and_keeps_one_previous_file() {
        let unique = format!(
            "elaina_log_rotate_{}.log",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        );
        let path = std::env::temp_dir().join(unique);
        let previous = path.with_extension("log.1");

        std::fs::write(&path, b"small").unwrap();
        rotate_log_if_needed(&path);
        assert!(path.exists(), "a small log must not be rotated");

        std::fs::write(&path, vec![b'x'; (MAX_LOG_BYTES + 1) as usize]).unwrap();
        rotate_log_if_needed(&path);
        assert!(!path.exists(), "an oversized log must be rotated away");
        assert!(previous.exists(), "one previous log file is kept");

        std::fs::write(&path, b"small").unwrap();
        rotate_log_if_needed(&path);
        assert!(path.exists());
        assert!(previous.exists(), "the previous log survives a small run");

        let _ = std::fs::remove_file(&path);
        let _ = std::fs::remove_file(&previous);
    }
}
