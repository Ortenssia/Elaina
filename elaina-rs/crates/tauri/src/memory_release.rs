use serde::Serialize;
use tauri::State;

use crate::ManagedAppState;

#[derive(Debug, Clone, Copy, Default, Serialize)]
pub struct ProcessMemorySnapshot {
    pub working_set_bytes: Option<u64>,
    pub private_bytes: Option<u64>,
}

/// Resident memory for the whole Elaina process group.
///
/// The desktop shell is one Rust process plus WebView2 children. Reporting only
/// the Rust process makes the reclaim button look ineffective, because the
/// renderers it cannot trim hold most of the footprint. This snapshot makes the
/// split explicit instead of hiding it.
#[derive(Debug, Clone, Copy, Default, Serialize)]
pub struct ProcessGroupMemorySnapshot {
    pub self_working_set_bytes: Option<u64>,
    pub self_private_bytes: Option<u64>,
    pub descendant_count: usize,
    pub webview2_descendant_count: usize,
    /// Python descendants. The supervised voice engines are the expected
    /// members: each one holds a full torch runtime plus its model.
    pub python_descendant_count: usize,
    pub python_descendant_working_set_bytes: Option<u64>,
    pub descendant_working_set_bytes: Option<u64>,
    pub total_working_set_bytes: Option<u64>,
    pub method: &'static str,
}

#[derive(Debug, Serialize)]
pub struct MemoryReleaseReport {
    pub status: String,
    pub before: ProcessMemorySnapshot,
    pub after: ProcessMemorySnapshot,
    pub group_before: ProcessGroupMemorySnapshot,
    pub group_after: ProcessGroupMemorySnapshot,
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
    let group_before = process_group_memory();
    let memory_release = context.memory_service.release_transient_caches();
    let tts_release = context.tts_service.release_idle_managed_services().await;
    tokio::task::yield_now().await;
    let trim = trim_current_process_working_set();
    let after = current_process_memory();
    let group_after = process_group_memory();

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
    if group_before.descendant_count > 0 {
        actions.push(format!(
            "Measured {} descendant process(es): {} WebView2 renderer(s), {} Python voice/service process(es)",
            group_before.descendant_count,
            group_before.webview2_descendant_count,
            group_before.python_descendant_count
        ));
    } else {
        actions.push(format!(
            "No descendant process was visible to the sampler ({})",
            group_before.method
        ));
    }
    actions.extend(tts_release.errors);

    Ok(MemoryReleaseReport {
        status: status.to_string(),
        before,
        after,
        group_before,
        group_after,
        working_set_reduced_bytes,
        embedding_entries_cleared: memory_release.embedding_entries_cleared,
        lore_cache_cleared: memory_release.lore_cache_cleared,
        tts_services_stopped: tts_release.services_stopped,
        active_speech_skipped: tts_release.active_speech_skipped,
        actions,
        limitations: vec![
            "Durable memory, dialogue, relationship state, user facts, and world knowledge were not deleted".to_string(),
            "Working-set reduction is resident memory, not guaranteed permanent heap or commit release".to_string(),
            "The trim targets the Elaina process only; WebView2 child processes are reported but never trimmed".to_string(),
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
fn process_group_memory() -> ProcessGroupMemorySnapshot {
    use windows_sys::Win32::Foundation::{CloseHandle, INVALID_HANDLE_VALUE};
    use windows_sys::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W,
        TH32CS_SNAPPROCESS,
    };
    use windows_sys::Win32::System::Threading::GetCurrentProcessId;

    let self_snapshot = current_process_memory();
    let mut group = ProcessGroupMemorySnapshot {
        self_working_set_bytes: self_snapshot.working_set_bytes,
        self_private_bytes: self_snapshot.private_bytes,
        method: "toolhelp32",
        ..Default::default()
    };

    // Enumerate every process once, then walk the descendant tree from this
    // process. WebView2 renderers are grandchildren (app -> browser -> renderer),
    // so a direct-children scan would miss the processes that matter most.
    let mut children: std::collections::HashMap<u32, Vec<(u32, String)>> =
        std::collections::HashMap::new();
    let snapshot = unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) };
    if snapshot == INVALID_HANDLE_VALUE {
        group.method = "toolhelp32_unavailable";
        return group;
    }
    let mut entry = PROCESSENTRY32W::default();
    entry.dwSize = std::mem::size_of::<PROCESSENTRY32W>() as u32;
    let mut has_entry = unsafe { Process32FirstW(snapshot, &mut entry) } != 0;
    while has_entry {
        let name_len = entry
            .szExeFile
            .iter()
            .position(|code| *code == 0)
            .unwrap_or(entry.szExeFile.len());
        let name = String::from_utf16_lossy(&entry.szExeFile[..name_len]).to_ascii_lowercase();
        children
            .entry(entry.th32ParentProcessID)
            .or_default()
            .push((entry.th32ProcessID, name));
        has_entry = unsafe { Process32NextW(snapshot, &mut entry) } != 0;
    }
    unsafe { CloseHandle(snapshot) };

    let mut pending = vec![unsafe { GetCurrentProcessId() }];
    let mut visited = std::collections::HashSet::new();
    let mut descendant_bytes: u64 = 0;
    let mut python_bytes: u64 = 0;
    let mut measured_any = false;
    let mut measured_python = false;
    while let Some(parent) = pending.pop() {
        let Some(direct) = children.get(&parent) else {
            continue;
        };
        for (pid, name) in direct {
            if !visited.insert(*pid) {
                continue;
            }
            pending.push(*pid);
            group.descendant_count += 1;
            let is_webview = name.starts_with("msedgewebview2");
            let is_python = name.starts_with("python");
            if is_webview {
                group.webview2_descendant_count += 1;
            }
            if is_python {
                group.python_descendant_count += 1;
            }
            if let Some(bytes) = working_set_of(*pid) {
                descendant_bytes += bytes;
                measured_any = true;
                if is_python {
                    python_bytes += bytes;
                    measured_python = true;
                }
            }
        }
    }

    if measured_any {
        group.descendant_working_set_bytes = Some(descendant_bytes);
        group.total_working_set_bytes = self_snapshot
            .working_set_bytes
            .map(|own| own + descendant_bytes);
    } else if group.descendant_count == 0 {
        // A single-process run is a real state (for example the low-memory
        // resident mode), not a sampling failure.
        group.total_working_set_bytes = self_snapshot.working_set_bytes;
    }
    if measured_python {
        group.python_descendant_working_set_bytes = Some(python_bytes);
    }
    group
}

#[cfg(target_os = "windows")]
fn working_set_of(pid: u32) -> Option<u64> {
    use std::mem::size_of;
    use windows_sys::Win32::Foundation::CloseHandle;
    use windows_sys::Win32::System::ProcessStatus::{
        GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS, PROCESS_MEMORY_COUNTERS_EX,
    };
    use windows_sys::Win32::System::Threading::{
        OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION,
    };

    let handle = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid) };
    if handle.is_null() {
        return None;
    }
    let mut counters = PROCESS_MEMORY_COUNTERS_EX::default();
    counters.cb = size_of::<PROCESS_MEMORY_COUNTERS_EX>() as u32;
    let success = unsafe {
        GetProcessMemoryInfo(
            handle,
            (&mut counters as *mut PROCESS_MEMORY_COUNTERS_EX).cast::<PROCESS_MEMORY_COUNTERS>(),
            size_of::<PROCESS_MEMORY_COUNTERS_EX>() as u32,
        )
    };
    unsafe { CloseHandle(handle) };
    if success == 0 {
        None
    } else {
        Some(counters.WorkingSetSize as u64)
    }
}

#[cfg(not(target_os = "windows"))]
fn process_group_memory() -> ProcessGroupMemorySnapshot {
    let self_snapshot = current_process_memory();
    ProcessGroupMemorySnapshot {
        self_working_set_bytes: self_snapshot.working_set_bytes,
        self_private_bytes: self_snapshot.private_bytes,
        descendant_count: 0,
        webview2_descendant_count: 0,
        python_descendant_count: 0,
        python_descendant_working_set_bytes: None,
        descendant_working_set_bytes: None,
        total_working_set_bytes: self_snapshot.working_set_bytes,
        method: "self_only_no_group_sampler",
    }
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
    use super::{current_process_memory, process_group_memory, trim_current_process_working_set};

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

    #[test]
    fn group_sampler_reports_the_app_process_and_its_descendants() {
        let group = process_group_memory();

        #[cfg(target_os = "windows")]
        {
            assert_eq!(group.method, "toolhelp32");
            assert!(group.self_working_set_bytes.is_some());
            if let (Some(total), Some(own)) =
                (group.total_working_set_bytes, group.self_working_set_bytes)
            {
                assert!(
                    total >= own,
                    "the group total must never be smaller than the Elaina process alone"
                );
            }
            // The test binary is not a Tauri shell, so it must not claim
            // WebView2 children it does not have.
            assert_eq!(group.webview2_descendant_count, 0);
            assert_eq!(group.python_descendant_count, 0);
        }

        #[cfg(not(target_os = "windows"))]
        {
            assert_eq!(group.method, "self_only_no_group_sampler");
            assert_eq!(group.descendant_count, 0);
        }
    }

    /// Proves the descendant walk actually enumerates and measures another
    /// process, which is the part the WebView2 attribution depends on.
    #[cfg(target_os = "windows")]
    #[test]
    fn group_sampler_sees_and_measures_a_spawned_child() {
        let baseline = process_group_memory().descendant_count;
        let mut child = std::process::Command::new("cmd")
            .args(["/C", "ping", "-n", "6", "127.0.0.1"])
            .stdout(std::process::Stdio::null())
            .spawn()
            .expect("failed to spawn the sampler probe child");

        // Give the child a moment to appear in the process table.
        std::thread::sleep(std::time::Duration::from_millis(400));
        let group = process_group_memory();

        assert!(
            group.descendant_count > baseline,
            "the sampler must see the spawned child (baseline {baseline}, saw {})",
            group.descendant_count
        );
        assert!(
            group.descendant_working_set_bytes.is_some(),
            "the sampler must be able to read a child's working set"
        );

        let _ = child.kill();
        let _ = child.wait();
    }
}
