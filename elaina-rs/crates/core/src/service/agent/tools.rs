use serde_json::{json, Value};

// ═══════════════════════════════════════════════════════════════════════════
// COMPATIBILITY SHIMS — Scheduled for removal in Phase 6 cleanup.
//
// These functions are the pre-governance agent tool surface. They have been
// superseded by:
//   - capabilities.rs      → Capability trait implementations for all 15 tools
//   - tool_adapter.rs      → descriptor_to_openai_tool() + dispatch_capability()
//   - DialogueService       → with_capability_governance() integration
//
// Removal conditions:
//   1. tool_adapter.rs end-to-end path verified in production for ≥1 release
//   2. All 15 capability wrappers confirmed registered and dispatchable
//   3. Agent profile gating validated through UI toggle → tool list path
//
// After removal, the canonical path is:
//   AgentProfile.allowed_capabilities
//     → build_agent_tools(registry, profile)
//       → descriptor_to_openai_tool()
//         → LLM receives tools
//           → tool_call → dispatch_capability(registry, id, args)
//             → registry.get_capability(id)?.execute(input)
// ═══════════════════════════════════════════════════════════════════════════

/// [COMPATIBILITY SHIM] Return the hard-coded tool schema definitions.
///
/// **Deprecated.** New code should use
/// `crate::service::agent::tool_adapter::build_agent_tools()` which derives
/// tool schemas from registered capabilities filtered by agent profile.
///
/// This function remains as a fallback for:
/// - DialogueService without capability governance (no registry attached)
/// - External callers that haven't migrated to the adapter
pub fn get_agent_tools() -> Vec<Value> {
    vec![
        json!({
            "type": "function",
            "function": {
                "name": "web_search",
                "description": "Searches the web using the configured search backend to get current information.",
                "parameters": {
                    "type": "object",
                    "properties": {
                        "query": {"type": "string", "description": "The search query string."}
                    },
                    "required": ["query"],
                    "additionalProperties": false,
                }
            }
        }),
        json!({
            "type": "function",
            "function": {
                "name": "read_web_page",
                "description": "Reads a public http/https web page through Elaina's lightweight page reader. It does not execute JavaScript; use open_elaina_browser when a page needs visual inspection.",
                "parameters": {
                    "type": "object",
                    "properties": {
                        "url": {"type": "string", "description": "The http or https URL to read."}
                    },
                    "required": ["url"],
                    "additionalProperties": false,
                }
            }
        }),
        json!({
            "type": "function",
            "function": {
                "name": "open_elaina_browser",
                "description": "Opens a public http/https URL in Elaina's dedicated browser window (观测镜) using an isolated browser profile.",
                "parameters": {
                    "type": "object",
                    "properties": {
                        "url": {"type": "string", "description": "The http or https URL to open."},
                        "title": {"type": "string", "description": "Optional browser window title."}
                    },
                    "required": ["url"],
                    "additionalProperties": false,
                }
            }
        }),
        json!({
            "type": "function",
            "function": {
                "name": "extract_web_links",
                "description": "Extracts public http/https links from a page without executing JavaScript.",
                "parameters": {
                    "type": "object",
                    "properties": {
                        "url": {"type": "string", "description": "The http or https URL to inspect."}
                    },
                    "required": ["url"],
                    "additionalProperties": false,
                }
            }
        }),
        json!({
            "type": "function",
            "function": {
                "name": "clip_web_page_to_world",
                "description": "Reads a public http/https page and saves the extracted text as a web_clip under Characters/Elaina/World/Artifacts. This creates a World artifact, not Memora memory.",
                "parameters": {
                    "type": "object",
                    "properties": {
                        "url": {"type": "string", "description": "The http or https URL to capture."},
                        "note": {"type": "string", "description": "Optional note explaining why Elaina captured this page."}
                    },
                    "required": ["url"],
                    "additionalProperties": false,
                }
            }
        }),
        json!({
            "type": "function",
            "function": {
                "name": "close_elaina_browser",
                "description": "Closes Elaina's dedicated browser window if it is open.",
                "parameters": {
                    "type": "object",
                    "properties": {},
                    "additionalProperties": false,
                }
            }
        }),
        json!({
            "type": "function",
            "function": {
                "name": "clear_browser_page_cache",
                "description": "Clears Elaina's lightweight web page text cache under Characters/Elaina/World/Browser/page_cache.",
                "parameters": {
                    "type": "object",
                    "properties": {},
                    "additionalProperties": false,
                }
            }
        }),
        json!({
            "type": "function",
            "function": {
                "name": "read_file",
                "description": "Reads an approved project text file.",
                "parameters": {
                    "type": "object",
                    "properties": {
                        "filepath": {
                            "type": "string",
                            "description": "Path under an approved project source/config/docs/test area."
                        }
                    },
                    "required": ["filepath"],
                    "additionalProperties": false,
                }
            }
        }),
        json!({
            "type": "function",
            "function": {
                "name": "set_system_volume",
                "description": "Sets the Windows system speaker volume percentage (0 to 100).",
                "parameters": {
                    "type": "object",
                    "properties": {
                        "volume_percent": {
                            "type": "integer",
                            "description": "Volume percentage from 0 (mute) to 100 (maximum)."
                        }
                    },
                    "required": ["volume_percent"],
                    "additionalProperties": false,
                }
            }
        }),
        json!({
            "type": "function",
            "function": {
                "name": "change_avatar_skin",
                "description": "Changes Elaina's desktop avatar clothing or visual skin dynamically based on user requests.",
                "parameters": {
                    "type": "object",
                    "properties": {
                        "skin_name": {
                            "type": "string",
                            "description": "Name or keyword of the target clothing/skin (e.g. '学院', '私服')."
                        }
                    },
                    "required": ["skin_name"],
                    "additionalProperties": false,
                }
            }
        }),
        json!({
            "type": "function",
            "function": {
                "name": "manage_todos",
                "description": "Manages Elaina's local markdown TODO checklist file under Characters/Elaina/World/TODO.md.",
                "parameters": {
                    "type": "object",
                    "properties": {
                        "action": {
                            "type": "string",
                            "description": "The TODO action: 'list', 'add', 'update' (toggles task checkbox), 'remove', 'clear'."
                        },
                        "task_text": {
                            "type": "string",
                            "description": "Optional task text description, required for the 'add' action."
                        },
                        "task_index": {
                            "type": "integer",
                            "description": "Optional 0-indexed task index, required for the 'update' and 'remove' actions."
                        }
                    },
                    "required": ["action"],
                    "additionalProperties": false,
                }
            }
        }),
        json!({
            "type": "function",
            "function": {
                "name": "write_world_artifact",
                "description": "Writes an Elaina-created action artifact under Characters/Elaina/World/Artifacts. Use this for web clips, self-written notes, drawing records, observations, and drafts; do not use it for Memora memory.",
                "parameters": {
                    "type": "object",
                    "properties": {
                        "kind": {
                            "type": "string",
                            "description": "Artifact kind: note, web_clip, drawing, observation, or draft."
                        },
                        "title": {
                            "type": "string",
                            "description": "Human-readable artifact title."
                        },
                        "content": {
                            "type": "string",
                            "description": "Markdown-safe artifact body."
                        },
                        "source_url": {
                            "type": "string",
                            "description": "Optional http/https source URL for web-derived artifacts."
                        }
                    },
                    "required": ["kind", "title", "content"],
                    "additionalProperties": false,
                }
            }
        }),
        json!({
            "type": "function",
            "function": {
                "name": "list_world_artifacts",
                "description": "Lists Elaina-created action artifacts under Characters/Elaina/World/Artifacts without reading Memora memory.",
                "parameters": {
                    "type": "object",
                    "properties": {
                        "kind": {
                            "type": "string",
                            "description": "Optional kind filter: note, web_clip, drawing, observation, or draft."
                        },
                        "limit": {
                            "type": "integer",
                            "description": "Maximum number of artifacts to return, clamped from 1 to 100."
                        }
                    },
                    "additionalProperties": false,
                }
            }
        }),
        json!({
            "type": "function",
            "function": {
                "name": "read_world_artifact",
                "description": "Reads one Elaina-created artifact from Characters/Elaina/World/Artifacts by relative artifact path.",
                "parameters": {
                    "type": "object",
                    "properties": {
                        "path": {
                            "type": "string",
                            "description": "Path returned by write_world_artifact or list_world_artifacts, such as Artifacts/note/example.md."
                        }
                    },
                    "required": ["path"],
                    "additionalProperties": false,
                }
            }
        }),
        json!({
            "type": "function",
            "function": {
                "name": "search_world_artifacts",
                "description": "Searches Elaina-created World artifacts by keyword under Characters/Elaina/World/Artifacts without reading Memora memory.",
                "parameters": {
                    "type": "object",
                    "properties": {
                        "query": {
                            "type": "string",
                            "description": "One or more search terms. All terms must be present in the artifact."
                        },
                        "kind": {
                            "type": "string",
                            "description": "Optional kind filter: note, web_clip, drawing, observation, or draft."
                        },
                        "limit": {
                            "type": "integer",
                            "description": "Maximum number of matches to return, clamped from 1 to 100."
                        }
                    },
                    "required": ["query"],
                    "additionalProperties": false,
                }
            }
        }),
    ]
}

/// [COMPATIBILITY SHIM] Execute a tool by name with hard-coded dispatch.
///
/// **Deprecated.** New code should use
/// `crate::service::agent::tool_adapter::dispatch_capability()` which routes
/// through the ObjectRegistry and preserves audit metadata.
///
/// This function remains as a fallback for callers without a registry reference.
pub async fn execute_tool(
    name: &str,
    args_json: &str,
    event_bus: &crate::interface::bus::EventBus,
) -> String {
    let args: Value = match serde_json::from_str(args_json) {
        Ok(v) => v,
        Err(e) => return format!("Error parsing arguments: {}", e),
    };

    match name {
        "web_search" => {
            let query = args.get("query").and_then(|q| q.as_str()).unwrap_or("");
            web_search(query).await
        }
        "read_web_page" => {
            let url = args.get("url").and_then(|u| u.as_str()).unwrap_or("");
            read_web_page(url).await
        }
        "open_elaina_browser" => {
            let url = args.get("url").and_then(|u| u.as_str()).unwrap_or("");
            let title = args
                .get("title")
                .and_then(|t| t.as_str())
                .filter(|title| !title.trim().is_empty())
                .unwrap_or("Elaina 观测镜");
            open_elaina_browser(url, title, event_bus)
        }
        "extract_web_links" => {
            let url = args.get("url").and_then(|u| u.as_str()).unwrap_or("");
            extract_web_links(url).await
        }
        "clip_web_page_to_world" => {
            let url = args.get("url").and_then(|u| u.as_str()).unwrap_or("");
            let note = args.get("note").and_then(|value| value.as_str());
            clip_web_page_to_world(url, note).await
        }
        "close_elaina_browser" => close_elaina_browser(event_bus),
        "clear_browser_page_cache" => match clear_browser_page_cache() {
            Ok((path, removed)) => format!(
                "Cleared Elaina browser page cache: removed {} files from {}",
                removed,
                path.display()
            ),
            Err(error) => format!("Error clearing browser page cache: {}", error),
        },
        "read_file" => {
            let filepath = args.get("filepath").and_then(|f| f.as_str()).unwrap_or("");
            read_file(filepath)
        }
        "set_system_volume" => {
            let volume_percent = args
                .get("volume_percent")
                .and_then(|v| v.as_i64())
                .unwrap_or(50) as i32;
            set_system_volume(volume_percent)
        }
        "change_avatar_skin" => {
            let skin_name = args.get("skin_name").and_then(|s| s.as_str()).unwrap_or("");
            change_avatar_skin(skin_name, event_bus)
        }
        "manage_todos" => {
            let action = args.get("action").and_then(|a| a.as_str()).unwrap_or("");
            let task_text = args.get("task_text").and_then(|t| t.as_str()).unwrap_or("");
            let task_index = args
                .get("task_index")
                .and_then(|i| i.as_i64())
                .unwrap_or(-1) as i32;
            manage_todos(action, task_text, task_index)
        }
        "write_world_artifact" => {
            let kind = args
                .get("kind")
                .and_then(|value| value.as_str())
                .unwrap_or("");
            let title = args
                .get("title")
                .and_then(|value| value.as_str())
                .unwrap_or("");
            let content = args
                .get("content")
                .and_then(|value| value.as_str())
                .unwrap_or("");
            let source_url = args.get("source_url").and_then(|value| value.as_str());
            super::world_artifacts::write_world_artifact(kind, title, content, source_url)
        }
        "list_world_artifacts" => {
            let kind = args.get("kind").and_then(|value| value.as_str());
            let limit = args
                .get("limit")
                .and_then(|value| value.as_u64())
                .unwrap_or(20) as usize;
            super::world_artifacts::list_world_artifacts(kind, limit)
        }
        "read_world_artifact" => {
            let path = args
                .get("path")
                .and_then(|value| value.as_str())
                .unwrap_or("");
            super::world_artifacts::read_world_artifact(path)
        }
        "search_world_artifacts" => {
            let query = args
                .get("query")
                .and_then(|value| value.as_str())
                .unwrap_or("");
            let kind = args.get("kind").and_then(|value| value.as_str());
            let limit = args
                .get("limit")
                .and_then(|value| value.as_u64())
                .unwrap_or(20) as usize;
            super::world_artifacts::search_world_artifacts(query, kind, limit)
        }
        _ => format!("Unknown tool: {}", name),
    }
}

pub use super::web_search::{
    clear_browser_page_cache, clip_web_page_to_world, extract_web_links, read_web_page,
    validate_browser_url, web_search,
};

fn open_elaina_browser(url: &str, title: &str, event_bus: &crate::interface::bus::EventBus) -> String {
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
        format!(
            "Error: volume control is only supported on Windows. Target volume: {}%",
            val
        )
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
