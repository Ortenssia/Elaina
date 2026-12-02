//! Cross-OS Tier-0 environment sensor (zero-token, low-overhead).
//!
//! Reports explicit capability honesty (`Supported | Degraded | Unsupported | Unknown`).
//! On Windows, samples idle time, foreground window title, and foreground process
//! executable name using Win32 FFI (`user32` + `kernel32`).

use crate::domain::perception::{RawEnvironmentSample, SensorSupport};

pub trait EnvironmentSensor: Send + Sync {
    fn sample(&self) -> RawEnvironmentSample;
}

#[derive(Debug, Default, Clone, Copy)]
pub struct SystemEnvironmentSensor;

impl EnvironmentSensor for SystemEnvironmentSensor {
    fn sample(&self) -> RawEnvironmentSample {
        sample_platform()
    }
}

pub fn sample_system_environment() -> RawEnvironmentSample {
    sample_platform()
}

#[cfg(target_os = "windows")]
fn sample_platform() -> RawEnvironmentSample {
    let idle_ms = win32::get_system_idle_ms();
    let (process_name, window_title) = win32::get_foreground_process_and_title();
    let proc_lower = process_name.as_deref().unwrap_or("").to_lowercase();
    let title_lower = window_title.as_deref().unwrap_or("").to_lowercase();
    let in_meeting_or_call = proc_lower.contains("zoom")
        || proc_lower.contains("teams")
        || proc_lower.contains("wemeet")
        || proc_lower.contains("tencentmeeting")
        || title_lower.contains("腾讯会议")
        || title_lower.contains("zoom meeting");

    RawEnvironmentSample {
        support: SensorSupport::Supported,
        idle_ms,
        process_name,
        window_title,
        in_meeting_or_call,
        media: None,
    }
}

#[cfg(target_os = "windows")]
mod win32 {
    use std::ffi::c_void;

    const PROCESS_QUERY_LIMITED_INFORMATION: u32 = 0x1000;

    #[repr(C)]
    struct LASTINPUTINFO {
        cb_size: u32,
        dw_time: u32,
    }

    #[link(name = "user32")]
    extern "system" {
        fn GetLastInputInfo(plii: *mut LASTINPUTINFO) -> i32;
        fn GetForegroundWindow() -> *mut c_void;
        fn GetWindowTextW(hwnd: *mut c_void, lp_string: *mut u16, n_max_count: i32) -> i32;
        fn GetWindowThreadProcessId(hwnd: *mut c_void, lpdw_process_id: *mut u32) -> u32;
        fn GetTickCount() -> u32;
    }

    #[link(name = "kernel32")]
    extern "system" {
        fn OpenProcess(
            dw_desired_access: u32,
            b_inherit_handle: i32,
            dw_process_id: u32,
        ) -> *mut c_void;
        fn QueryFullProcessImageNameW(
            h_process: *mut c_void,
            dw_flags: u32,
            lp_exe_name: *mut u16,
            lpdw_size: *mut u32,
        ) -> i32;
        fn CloseHandle(h_object: *mut c_void) -> i32;
    }

    pub fn get_system_idle_ms() -> u64 {
        let mut lii = LASTINPUTINFO {
            cb_size: std::mem::size_of::<LASTINPUTINFO>() as u32,
            dw_time: 0,
        };
        unsafe {
            if GetLastInputInfo(&mut lii) != 0 {
                let tick = GetTickCount();
                if tick >= lii.dw_time {
                    (tick - lii.dw_time) as u64
                } else {
                    ((u32::MAX - lii.dw_time) + tick) as u64
                }
            } else {
                0
            }
        }
    }

    pub fn get_foreground_process_and_title() -> (Option<String>, Option<String>) {
        unsafe {
            let hwnd = GetForegroundWindow();
            if hwnd.is_null() {
                return (None, None);
            }
            let mut title_buf = vec![0u16; 256];
            let len = GetWindowTextW(hwnd, title_buf.as_mut_ptr(), title_buf.len() as i32);
            let title = if len > 0 {
                Some(String::from_utf16_lossy(&title_buf[..len as usize]))
            } else {
                None
            };

            let mut pid: u32 = 0;
            GetWindowThreadProcessId(hwnd, &mut pid);
            let process_name = if pid != 0 {
                query_process_basename(pid)
            } else {
                None
            };
            (process_name, title)
        }
    }

    unsafe fn query_process_basename(pid: u32) -> Option<String> {
        let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if handle.is_null() {
            return None;
        }
        let mut buf = vec![0u16; 512];
        let mut size = buf.len() as u32;
        let ok = QueryFullProcessImageNameW(handle, 0, buf.as_mut_ptr(), &mut size);
        CloseHandle(handle);
        if ok == 0 || size == 0 {
            return None;
        }
        let full = String::from_utf16_lossy(&buf[..size as usize]);
        std::path::Path::new(&full)
            .file_name()
            .and_then(|name| name.to_str())
            .map(ToOwned::to_owned)
    }
}

#[cfg(not(target_os = "windows"))]
fn sample_platform() -> RawEnvironmentSample {
    use crate::infra::tool_discovery::find_command;
    use std::process::Command;

    let mut idle_ms = 0;
    let mut has_idle = false;
    if find_command("xprintidle").is_some() {
        if let Ok(output) = Command::new("xprintidle").output() {
            if output.status.success() {
                if let Ok(ms) = String::from_utf8_lossy(&output.stdout).trim().parse::<u64>() {
                    idle_ms = ms;
                    has_idle = true;
                }
            }
        }
    }

    let mut window_title = None;
    if find_command("xdotool").is_some() {
        if let Ok(output) = Command::new("xdotool")
            .args(["getwindowfocus", "getwindowname"])
            .output()
        {
            if output.status.success() {
                let title = String::from_utf8_lossy(&output.stdout).trim().to_string();
                if !title.is_empty() {
                    window_title = Some(title);
                }
            }
        }
    }

    let support = if has_idle || window_title.is_some() {
        SensorSupport::Degraded
    } else {
        SensorSupport::Unsupported
    };

    RawEnvironmentSample {
        support,
        idle_ms,
        process_name: None,
        window_title,
        in_meeting_or_call: false,
        media: None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn system_sensor_returns_valid_support_state_without_panicking() {
        let sample = sample_system_environment();
        if cfg!(target_os = "windows") {
            assert_eq!(sample.support, SensorSupport::Supported);
        } else {
            assert!(matches!(
                sample.support,
                SensorSupport::Degraded | SensorSupport::Unsupported
            ));
        }
    }
}
