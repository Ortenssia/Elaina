// Helper functions used by capability wrappers. LLM-facing schemas are derived
// from registered CapabilityDescriptor values in `capabilities.rs`, and tool
// execution must enter through `tool_adapter::dispatch_capability_via_runtime`.

pub use super::web_search::{
    clear_browser_page_cache, clip_web_page_to_world, extract_web_links, read_web_page,
    validate_browser_url, web_search,
};

fn open_elaina_browser(
    url: &str,
    title: &str,
    event_bus: &crate::interface::bus::EventBus,
) -> String {
    let url = match validate_browser_url(url) {
        Ok(url) => url,
        Err(message) => return message,
    };
    event_bus.emit(crate::interface::event_types::AppEvent::Ui(
        crate::interface::event_types::UiEvent::BrowserOpen {
            url: url.clone(),
            title: title.to_string(),
        },
    ));
    format!("Requested Elaina browser open: {}", url)
}

fn close_elaina_browser(event_bus: &crate::interface::bus::EventBus) -> String {
    event_bus.emit(crate::interface::event_types::AppEvent::Ui(
        crate::interface::event_types::UiEvent::BrowserClose,
    ));
    "Requested Elaina browser close.".to_string()
}

// ── Tool 2: Read File ────────────────────────────────────────────────────────

fn read_file(filepath: &str) -> String {
    let raw_path = std::path::PathBuf::from(filepath);
    let root = crate::infra::loader::paths::get_project_root();

    let absolute_path = if raw_path.is_absolute() {
        raw_path
    } else {
        root.join(raw_path)
    };

    let resolved_path = match absolute_path.canonicalize() {
        Ok(p) => p,
        Err(e) => {
            return format!(
                "Error reading file: file does not exist or invalid path: {}",
                e
            )
        }
    };

    let allowed_dirs = vec![
        root.join("elaina-rs")
            .canonicalize()
            .unwrap_or_else(|_| root.join("elaina-rs")),
        root.join("Config")
            .canonicalize()
            .unwrap_or_else(|_| root.join("Config")),
        root.join("Tool")
            .join("debug")
            .canonicalize()
            .unwrap_or_else(|_| root.join("Tool").join("debug")),
        root.join("Tool")
            .join("docs")
            .canonicalize()
            .unwrap_or_else(|_| root.join("Tool").join("docs")),
    ];

    let allowed_files = vec![
        root.join("README.md")
            .canonicalize()
            .unwrap_or_else(|_| root.join("README.md")),
        root.join("ARCHITECTURE.md")
            .canonicalize()
            .unwrap_or_else(|_| root.join("ARCHITECTURE.md")),
        root.join("FRAMEWORK.zh-CN.md")
            .canonicalize()
            .unwrap_or_else(|_| root.join("FRAMEWORK.zh-CN.md")),
        root.join("MANUAL.zh-CN.md")
            .canonicalize()
            .unwrap_or_else(|_| root.join("MANUAL.zh-CN.md")),
        root.join("pyproject.toml")
            .canonicalize()
            .unwrap_or_else(|_| root.join("pyproject.toml")),
    ];

    let is_allowed_dir = allowed_dirs
        .iter()
        .any(|dir| resolved_path.starts_with(dir));
    let is_allowed_file = allowed_files.iter().any(|file| &resolved_path == file);

    if !is_allowed_dir && !is_allowed_file {
        return "Error reading file: file path is outside approved readable project areas"
            .to_string();
    }

    match std::fs::read_to_string(&resolved_path) {
        Ok(content) => content,
        Err(e) => format!("Error reading file: {}", e),
    }
}

// ── Tool 3: Set System Volume ────────────────────────────────────────────────

pub(crate) fn get_system_volume() -> Option<i32> {
    #[cfg(target_os = "windows")]
    {
        let script = "
            $AudioCode = @'
            using System;
            using System.Runtime.InteropServices;
            [Guid(\"5CDF2C82-841E-4546-9722-0CF74078229A\"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
            interface IAudioEndpointVolume {
                int f(); int g(); int h(); int i();
                int SetMasterVolumeLevelScalar(float fLevel, Guid pguidEventContext);
                int j();
                int GetMasterVolumeLevelScalar(out float pfLevel);
                int k(); int l(); int m(); int n();
                int SetMute([MarshalAs(UnmanagedType.Bool)] bool bMute, Guid pguidEventContext);
                int GetMute(out bool pbMute);
            }
            [Guid(\"D666063F-1587-4E43-81F1-B948E807363F\"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
            interface IMMDevice {
                int Activate(ref Guid id, int clsCtx, int activationParams, out IAudioEndpointVolume aev);
            }
            [Guid(\"A95664D2-9614-4F35-A746-DE8DB63617E6\"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
            interface IMMDeviceEnumerator {
                int f();
                int GetDefaultAudioEndpoint(int dataFlow, int role, out IMMDevice endpoint);
            }
            [ComImport, Guid(\"BCDE0395-E52F-467C-8E3D-C4579291692E\")]
            class MMDeviceEnumeratorComObject { }
            public class Audio {
                static IAudioEndpointVolume Vol() {
                    var enumerator = new MMDeviceEnumeratorComObject() as IMMDeviceEnumerator;
                    IMMDevice dev = null;
                    Marshal.ThrowExceptionForHR(enumerator.GetDefaultAudioEndpoint(0, 1, out dev));
                    IAudioEndpointVolume epv = null;
                    var epvid = typeof(IAudioEndpointVolume).GUID;
                    Marshal.ThrowExceptionForHR(dev.Activate(ref epvid, 23, 0, out epv));
                    return epv;
                }
                public static float Volume {
                    get { float v = -1; Marshal.ThrowExceptionForHR(Vol().GetMasterVolumeLevelScalar(out v)); return v; }
                }
            }
            '@
            Add-Type -TypeDefinition $AudioCode
            [Audio]::Volume
        ";
        let mut cmd = std::process::Command::new("powershell");
        cmd.arg("-NoProfile").arg("-Command").arg(script);

        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x08000000); // CREATE_NO_WINDOW

        if let Ok(output) = cmd.output() {
            if output.status.success() {
                let out_str = String::from_utf8_lossy(&output.stdout);
                if let Ok(val) = out_str.trim().parse::<f32>() {
                    return Some((val * 100.0).round() as i32);
                }
            }
        }
    }
    None
}

fn set_system_volume(volume_percent: i32) -> String {
    let val = volume_percent.clamp(0, 100);

    #[cfg(target_os = "windows")]
    {
        let script = format!(
            "$AudioCode = @'\n\
             using System;\n\
             using System.Runtime.InteropServices;\n\
             [Guid(\"5CDF2C82-841E-4546-9722-0CF74078229A\"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]\n\
             interface IAudioEndpointVolume {{\n\
                 int f(); int g(); int h(); int i();\n\
                 int SetMasterVolumeLevelScalar(float fLevel, Guid pguidEventContext);\n\
                 int j();\n\
                 int GetMasterVolumeLevelScalar(out float pfLevel);\n\
                 int k(); int l(); int m(); int n();\n\
                 int SetMute([MarshalAs(UnmanagedType.Bool)] bool bMute, Guid pguidEventContext);\n\
                 int GetMute(out bool pbMute);\n\
             }}\n\
             [Guid(\"D666063F-1587-4E43-81F1-B948E807363F\"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]\n\
             interface IMMDevice {{\n\
                 int Activate(ref Guid id, int clsCtx, int activationParams, out IAudioEndpointVolume aev);\n\
             }}\n\
             [Guid(\"A95664D2-9614-4F35-A746-DE8DB63617E6\"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]\n\
             interface IMMDeviceEnumerator {{\n\
                 int f();\n\
                 int GetDefaultAudioEndpoint(int dataFlow, int role, out IMMDevice endpoint);\n\
             }}\n\
             [ComImport, Guid(\"BCDE0395-E52F-467C-8E3D-C4579291692E\")]\n\
             class MMDeviceEnumeratorComObject {{ }}\n\
             public class Audio {{\n\
                 static IAudioEndpointVolume Vol() {{\n\
                     var enumerator = new MMDeviceEnumeratorComObject() as IMMDeviceEnumerator;\n\
                     IMMDevice dev = null;\n\
                     Marshal.ThrowExceptionForHR(enumerator.GetDefaultAudioEndpoint(0, 1, out dev));\n\
                     IAudioEndpointVolume epv = null;\n\
                     var epvid = typeof(IAudioEndpointVolume).GUID;\n\
                     Marshal.ThrowExceptionForHR(dev.Activate(ref epvid, 23, 0, out epv));\n\
                     return epv;\n\
                 }}\n\
                 public static float Volume {{\n\
                     get {{ float v = -1; Marshal.ThrowExceptionForHR(Vol().GetMasterVolumeLevelScalar(out v)); return v; }}\n\
                     set {{ Marshal.ThrowExceptionForHR(Vol().SetMasterVolumeLevelScalar(value, Guid.Empty)); }}\n\
                 }}\n\
                 public static bool Mute {{\n\
                     get {{ bool m = false; Marshal.ThrowExceptionForHR(Vol().GetMute(out m)); return m; }}\n\
                     set {{ Marshal.ThrowExceptionForHR(Vol().SetMute(value, Guid.Empty)); }}\n\
                 }}\n\
             }}\n\
             '@\n\
             Add-Type -TypeDefinition $AudioCode\n\
             [Audio]::Volume = {}\n\
             [Audio]::Mute = $false\n\
             [Audio]::Volume",
            val as f32 / 100.0
        );
        let mut cmd = std::process::Command::new("powershell");
        cmd.arg("-NoProfile").arg("-Command").arg(&script);

        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x08000000); // CREATE_NO_WINDOW

        match cmd.output() {
            Ok(output) => {
                if output.status.success() {
                    let out_str = String::from_utf8_lossy(&output.stdout);
                    let readback_val = out_str
                        .trim()
                        .parse::<f32>()
                        .ok()
                        .map(|v| (v * 100.0).round() as i32)
                        .unwrap_or(val);
                    format!(
                        "Success: Windows system volume set to {}%. Readback value: {}%.",
                        val, readback_val
                    )
                } else {
                    let err_str = String::from_utf8_lossy(&output.stderr);
                    format!("Error adjusting volume: {}", err_str.trim())
                }
            }
            Err(e) => format!("Error running volume controller: {}", e),
        }
    }
    #[cfg(not(target_os = "windows"))]
    {
        use crate::infra::coding_agent::tool_discovery::find_command;
        if find_command("wpctl").is_some() {
            let volume_str = format!("{}%", val);
            let _ = std::process::Command::new("wpctl")
                .args(["set-volume", "@DEFAULT_AUDIO_SINK@", &volume_str])
                .status();
            let _ = std::process::Command::new("wpctl")
                .args(["set-mute", "@DEFAULT_AUDIO_SINK@", "0"])
                .status();
            return format!(
                "Success: Linux system volume adjusted to approximately {}% via wpctl (PipeWire).",
                val
            );
        }

        if find_command("pactl").is_some() {
            let volume_str = format!("{}%", val);
            let _ = std::process::Command::new("pactl")
                .args(["set-sink-volume", "@DEFAULT_SINK@", &volume_str])
                .status();
            let _ = std::process::Command::new("pactl")
                .args(["set-sink-mute", "@DEFAULT_SINK@", "false"])
                .status();
            return format!("Success: Linux system volume adjusted to approximately {}% via pactl (PulseAudio).", val);
        }

        if find_command("amixer").is_some() {
            let volume_str = format!("{}%", val);
            let _ = std::process::Command::new("amixer")
                .args(["sset", "Master", &volume_str])
                .status();
            let _ = std::process::Command::new("amixer")
                .args(["sset", "Master", "unmute"])
                .status();
            return format!(
                "Success: Linux system volume adjusted to approximately {}% via amixer.",
                val
            );
        }

        format!("Error: no volume control backend (wpctl, pactl, amixer) found on Linux. Target volume: {}%", val)
    }
}

// ── Tool 4: Change Avatar Skin ───────────────────────────────────────────────

fn relative_skin_path(
    character_dir: &std::path::Path,
    candidate: &std::path::Path,
) -> Option<String> {
    candidate
        .strip_prefix(character_dir)
        .ok()
        .map(|path| path.to_string_lossy().replace('\\', "/"))
}

fn select_skin_candidate(
    candidates: &[std::path::PathBuf],
    character_dir: &std::path::Path,
    current_skin: &str,
    requested_skin: &str,
) -> std::result::Result<std::path::PathBuf, String> {
    let requested = requested_skin.trim().to_lowercase();
    if requested.is_empty() {
        let current = crate::runtime::settings::config::normalize_skin_path(current_skin)
            .unwrap_or_else(|_| current_skin.trim().replace('\\', "/"));
        return candidates
            .iter()
            .find(|candidate| {
                relative_skin_path(character_dir, candidate)
                    .map(|path| path != current)
                    .unwrap_or(false)
            })
            .or_else(|| candidates.first())
            .cloned()
            .ok_or_else(|| "No valid skin assets are available".to_string());
    }

    // Load wardrobe descriptors to check explicit aliases/display names/keywords
    let wardrobe =
        crate::infra::loader::character::CharacterDescriptor::load_from_dir(character_dir)
            .map(|desc| desc.wardrobe)
            .unwrap_or_default();

    // Helper to extract the relative path and find the corresponding OutfitDescriptor
    let find_outfit = |candidate: &std::path::Path| {
        let candidate_folder = candidate
            .parent()
            .and_then(|parent| parent.file_name())
            .map(|name| name.to_string_lossy().to_lowercase())?;
        wardrobe.iter().find(|outfit| {
            std::path::Path::new(&outfit.render_config.model_path)
                .parent()
                .and_then(|parent| parent.file_name())
                .map(|name| name.to_string_lossy().to_lowercase() == candidate_folder)
                .unwrap_or(false)
        })
    };

    // Rank 1: Exact folder name match
    let mut rank1_matches = Vec::new();
    // Rank 2: Exact filename stem match
    let mut rank2_matches = Vec::new();
    // Rank 3: Explicit configured alias/name/display_name/keyword match
    let mut rank3_matches = Vec::new();
    // Rank 4: Unique normalized fuzzy/substring match
    let mut rank4_matches = Vec::new();

    for candidate in candidates {
        let folder_name = candidate
            .parent()
            .and_then(|parent| parent.file_name())
            .map(|name| name.to_string_lossy().to_lowercase())
            .unwrap_or_default();
        let file_stem = candidate
            .file_stem()
            .map(|name| name.to_string_lossy().to_lowercase())
            .unwrap_or_default();

        if folder_name == requested {
            rank1_matches.push(candidate.clone());
        }
        if file_stem == requested {
            rank2_matches.push(candidate.clone());
        }

        if let Some(outfit) = find_outfit(candidate) {
            let id = outfit.id.trim().to_lowercase();
            let name = outfit.name.trim().to_lowercase();
            let display_name = outfit.display_name.trim().to_lowercase();
            if id == requested
                || name == requested
                || display_name == requested
                || outfit
                    .keywords
                    .iter()
                    .any(|k| k.trim().to_lowercase() == requested)
            {
                rank3_matches.push(candidate.clone());
            }

            if folder_name.contains(&requested)
                || file_stem.contains(&requested)
                || id.contains(&requested)
                || name.contains(&requested)
                || display_name.contains(&requested)
                || outfit
                    .keywords
                    .iter()
                    .any(|k| k.trim().to_lowercase().contains(&requested))
            {
                rank4_matches.push(candidate.clone());
            }
        } else {
            if folder_name.contains(&requested) || file_stem.contains(&requested) {
                rank4_matches.push(candidate.clone());
            }
        }
    }

    if !rank1_matches.is_empty() {
        if rank1_matches.len() == 1 {
            return Ok(rank1_matches[0].clone());
        } else {
            return Err(format!(
                "Ambiguous match: multiple exact folder names match '{}'",
                requested_skin
            ));
        }
    }

    if !rank2_matches.is_empty() {
        if rank2_matches.len() == 1 {
            return Ok(rank2_matches[0].clone());
        } else {
            return Err(format!(
                "Ambiguous match: multiple exact filename stems match '{}'",
                requested_skin
            ));
        }
    }

    if !rank3_matches.is_empty() {
        if rank3_matches.len() == 1 {
            return Ok(rank3_matches[0].clone());
        } else {
            return Err(format!(
                "Ambiguous match: multiple explicit aliases match '{}'",
                requested_skin
            ));
        }
    }

    if !rank4_matches.is_empty() {
        if rank4_matches.len() == 1 {
            return Ok(rank4_matches[0].clone());
        } else {
            let matches_names: Vec<String> = rank4_matches
                .iter()
                .filter_map(|path| {
                    path.parent()
                        .and_then(|parent| parent.file_name())
                        .map(|name| name.to_string_lossy().into_owned())
                })
                .collect();
            return Err(format!(
                "Ambiguous match for '{}': multiple options match. Did you mean one of: {:?}",
                requested_skin.trim(),
                matches_names
            ));
        }
    }

    // No matches found
    let available_names: Vec<String> = candidates
        .iter()
        .filter_map(|path| {
            path.parent()
                .and_then(|parent| parent.file_name())
                .map(|name| name.to_string_lossy().into_owned())
        })
        .collect();
    Err(format!(
        "No matching skin found for '{}'. Available skins: {:?}",
        requested_skin.trim(),
        available_names
    ))
}

async fn change_avatar_skin(skin_name: &str, runtime: &crate::runtime::AppRuntime) -> String {
    let active_character_id = runtime.get_active_character_id();
    let root = crate::infra::loader::paths::get_project_root();
    let character_dir = root.join("Characters").join(&active_character_id);
    let clothing_dir = character_dir.join("Clothing");

    if !clothing_dir.exists() {
        return serde_json::json!({
            "success": false,
            "error": format!("Clothing directory not found for character '{}'", active_character_id),
        }).to_string();
    }

    // Enumerate valid wardrobe assets: one .psd per directory
    let mut candidates: Vec<std::path::PathBuf> = Vec::new();
    if let Ok(entries) = std::fs::read_dir(&clothing_dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                if let Ok(sub_entries) = std::fs::read_dir(&path) {
                    for sub_entry in sub_entries.flatten() {
                        let sub_path = sub_entry.path();
                        if let Some(ext) = sub_path.extension() {
                            if ext.eq_ignore_ascii_case("psd") {
                                candidates.push(sub_path);
                                break;
                            }
                        }
                    }
                }
            }
        }
    }
    candidates.sort();

    if candidates.is_empty() {
        return serde_json::json!({
            "success": false,
            "error": format!("No valid skin assets found for character '{}'", active_character_id),
        })
        .to_string();
    }

    let current_skin = runtime
        .wardrobe_state
        .read()
        .map(|state| state.effective_skin.clone())
        .unwrap_or_default();
    let selected_path = if skin_name == "back" {
        let prev = runtime
            .wardrobe_state
            .read()
            .map(|state| state.previous_committed_skin.clone())
            .unwrap_or_default();
        match prev {
            Some(skin) => character_dir.join(skin),
            None => {
                return serde_json::json!({
                    "success": false,
                    "error": "No previous committed skin to go back to",
                })
                .to_string();
            }
        }
    } else {
        match select_skin_candidate(&candidates, &character_dir, &current_skin, skin_name) {
            Ok(path) => path,
            Err(error) => {
                return serde_json::json!({
                    "success": false,
                    "error": error,
                })
                .to_string()
            }
        }
    };

    let rel_path = match relative_skin_path(&character_dir, &selected_path) {
        Some(path) => path,
        None => {
            return serde_json::json!({
                "success": false,
                "error": "Failed to resolve relative skin path for character",
            })
            .to_string();
        }
    };

    let mut result = match runtime.commit_skin_direct(&rel_path).await {
        Ok(result) => result,
        Err(error) => {
            return serde_json::json!({
                "success": false,
                "error": error.to_string(),
            })
            .to_string()
        }
    };

    let skin_name = selected_path
        .parent()
        .and_then(|parent| parent.file_name())
        .unwrap_or_default()
        .to_string_lossy()
        .to_string();

    result["skin_name"] = serde_json::Value::String(skin_name);
    result.to_string()
}

// ── Tool 5: Manage Todos ─────────────────────────────────────────────────────

/// Public bridge for the TodoManageCapability wrapper.
pub(crate) fn manage_todos_for_capability(
    action: &str,
    task_text: &str,
    task_index: i32,
) -> String {
    manage_todos(action, task_text, task_index)
}

// ── Bridges for Phase 3B/3C capability wrappers ──────────────────────

pub(crate) fn read_file_for_capability(filepath: &str) -> String {
    read_file(filepath)
}

pub(crate) fn set_system_volume_for_capability(volume_percent: i32) -> String {
    set_system_volume(volume_percent)
}

pub(crate) async fn change_avatar_skin_for_capability(
    skin_name: &str,
    runtime: &crate::runtime::AppRuntime,
) -> String {
    change_avatar_skin(skin_name, runtime).await
}

pub(crate) fn open_elaina_browser_for_capability(
    url: &str,
    title: &str,
    event_bus: &crate::interface::bus::EventBus,
) -> String {
    open_elaina_browser(url, title, event_bus)
}

pub(crate) fn close_elaina_browser_for_capability(
    event_bus: &crate::interface::bus::EventBus,
) -> String {
    close_elaina_browser(event_bus)
}

fn manage_todos(action: &str, task_text: &str, task_index: i32) -> String {
    let world_dir = crate::infra::loader::paths::get_elaina_world_dir();
    let todo_path = world_dir.join("TODO.md");

    let mut todos = Vec::new();
    if todo_path.exists() {
        if let Ok(content) = std::fs::read_to_string(&todo_path) {
            for line in content.lines() {
                let trimmed = line.trim();
                if trimmed.starts_with("- [ ")
                    || trimmed.starts_with("- [x]")
                    || trimmed.starts_with("- []")
                {
                    todos.push(trimmed.to_string());
                }
            }
        }
    }

    let action_lower = action.trim().to_lowercase();
    let msg = match action_lower.as_str() {
        "list" => {
            if todos.is_empty() {
                return "Task list in Characters/Elaina/World/TODO.md is currently empty."
                    .to_string();
            }
            let mut formatted = vec!["Elaina's Task Board:".to_string()];
            for (idx, task) in todos.iter().enumerate() {
                formatted.push(format!("{}: {}", idx, task));
            }
            return formatted.join("\n");
        }
        "add" => {
            let task_trimmed = task_text.trim();
            if task_trimmed.is_empty() {
                return "Error: task_text is required to add a task.".to_string();
            }
            let new_task = format!("- [ ] {}", task_trimmed);
            todos.push(new_task);
            format!("Successfully added task: '{}'", task_trimmed)
        }
        "update" => {
            if task_index < 0 || task_index >= todos.len() as i32 {
                return format!(
                    "Error: invalid task_index {}. Current range: 0 to {}",
                    task_index,
                    todos.len() as i32 - 1
                );
            }
            let idx = task_index as usize;
            let task = &todos[idx];
            if task.starts_with("- [ ]") || task.starts_with("- []") {
                todos[idx] = task
                    .replacen("- [ ]", "- [x]", 1)
                    .replacen("- []", "- [x]", 1);
                format!("Task {} marked as COMPLETED.", task_index)
            } else {
                todos[idx] = task.replacen("- [x]", "- [ ]", 1);
                format!("Task {} marked as ACTIVE.", task_index)
            }
        }
        "remove" => {
            if task_index < 0 || task_index >= todos.len() as i32 {
                return format!("Error: invalid task_index {}.", task_index);
            }
            let removed = todos.remove(task_index as usize);
            format!("Successfully removed task: '{}'", removed)
        }
        "clear" => {
            todos.clear();
            "All TODO board tasks cleared.".to_string()
        }
        _ => return format!("Error: unknown action '{}'.", action),
    };

    let mut file_content = "# Elaina's Task Board\n\n".to_string();
    if todos.is_empty() {
        file_content.push_str("No tasks listed.\n");
    } else {
        file_content.push_str(&todos.join("\n"));
        file_content.push('\n');
    }

    if let Err(e) = std::fs::create_dir_all(&world_dir) {
        return format!("Error creating Elaina World directory: {}", e);
    }

    match std::fs::write(&todo_path, file_content) {
        Ok(_) => msg,
        Err(e) => format!("Error saving Characters/Elaina/World/TODO.md: {}", e),
    }
}

#[cfg(test)]
mod tests {
    use super::{relative_skin_path, select_skin_candidate};
    use std::path::PathBuf;

    fn get_test_character_dir() -> PathBuf {
        crate::infra::loader::paths::get_project_root()
            .join("Characters")
            .join("Elaina")
    }

    #[test]
    fn unspecified_skin_selects_a_different_portable_path() {
        let character_dir = get_test_character_dir();
        let current = character_dir.join("Clothing").join("书店").join("书店.psd");
        let alternate = character_dir
            .join("Clothing")
            .join("咖啡店")
            .join("咖啡店.psd");
        let candidates = vec![current, alternate];

        let selected =
            select_skin_candidate(&candidates, &character_dir, "Clothing/书店/书店.psd", "")
                .expect("selection");

        assert_eq!(
            relative_skin_path(&character_dir, &selected).as_deref(),
            Some("Clothing/咖啡店/咖啡店.psd")
        );
    }

    #[test]
    fn named_skin_matches_folder_name() {
        let character_dir = get_test_character_dir();
        let expected = character_dir
            .join("Clothing")
            .join("咖啡店")
            .join("咖啡店.psd");
        let candidates = vec![
            character_dir.join("Clothing").join("书店").join("书店.psd"),
            expected.clone(),
        ];

        assert_eq!(
            select_skin_candidate(&candidates, &character_dir, "", "咖啡店")
                .expect("named selection"),
            expected
        );
    }

    #[test]
    fn overlapping_names_prefer_exact_match() {
        let character_dir = get_test_character_dir();
        let exact_skin = character_dir.join("Clothing").join("私服").join("私服.psd");
        let overlap_skin = character_dir
            .join("Clothing")
            .join("学院私服")
            .join("学院私服.psd");
        let candidates = vec![overlap_skin, exact_skin.clone()];

        // Requesting "私服" should exactly match the "私服" folder, not "学院私服"
        let selected = select_skin_candidate(&candidates, &character_dir, "", "私服")
            .expect("exact selection");
        assert_eq!(selected, exact_skin);
    }

    #[test]
    fn ambiguous_fuzzy_matches_rejected() {
        let character_dir = get_test_character_dir();
        let skin1 = character_dir.join("Clothing").join("私服").join("私服.psd");
        let skin2 = character_dir
            .join("Clothing")
            .join("学院私服")
            .join("学院私服.psd");
        let candidates = vec![skin1, skin2];

        // Requesting "私" matches both "私服" and "学院私服" fuzzy, so it's ambiguous
        let result = select_skin_candidate(&candidates, &character_dir, "", "私");
        assert!(result.is_err());
        let err_msg = result.err().unwrap();
        assert!(err_msg.contains("Ambiguous match"));
    }

    #[test]
    fn alias_configured_matches_resolved() {
        let character_dir = get_test_character_dir();
        // "学院制服" is the display_name of "school_uniform", whose model_path is ".../学院私服/学院私服.psd"
        let expected = character_dir
            .join("Clothing")
            .join("学院私服")
            .join("学院私服.psd");
        let candidates = vec![
            character_dir.join("Clothing").join("私服").join("私服.psd"),
            expected.clone(),
        ];

        let selected = select_skin_candidate(&candidates, &character_dir, "", "学院制服")
            .expect("alias selection");
        assert_eq!(selected, expected);
    }
}
