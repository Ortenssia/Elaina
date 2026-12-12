//! Windows mixer metadata for Elaina and its own WebView2 audio processes.
//! Never changes playback, volume, grouping, or the shared browser installation.
use std::{collections::HashMap, sync::mpsc, thread, time::Duration};
use windows::{
    core::{w, Interface, HSTRING, PWSTR},
    Win32::{
        Media::Audio::{
            eRender, IAudioSessionControl2, IAudioSessionManager2, IMMDeviceEnumerator,
            MMDeviceEnumerator, DEVICE_STATE_ACTIVE,
        },
        System::Com::{
            CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize, CLSCTX_ALL,
            COINIT_MULTITHREADED,
        },
    },
};

#[cfg(debug_assertions)]
pub(crate) mod smoke;

struct Apartment;
impl Apartment {
    fn new() -> windows::core::Result<Self> {
        unsafe {
            CoInitializeEx(None, COINIT_MULTITHREADED).ok()?;
        }
        Ok(Self)
    }
}
impl Drop for Apartment {
    fn drop(&mut self) {
        unsafe {
            CoUninitialize();
        }
    }
}

pub(crate) struct Guard {
    stop: mpsc::Sender<()>,
    worker: Option<thread::JoinHandle<()>>,
}
impl Drop for Guard {
    fn drop(&mut self) {
        let _ = self.stop.send(());
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}

pub(crate) fn start() -> Option<Guard> {
    let executable = std::env::current_exe()
        .map_err(|error| {
            tracing::warn!(%error, "Audio mixer identity degraded: executable path unavailable");
        })
        .ok()?;
    let icon = HSTRING::from(format!("{},0", executable.display()));
    let (stop, receive) = mpsc::channel();
    let worker = thread::Builder::new().name("audio-identity".into()).spawn(move || {
        // All COM interfaces are created, used and released on this MTA thread.
        let _apartment = match Apartment::new() {
            Ok(value) => value,
            Err(error) => { tracing::warn!(%error, "Audio mixer identity unavailable"); return; }
        };
        let mut degraded = false;
        let mut tick: u64 = 0;
        loop {
            match refresh(&icon) {
                Ok(_) => {
                    if degraded { tracing::info!("Audio mixer identity recovered"); }
                    degraded = false;
                }
                Err(error) => {
                    if !degraded { tracing::warn!(%error, "Audio mixer identity degraded; playback is unaffected"); }
                    degraded = true;
                }
            }
            // Adaptive cadence: refresh rapidly right after boot (3s, 10s) to catch initial
            // WebView2 audio sessions, then settle to 30s steady-state (~93% fewer full-OS
            // Toolhelp32 + CoreAudio COM wakeups).
            let wait_secs = match tick {
                0 => 3,
                1 => 10,
                _ => 30,
            };
            tick = tick.saturating_add(1);
            if receive.recv_timeout(Duration::from_secs(wait_secs))
                != Err(mpsc::RecvTimeoutError::Timeout)
            {
                break;
            }
        }
    }).map_err(|error| tracing::warn!(%error, "Could not start audio mixer identity worker")).ok()?;
    Some(Guard {
        stop,
        worker: Some(worker),
    })
}

#[derive(Clone, Copy)]
struct Process {
    parent: u32,
    created: u64,
    webview: bool,
}

fn owned_process(pid: u32, root: u32, processes: &HashMap<u32, Process>) -> bool {
    if pid == root {
        return true;
    }
    let mut cursor = pid;
    for _ in 0..processes.len() {
        let Some(child) = processes.get(&cursor) else {
            return false;
        };
        let Some(parent) = processes.get(&child.parent) else {
            return false;
        };
        // Creation ordering prevents an old parent PID reused by a new process
        // from connecting an unrelated browser to this application's tree.
        if !child.webview || child.created < parent.created {
            return false;
        }
        if child.parent == root {
            return true;
        }
        cursor = child.parent;
    }
    false
}

fn processes() -> windows::core::Result<HashMap<u32, Process>> {
    use windows_sys::Win32::{
        Foundation::{CloseHandle, FILETIME, HANDLE, INVALID_HANDLE_VALUE},
        System::{
            Diagnostics::ToolHelp::{
                CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W,
                TH32CS_SNAPPROCESS,
            },
            Threading::{GetProcessTimes, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION},
        },
    };
    struct Handle(HANDLE);
    impl Drop for Handle {
        fn drop(&mut self) {
            unsafe {
                CloseHandle(self.0);
            }
        }
    }
    fn created(pid: u32) -> Option<u64> {
        let handle = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid) };
        if handle.is_null() {
            return None;
        }
        let handle = Handle(handle);
        let (mut start, mut end, mut kernel, mut user) = (
            FILETIME::default(),
            FILETIME::default(),
            FILETIME::default(),
            FILETIME::default(),
        );
        if unsafe { GetProcessTimes(handle.0, &mut start, &mut end, &mut kernel, &mut user) } == 0 {
            return None;
        }
        Some((u64::from(start.dwHighDateTime) << 32) | u64::from(start.dwLowDateTime))
    }
    let snapshot = unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) };
    if snapshot == INVALID_HANDLE_VALUE {
        return Err(windows::core::Error::from_win32());
    }
    let snapshot = Handle(snapshot);
    let mut entry = PROCESSENTRY32W {
        dwSize: std::mem::size_of::<PROCESSENTRY32W>() as u32,
        ..Default::default()
    };
    let mut found = unsafe { Process32FirstW(snapshot.0, &mut entry) };
    let mut result = HashMap::new();
    while found != 0 {
        let end = entry
            .szExeFile
            .iter()
            .position(|value| *value == 0)
            .unwrap_or(entry.szExeFile.len());
        let webview = String::from_utf16_lossy(&entry.szExeFile[..end])
            .eq_ignore_ascii_case("msedgewebview2.exe");
        if webview || entry.th32ProcessID == std::process::id() {
            if let Some(created) = created(entry.th32ProcessID) {
                result.insert(
                    entry.th32ProcessID,
                    Process {
                        parent: entry.th32ParentProcessID,
                        created,
                        webview,
                    },
                );
            }
        }
        found = unsafe { Process32NextW(snapshot.0, &mut entry) };
    }
    Ok(result)
}

fn sessions() -> windows::core::Result<Vec<IAudioSessionControl2>> {
    let enumerator: IMMDeviceEnumerator =
        unsafe { CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)? };
    let endpoints = unsafe { enumerator.EnumAudioEndpoints(eRender, DEVICE_STATE_ACTIVE)? };
    let mut result = Vec::new();
    let mut unavailable = None;
    for index in 0..unsafe { endpoints.GetCount()? } {
        let read_endpoint = || -> windows::core::Result<Vec<IAudioSessionControl2>> {
            let device = unsafe { endpoints.Item(index)? };
            let manager: IAudioSessionManager2 = unsafe { device.Activate(CLSCTX_ALL, None)? };
            let entries = unsafe { manager.GetSessionEnumerator()? };
            let mut sessions = Vec::new();
            for index in 0..unsafe { entries.GetCount()? } {
                // Sessions can disappear while being enumerated.
                if let Ok(session) =
                    unsafe { entries.GetSession(index) }.and_then(|value| value.cast())
                {
                    sessions.push(session);
                }
            }
            Ok(sessions)
        };
        match read_endpoint() {
            Ok(sessions) => result.extend(sessions),
            Err(error) => unavailable = Some(error),
        }
    }
    // An unplugged endpoint must not hide sessions on another working output.
    if result.is_empty() {
        if let Some(error) = unavailable {
            return Err(error);
        }
    }
    Ok(result)
}

fn take_string(value: PWSTR) -> String {
    if value.is_null() {
        return String::new();
    }
    let text = unsafe { value.to_string() }.unwrap_or_default();
    unsafe {
        CoTaskMemFree(Some(value.0.cast()));
    }
    text
}

fn set_identity(session: &IAudioSessionControl2, icon: &HSTRING) -> windows::core::Result<bool> {
    let mut changed = false;
    if take_string(unsafe { session.GetDisplayName()? }) != "Elaina" {
        unsafe {
            session.SetDisplayName(w!("Elaina"), std::ptr::null())?;
        }
        changed = true;
    }
    if take_string(unsafe { session.GetIconPath()? }) != icon.to_string_lossy() {
        unsafe {
            session.SetIconPath(icon, std::ptr::null())?;
        }
        changed = true;
    }
    Ok(changed)
}

fn refresh(icon: &HSTRING) -> windows::core::Result<usize> {
    let processes = processes()?;
    let mut changed = 0;
    let mut last_error = None;
    for session in sessions()? {
        let Ok(pid) = (unsafe { session.GetProcessId() }) else {
            continue;
        };
        if owned_process(pid, std::process::id(), &processes) {
            match set_identity(&session, icon) {
                Ok(updated) => changed += usize::from(updated),
                Err(error) => last_error = Some(error),
            }
        }
    }
    last_error.map_or(Ok(changed), Err)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn ownership_excludes_foreign_browsers_reused_parents_and_cycles() {
        let mut p = HashMap::from([
            (
                10,
                Process {
                    parent: 1,
                    created: 100,
                    webview: false,
                },
            ),
            (
                20,
                Process {
                    parent: 10,
                    created: 110,
                    webview: true,
                },
            ),
            (
                30,
                Process {
                    parent: 20,
                    created: 120,
                    webview: true,
                },
            ),
            (
                40,
                Process {
                    parent: 1,
                    created: 90,
                    webview: true,
                },
            ),
            (
                50,
                Process {
                    parent: 10,
                    created: 120,
                    webview: false,
                },
            ),
        ]);
        assert!(owned_process(10, 10, &p));
        assert!(owned_process(20, 10, &p));
        assert!(owned_process(30, 10, &p));
        assert!(!owned_process(40, 10, &p));
        assert!(!owned_process(50, 10, &p));
        assert!(!owned_process(99, 10, &p));
        p.get_mut(&20).unwrap().created = 130;
        assert!(!owned_process(30, 10, &p));
        p.get_mut(&20).unwrap().parent = 30;
        p.get_mut(&20).unwrap().created = 120;
        assert!(!owned_process(30, 10, &p));
    }
}
