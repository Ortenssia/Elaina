use std::path::{Path, PathBuf};
use std::sync::{OnceLock, RwLock};

/// Resolved runtime root directories separating writable user state (`data_root`)
/// from read-only bundled defaults/assets (`resource_root`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RuntimePaths {
    pub data_root: PathBuf,
    pub resource_root: PathBuf,
}

static CONFIGURED_PATHS: OnceLock<RwLock<Option<RuntimePaths>>> = OnceLock::new();

fn configured_paths_slot() -> &'static RwLock<Option<RuntimePaths>> {
    CONFIGURED_PATHS.get_or_init(|| RwLock::new(None))
}
fn is_workspace_root(dir: &Path) -> bool {
    dir.join("elaina-rs").join("Cargo.toml").is_file()
        && dir.join("Config").is_dir()
        && dir
            .join("Characters")
            .join("Elaina")
            .join(crate::infra::loader::character::CHARACTER_ENTRY_RELATIVE_PATH)
            .is_file()
}

fn find_workspace_root(start: &Path) -> Option<PathBuf> {
    for ancestor in start.ancestors() {
        if is_workspace_root(ancestor) {
            return Some(ancestor.to_path_buf());
        }
    }
    None
}

fn has_portable_marker(dir: &Path) -> bool {
    dir.join("portable").exists() || dir.join("portable.flag").exists()
}

/// Pure, deterministic path resolution shared by desktop dev, portable ZIP,
/// installed Windows/Linux/macOS bundles, and future mobile builds.
///
/// Precedence:
/// 1. Explicit `ELAINA_ROOT` environment variable (both roots).
/// 2. Portable marker (`portable` / `portable.flag`) beside the executable.
/// 3. Source/dev workspace discovered upward from `cwd` or `exe_dir`.
/// 4. Installed app mode: writable `app_data_dir` + read-only `resource_dir`.
/// 5. Fallback to `cwd`.
pub fn resolve_runtime_paths(
    cwd: &Path,
    exe_dir: Option<&Path>,
    env_override: Option<PathBuf>,
    app_data_dir: Option<PathBuf>,
    resource_dir: Option<PathBuf>,
) -> RuntimePaths {
    if let Some(root) = env_override.filter(|r| !r.as_os_str().is_empty()) {
        return RuntimePaths {
            data_root: root.clone(),
            resource_root: root,
        };
    }

    if let Some(exe) = exe_dir.filter(|d| has_portable_marker(d)) {
        let res = resource_dir
            .filter(|r| !r.as_os_str().is_empty() && r.exists())
            .unwrap_or_else(|| exe.to_path_buf());
        return RuntimePaths {
            data_root: exe.to_path_buf(),
            resource_root: res,
        };
    }

    if let Some(ws) = find_workspace_root(cwd)
        .or_else(|| exe_dir.and_then(find_workspace_root))
    {
        return RuntimePaths {
            data_root: ws.clone(),
            resource_root: ws,
        };
    }

    if let Some(data_dir) = app_data_dir.filter(|d| !d.as_os_str().is_empty()) {
        let res = resource_dir
            .filter(|r| !r.as_os_str().is_empty())
            .or_else(|| exe_dir.map(Path::to_path_buf))
            .unwrap_or_else(|| data_dir.clone());
        return RuntimePaths {
            data_root: data_dir,
            resource_root: res,
        };
    }

    let fallback = cwd.to_path_buf();
    RuntimePaths {
        data_root: fallback.clone(),
        resource_root: resource_dir
            .filter(|r| !r.as_os_str().is_empty())
            .unwrap_or(fallback),
    }
}

/// Configure runtime paths from the host shell (e.g. Tauri `app.path().app_data_dir()`
/// and `app.path().resource_dir()`) prior to calling `bootstrap()`.
pub fn configure_runtime_paths(
    app_data_dir: Option<PathBuf>,
    resource_dir: Option<PathBuf>,
) -> RuntimePaths {
    let cwd = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
    let exe_dir = std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(Path::to_path_buf));
    let env_override = std::env::var_os("ELAINA_ROOT")
        .filter(|value| !value.is_empty())
        .map(PathBuf::from);
    let resolved = resolve_runtime_paths(
        &cwd,
        exe_dir.as_deref(),
        env_override,
        app_data_dir,
        resource_dir,
    );
    if let Ok(mut guard) = configured_paths_slot().write() {
        *guard = Some(resolved.clone());
    }
    resolved
}

fn current_runtime_paths() -> RuntimePaths {
    // Always honor live ELAINA_ROOT overrides (important for tests and CLI tooling).
    if let Some(override_root) = std::env::var_os("ELAINA_ROOT")
        .filter(|value| !value.is_empty())
        .map(PathBuf::from)
    {
        return RuntimePaths {
            data_root: override_root.clone(),
            resource_root: override_root,
        };
    }
    if let Ok(guard) = configured_paths_slot().read() {
        if let Some(ref paths) = *guard {
            return paths.clone();
        }
    }
    let cwd = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
    let exe_dir = std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(Path::to_path_buf));
    resolve_runtime_paths(&cwd, exe_dir.as_deref(), None, None, None)
}

/// Writable application root (workspace root in dev, portable exe dir, or OS app-data dir).
pub fn get_project_root() -> PathBuf {
    current_runtime_paths().data_root
}

/// Read-only bundled resource root (same as `get_project_root()` in dev mode).
pub fn get_resource_root() -> PathBuf {
    current_runtime_paths().resource_root
}

pub fn get_config_dir() -> PathBuf {
    get_project_root().join("Config")
}

pub fn get_characters_dir() -> PathBuf {
    get_project_root().join("Characters")
}

/// Artifact store for files Elaina creates through actions, not Memora memory.
pub fn get_elaina_world_dir() -> PathBuf {
    get_characters_dir().join("Elaina").join("World")
}

/// Recursively copy missing files from `src` into `dst` without overwriting user edits.
fn copy_missing_tree(src: &Path, dst: &Path) -> std::io::Result<usize> {
    if !src.exists() {
        return Ok(0);
    }
    if src.is_file() {
        if dst.exists() {
            return Ok(0);
        }
        if let Some(parent) = dst.parent() {
            std::fs::create_dir_all(parent)?;
        }
        std::fs::copy(src, dst)?;
        return Ok(1);
    }
    std::fs::create_dir_all(dst)?;
    let mut copied = 0usize;
    for entry in std::fs::read_dir(src)? {
        let entry = entry?;
        let child_src = entry.path();
        let child_dst = dst.join(entry.file_name());
        copied += copy_missing_tree(&child_src, &child_dst)?;
    }
    Ok(copied)
}

/// Ensure writable directory scaffolding exists under `data_root` and seed any
/// missing read-only default assets (prompts, persona, canon lore, wardrobe,
/// starter skins) from `resource_root` without ever overwriting existing user files.
pub fn seed_writable_defaults_between(
    resource_root: &Path,
    data_root: &Path,
) -> std::io::Result<usize> {
    for rel in [
        "Config",
        "Config/prompts",
        "Data",
        "Data/Runtime",
        "Data/Theater",
        "Characters/Elaina/Persona",
        "Characters/Elaina/World/Canon",
        "Characters/Elaina/Avatars",
        "Characters/Elaina/Voice",
        "Voice/Engines",
    ] {
        std::fs::create_dir_all(data_root.join(rel))?;
    }

    if resource_root == data_root || !resource_root.exists() {
        return Ok(0);
    }

    let mut copied = 0usize;
    for rel in [
        "Config/prompts/dialogue.yaml",
        "Config/fast_replies.yaml",
        "Characters/Elaina/Persona",
        "Characters/Elaina/World/Canon",
        "Characters/Elaina/Avatars",
        "Characters/Elaina/Voice",
        "Characters/Elaina/Settei",
    ] {
        copied += copy_missing_tree(&resource_root.join(rel), &data_root.join(rel))?;
    }
    Ok(copied)
}

/// Seed defaults for the active runtime paths.
pub fn seed_writable_defaults_from_resources() -> std::io::Result<usize> {
    let paths = current_runtime_paths();
    seed_writable_defaults_between(&paths.resource_root, &paths.data_root)
}

/// Full-bootstrap smoke tools can touch live scheduler, database, or LifeState
/// files. Require an explicit opt-in so ordinary smoke runs remain non-live.
pub fn require_live_state_smoke_opt_in(smoke_name: &str) -> crate::Result<()> {
    let allowed = std::env::var("ELAINA_ALLOW_LIVE_STATE_SMOKE")
        .map(|value| value == "1")
        .unwrap_or(false);
    if allowed {
        return Ok(());
    }
    Err(crate::AppError::Other(format!(
        "{smoke_name} uses the live project root; set ELAINA_ALLOW_LIVE_STATE_SMOKE=1 to run it deliberately"
    )))
}

pub fn list_available_skins() -> Vec<(String, String)> {
    list_available_skins_for_character("Elaina")
}

pub fn list_available_skins_for_character(character_id: &str) -> Vec<(String, String)> {
    let trimmed = character_id.trim();
    let folder = if trimmed.is_empty()
        || trimmed == "."
        || trimmed == ".."
        || trimmed.contains('/')
        || trimmed.contains('\\')
        || trimmed.contains(':')
    {
        "Elaina"
    } else {
        trimmed
    };
    let avatars = get_characters_dir().join(folder).join("Avatars");
    list_available_skins_in(&avatars)
}

fn list_available_skins_in(avatars: &Path) -> Vec<(String, String)> {
    let mut found: Vec<(i32, String, String, String)> = Vec::new();
    if avatars.is_dir() {
        if let Ok(entries) = std::fs::read_dir(avatars) {
            for entry in entries.flatten() {
                let path = entry.path();
                if !path.is_dir() {
                    continue;
                }
                let manifest_path = path.join("manifest.json");
                if !manifest_path.is_file() {
                    continue;
                }
                let Ok(raw) = std::fs::read_to_string(&manifest_path) else {
                    continue;
                };
                let Ok(doc) = serde_json::from_str::<serde_json::Value>(&raw) else {
                    continue;
                };
                let id = doc
                    .get("id")
                    .and_then(|v| v.as_str())
                    .filter(|s| !s.is_empty())
                    .map(str::to_string)
                    .or_else(|| path.file_name().map(|n| n.to_string_lossy().to_string()))
                    .unwrap_or_default();
                if id.is_empty() {
                    continue;
                }
                let display_name = doc
                    .get("display_name")
                    .and_then(|v| v.as_str())
                    .filter(|s| !s.is_empty())
                    .unwrap_or(&id)
                    .to_string();
                let order = doc.get("order").and_then(|v| v.as_i64()).unwrap_or(999) as i32;
                found.push((order, id.clone(), display_name, format!("Avatars/{id}")));
            }
        }
    }
    found.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.cmp(&b.1)));
    found
        .into_iter()
        .map(|(_, _, display_name, path)| (display_name, path))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(label: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "elaina-paths-test-{label}-{}-{}",
            std::process::id(),
            chrono::Utc::now().timestamp_nanos_opt().unwrap_or(0)
        ));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn installed_mode_decouples_resource_dir_from_writable_app_data_and_seeds_once() {
        let base = temp_dir("installed");
        let prog_files = base.join("program_files");
        let res_dir = prog_files.join("resources");
        let app_data = base.join("app_data");
        std::fs::create_dir_all(res_dir.join("Config/prompts")).unwrap();
        std::fs::create_dir_all(res_dir.join("Characters/Elaina/Persona")).unwrap();
        std::fs::write(res_dir.join("Config/prompts/dialogue.yaml"), "default: true\n").unwrap();
        std::fs::write(
            res_dir.join("Characters/Elaina/Persona/elaina.yaml"),
            "name: Elaina\n",
        )
        .unwrap();

        let resolved = resolve_runtime_paths(
            &prog_files,
            Some(&prog_files),
            None,
            Some(app_data.clone()),
            Some(res_dir.clone()),
        );
        assert_eq!(resolved.data_root, app_data);
        assert_eq!(resolved.resource_root, res_dir);

        let copied = seed_writable_defaults_between(&resolved.resource_root, &resolved.data_root)
            .unwrap();
        assert_eq!(copied, 2);
        assert!(app_data.join("Config/prompts/dialogue.yaml").is_file());
        assert!(app_data.join("Characters/Elaina/Persona/elaina.yaml").is_file());

        // User edits in writable app_data must never be overwritten on subsequent launches.
        std::fs::write(
            app_data.join("Config/prompts/dialogue.yaml"),
            "custom: true\n",
        )
        .unwrap();
        let copied_again =
            seed_writable_defaults_between(&resolved.resource_root, &resolved.data_root).unwrap();
        assert_eq!(copied_again, 0);
        assert_eq!(
            std::fs::read_to_string(app_data.join("Config/prompts/dialogue.yaml")).unwrap(),
            "custom: true\n"
        );

        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn portable_marker_and_dev_workspace_take_precedence_over_app_data() {
        let base = temp_dir("portable-dev");
        let portable_dir = base.join("portable_app");
        let app_data = base.join("app_data");
        std::fs::create_dir_all(&portable_dir).unwrap();
        std::fs::write(portable_dir.join("portable.flag"), "").unwrap();

        let p = resolve_runtime_paths(
            &base,
            Some(&portable_dir),
            None,
            Some(app_data.clone()),
            None,
        );
        assert_eq!(p.data_root, portable_dir);

        // Installed NSIS bundle directory containing Config/ + Persona/elaina.yaml (but NO
        // elaina-rs/Cargo.toml) MUST still route data_root to app_data, NOT the install dir!
        let nsis_dir = base.join("installed_nsis");
        std::fs::create_dir_all(nsis_dir.join("Config")).unwrap();
        std::fs::create_dir_all(nsis_dir.join("Characters/Elaina/Persona")).unwrap();
        std::fs::write(nsis_dir.join("Characters/Elaina/Persona/elaina.yaml"), "name: Elaina\n")
            .unwrap();
        let installed = resolve_runtime_paths(
            &nsis_dir,
            Some(&nsis_dir),
            None,
            Some(app_data.clone()),
            Some(nsis_dir.clone()),
        );
        assert_eq!(installed.data_root, app_data);
        assert_eq!(installed.resource_root, nsis_dir);

        // Dev workspace with elaina-rs/Cargo.toml + Config/ + Persona/elaina.yaml wins when no portable marker exists.
        let ws = base.join("repo");
        std::fs::create_dir_all(ws.join("elaina-rs")).unwrap();
        std::fs::write(ws.join("elaina-rs/Cargo.toml"), "[workspace]\n").unwrap();
        std::fs::create_dir_all(ws.join("Config")).unwrap();
        std::fs::create_dir_all(ws.join("Characters/Elaina/Persona")).unwrap();
        std::fs::write(ws.join("Characters/Elaina/Persona/elaina.yaml"), "name: Elaina\n")
            .unwrap();
        let sub = ws.join("Startup");
        std::fs::create_dir_all(&sub).unwrap();

        let d = resolve_runtime_paths(&sub, Some(&sub), None, Some(app_data), None);
        assert_eq!(d.data_root, ws);
        assert_eq!(d.resource_root, ws);

        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn list_available_skins_discovers_avatars_ordered_by_manifest_order() {
        let base = temp_dir("skins-avatars");
        let classic = base.join("classic");
        let casual = base.join("casual");
        std::fs::create_dir_all(&classic).unwrap();
        std::fs::create_dir_all(&casual).unwrap();
        std::fs::write(
            classic.join("manifest.json"),
            r#"{"id":"classic","display_name":"经典","order":0}"#,
        )
        .unwrap();
        std::fs::write(
            casual.join("manifest.json"),
            r#"{"id":"casual","display_name":"私服","order":8}"#,
        )
        .unwrap();

        let skins = list_available_skins_in(&base);
        assert_eq!(
            skins,
            vec![
                ("经典".to_string(), "Avatars/classic".to_string()),
                ("私服".to_string(), "Avatars/casual".to_string()),
            ]
        );

        let _ = std::fs::remove_dir_all(&base);
    }
}
