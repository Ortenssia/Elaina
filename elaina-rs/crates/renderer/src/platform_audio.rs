//! Renderer-owned native WAV playback adapter.
//!
//! Windows uses WinMM's asynchronous file playback. Linux uses the standard
//! `aplay` utility and reports degraded capability when it is unavailable.

use std::path::{Path, PathBuf};

use elaina_render_protocol::event::SupportState;

pub struct NativeAudioPlayer {
    #[cfg(target_os = "linux")]
    child: Option<std::process::Child>,
}

impl NativeAudioPlayer {
    pub fn new() -> Self {
        Self {
            #[cfg(target_os = "linux")]
            child: None,
        }
    }

    pub fn support_state(&self) -> SupportState {
        #[cfg(target_os = "windows")]
        {
            SupportState::Supported
        }
        #[cfg(target_os = "linux")]
        {
            SupportState::Degraded
        }
        #[cfg(not(any(target_os = "windows", target_os = "linux")))]
        {
            SupportState::Unsupported
        }
    }

    pub fn play(&mut self, path: &Path) -> Result<(), String> {
        if !path.is_file() {
            return Err(format!("audio resource does not exist: {}", path.display()));
        }
        self.stop();

        #[cfg(target_os = "windows")]
        {
            use std::os::windows::ffi::OsStrExt;
            let wide = path
                .as_os_str()
                .encode_wide()
                .chain(std::iter::once(0))
                .collect::<Vec<_>>();
            const SND_ASYNC: u32 = 0x0001;
            const SND_NODEFAULT: u32 = 0x0002;
            const SND_FILENAME: u32 = 0x0002_0000;
            let played = unsafe {
                PlaySoundW(
                    wide.as_ptr(),
                    std::ptr::null_mut(),
                    SND_ASYNC | SND_NODEFAULT | SND_FILENAME,
                )
            };
            return (played != 0)
                .then_some(())
                .ok_or_else(|| format!("WinMM rejected WAV resource {}", path.display()));
        }

        #[cfg(target_os = "linux")]
        {
            let child = std::process::Command::new("aplay")
                .arg("-q")
                .arg(path)
                .spawn()
                .map_err(|error| format!("start aplay for {}: {error}", path.display()))?;
            self.child = Some(child);
            return Ok(());
        }

        #[cfg(not(any(target_os = "windows", target_os = "linux")))]
        {
            Err("native WAV playback is unsupported on this platform".into())
        }
    }

    pub fn stop(&mut self) {
        #[cfg(target_os = "windows")]
        unsafe {
            let _ = PlaySoundW(std::ptr::null(), std::ptr::null_mut(), 0);
        }
        #[cfg(target_os = "linux")]
        if let Some(mut child) = self.child.take() {
            let _ = child.kill();
            let _ = child.wait();
        }
    }
}

impl Drop for NativeAudioPlayer {
    fn drop(&mut self) {
        self.stop();
    }
}

pub fn resolve_audio_resource(runtime_root: &Path, resource: &str) -> Result<PathBuf, String> {
    if resource.contains("://") && !resource.starts_with("file://") {
        return Err(format!("unsupported audio resource scheme: {resource}"));
    }
    let resource_path = resource.strip_prefix("file://").unwrap_or(resource);
    let candidate = PathBuf::from(resource_path);
    let candidate = if candidate.is_absolute() {
        candidate
    } else {
        runtime_root.join(candidate)
    };
    let root = runtime_root
        .canonicalize()
        .map_err(|error| format!("resolve runtime root {}: {error}", runtime_root.display()))?;
    let resolved = candidate
        .canonicalize()
        .map_err(|error| format!("resolve audio resource {}: {error}", candidate.display()))?;
    if !resolved.starts_with(&root) {
        return Err(format!(
            "audio resource escapes runtime root: {}",
            resolved.display()
        ));
    }
    Ok(resolved)
}

#[cfg(target_os = "windows")]
#[link(name = "winmm")]
extern "system" {
    fn PlaySoundW(psz_sound: *const u16, module: *mut std::ffi::c_void, flags: u32) -> i32;
}
