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

fn set_system_volume(volume_percent: i32) -> String {
    let val = volume_percent.clamp(0, 100);
    let steps = val / 2;

    #[cfg(target_os = "windows")]
    {
        let script = format!(
            "$w = New-Object -ComObject Wscript.Shell; \
             for($i=0;$i-lt 50;$i++){{$w.SendKeys([char]174)}}; \
             for($i=0;$i-lt {};$i++){{$w.SendKeys([char]175)}}",
            steps
        );
        let mut cmd = std::process::Command::new("powershell");
        cmd.arg("-NoProfile").arg("-Command").arg(&script);

        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x08000000); // CREATE_NO_WINDOW

        match cmd.spawn() {
            Ok(_) => format!(
                "Success: Windows system volume adjusted to approximately {}%.",
                val
            ),
            Err(e) => format!("Error adjusting volume: {}", e),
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
            return format!("Success: Linux system volume adjusted to approximately {}% via wpctl (PipeWire).", val);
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
            return format!("Success: Linux system volume adjusted to approximately {}% via amixer.", val);
        }

        format!("Error: no volume control backend (wpctl, pactl, amixer) found on Linux. Target volume: {}%", val)
    }
}

// ── Tool 4: Change Avatar Skin ───────────────────────────────────────────────

fn change_avatar_skin(skin_name: &str, event_bus: &crate::interface::bus::EventBus) -> String {
    let name_trimmed = skin_name.trim();
    if name_trimmed.is_empty() {
        return "Error: skin_name cannot be empty.".to_string();
    }

    let root = crate::infra::loader::paths::get_project_root();
    let clothing_dir = root.join("Characters").join("Elaina").join("Clothing");
    if !clothing_dir.exists() {
        return "Error: Clothing Models directory not found.".to_string();
    }

    let mut candidates = Vec::new();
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

    let mut matched_path = None;
    let name_lower = name_trimmed.to_lowercase();

    for path in &candidates {
        let folder_name = path
            .parent()
            .and_then(|p| p.file_name())
            .map(|f| f.to_string_lossy().to_lowercase())
            .unwrap_or_default();
        let file_name = path
            .file_name()
            .map(|f| f.to_string_lossy().to_lowercase())
            .unwrap_or_default();

        if folder_name.contains(&name_lower) || file_name.contains(&name_lower) {
            matched_path = Some(path.clone());
            break;
        }
    }

    let selected_path = match matched_path {
        Some(p) => p,
        None => {
            let available_names: Vec<String> = candidates
                .iter()
                .filter_map(|p| {
                    p.parent()
                        .and_then(|parent| parent.file_name())
                        .map(|f| f.to_string_lossy().into_owned())
                })
                .collect();
            return format!(
                "Error: No matching skin found for '{}'. Available skins: {:?}",
                name_trimmed, available_names
            );
        }
    };

    let models_dir = root.join("Characters").join("Elaina");
    let rel_path = match selected_path.strip_prefix(&models_dir) {
        Ok(p) => p.to_string_lossy().to_string(),
        Err(_) => return "Error: Failed to resolve relative skin path.".to_string(),
    };

    if let Err(e) = crate::infra::loader::config::update_skin_in_settings(&rel_path) {
        return format!("Error writing skin to config: {}", e);
    }

    event_bus.emit(crate::interface::event_types::AppEvent::Ui(
        crate::interface::event_types::UiEvent::SkinChanged { path: rel_path },
    ));

    format!(
        "Success: Elaina's clothing/skin successfully updated to '{}'. Reloading...",
        selected_path
            .file_stem()
            .unwrap_or_default()
            .to_string_lossy()
    )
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

pub(crate) fn change_avatar_skin_for_capability(
    skin_name: &str,
    event_bus: &crate::interface::bus::EventBus,
) -> String {
    change_avatar_skin(skin_name, event_bus)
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
