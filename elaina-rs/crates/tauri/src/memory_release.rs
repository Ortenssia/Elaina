use serde::Serialize;
use tauri::State;

use crate::ManagedAppState;

#[derive(Debug, Clone, Copy, Default, Serialize)]
pub struct ProcessMemorySnapshot {
    pub working_set_bytes: Option<u64>,
    pub private_bytes: Option<u64>,
}

#[derive(Debug, Serialize)]
pub struct MemoryReleaseReport {
    pub status: String,
    pub before: ProcessMemorySnapshot,
    pub after: ProcessMemorySnapshot,
    pub working_set_reduced_bytes: Option<u64>,
    pub embedding_entries_cleared: usize,
    pub lore_cache_cleared: bool,
    pub tts_services_stopped: usize,
    pub active_speech_skipped: bool,
    pub actions: Vec<String>,
    pub limitations: Vec<String>,
}

#[derive(Debug)]
struct TrimOutcome {
    status: &'static str,
    detail: String,
}

#[tauri::command]
pub async fn release_memory(
    state: State<'_, ManagedAppState>,
) -> std::result::Result<MemoryReleaseReport, String> {
    let context = {
        let state = state
            .lock()
            .map_err(|_| "Elaina state lock is unavailable".to_string())?;
        state
            .app_context
            .clone()
            .ok_or_else(|| "Elaina is still starting; try again shortly".to_string())?
    };

    let before = current_process_memory();
    let memory_release = context.memory_service.release_transient_caches();
    let tts_release = context.tts_service.release_idle_managed_services().await;
    tokio::task::yield_now().await;
    let trim = trim_current_process_working_set();
    let after = current_process_memory();

    let working_set_reduced_bytes = before
        .working_set_bytes
        .zip(after.working_set_bytes)
        .map(|(before, after)| before.saturating_sub(after));

    let status = if tts_release.errors.is_empty() {
        trim.status
    } else {
        "degraded"
    };
    let mut actions = vec![format!(
        "Cleared {} reconstructible embedding cache entries",
        memory_release.embedding_entries_cleared
    )];
    actions.push(if memory_release.lore_cache_cleared {
        "Discarded the reconstructible world-book snapshot cache".to_string()
    } else {
        "World-book snapshot cache was already empty".to_string()
    });
    if tts_release.active_speech_skipped {
        actions.push("Kept voice services running because speech is active".to_string());
    } else {
        actions.push(format!(
            "Stopped {} idle managed voice service(s)",
            tts_release.services_stopped
        ));
    }
    actions.push(trim.detail);
    actions.extend(tts_release.errors);

    Ok(MemoryReleaseReport {
        status: status.to_string(),
        before,
        after,
        working_set_reduced_bytes,
        embedding_entries_cleared: memory_release.embedding_entries_cleared,
        lore_cache_cleared: memory_release.lore_cache_cleared,
        tts_services_stopped: tts_release.services_stopped,
        active_speech_skipped: tts_release.active_speech_skipped,
        actions,
        limitations: vec![
            "Durable memory, dialogue, relationship state, user facts, and world knowledge were not deleted".to_string(),
            "Working-set reduction is resident memory, not guaranteed permanent heap or commit release".to_string(),
            "The self-only trim does not manipulate unrelated applications or WebView2 child processes".to_string(),
        ],
    })
}

#[cfg(target_os = "windows")]
fn current_process_memory() -> ProcessMemorySnapshot {
    use std::mem::size_of;
    use windows_sys::Win32::System::ProcessStatus::{
        GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS, PROCESS_MEMORY_COUNTERS_EX,
    };
    use windows_sys::Win32::System::Threading::GetCurrentProcess;

    let mut counters = PROCESS_MEMORY_COUNTERS_EX::default();
    counters.cb = size_of::<PROCESS_MEMORY_COUNTERS_EX>() as u32;
    let success = unsafe {
        GetProcessMemoryInfo(
            GetCurrentProcess(),
            (&mut counters as *mut PROCESS_MEMORY_COUNTERS_EX).cast::<PROCESS_MEMORY_COUNTERS>(),
            size_of::<PROCESS_MEMORY_COUNTERS_EX>() as u32,
        )
    };
    if success == 0 {
        return ProcessMemorySnapshot::default();
    }
    ProcessMemorySnapshot {
        working_set_bytes: Some(counters.WorkingSetSize as u64),
        private_bytes: Some(counters.PrivateUsage as u64),
    }
}

#[cfg(target_os = "linux")]
fn current_process_memory() -> ProcessMemorySnapshot {
    let working_set_bytes = std::fs::read_to_string("/proc/self/status")
        .ok()
        .and_then(|status| {
            status.lines().find_map(|line| {
                line.strip_prefix("VmRSS:")?
                    .split_whitespace()
                    .next()?
                    .parse::<u64>()
                    .ok()
                    .map(|kilobytes| kilobytes.saturating_mul(1024))
            })
        });
    ProcessMemorySnapshot {
        working_set_bytes,
        private_bytes: None,
    }
}

#[cfg(not(any(target_os = "windows", target_os = "linux")))]
fn current_process_memory() -> ProcessMemorySnapshot {
    ProcessMemorySnapshot::default()
}

#[cfg(target_os = "windows")]
fn trim_current_process_working_set() -> TrimOutcome {
    use windows_sys::Win32::System::ProcessStatus::EmptyWorkingSet;
    use windows_sys::Win32::System::Threading::GetCurrentProcess;

    let success = unsafe { EmptyWorkingSet(GetCurrentProcess()) };
    if success != 0 {
        TrimOutcome {
            status: "supported",
            detail: "Requested a Windows working-set trim for the current Elaina process"
                .to_string(),
        }
    } else {
        TrimOutcome {
            status: "degraded",
            detail: format!(
                "Windows declined the current-process working-set trim: {}",
                std::io::Error::last_os_error()
            ),
        }
    }
}

#[cfg(not(target_os = "windows"))]
fn trim_current_process_working_set() -> TrimOutcome {
    TrimOutcome {
        status: "degraded",
        detail: "Portable caches were released; this platform has no supported self working-set trim adapter"
            .to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::{current_process_memory, trim_current_process_working_set};

    #[test]
    fn current_process_adapter_is_self_scoped_and_callable() {
        let before = current_process_memory();
        let outcome = trim_current_process_working_set();
        let after = current_process_memory();

        #[cfg(target_os = "windows")]
        {
            assert!(before.working_set_bytes.is_some());
            assert!(after.working_set_bytes.is_some());
            assert!(matches!(outcome.status, "supported" | "degraded"));
        }

        #[cfg(not(target_os = "windows"))]
        assert_eq!(outcome.status, "degraded");
    }
}
