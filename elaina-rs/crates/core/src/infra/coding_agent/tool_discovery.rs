use std::path::{Path, PathBuf};

/// Locate a command in a Windows-friendly way.
///
/// `where.exe` sees executable shims such as `.exe` and `.cmd`; PowerShell can
/// also see npm `.ps1` shims. Prefer executable shims first because Rust's
/// `Command::new()` can spawn them directly.
pub fn find_command(name: &str) -> Option<PathBuf> {
    let mut candidates = Vec::new();

    #[cfg(target_os = "windows")]
    {
        if let Ok(output) = std::process::Command::new("where.exe").arg(name).output() {
            candidates.extend(paths_from_stdout(&output.stdout));
        }
        if candidates.is_empty() {
            candidates.extend(find_with_powershell(name));
        }
    }

    #[cfg(not(target_os = "windows"))]
    {
        if let Ok(output) = std::process::Command::new("which").arg(name).output() {
            candidates.extend(paths_from_stdout(&output.stdout));
        }
    }

    preferred_command_path(candidates)
}

/// Convert a discovered command path into a spawnable program + prefix args.
///
/// PowerShell `.ps1` shims cannot be spawned directly by `Command::new()` on
/// Windows, so route them through PowerShell explicitly.
pub fn command_invocation(path: &Path) -> (String, Vec<String>) {
    #[cfg(target_os = "windows")]
    {
        if path
            .extension()
            .and_then(|ext| ext.to_str())
            .is_some_and(|ext| ext.eq_ignore_ascii_case("ps1"))
        {
            return (
                "powershell.exe".into(),
                vec![
                    "-NoProfile".into(),
                    "-ExecutionPolicy".into(),
                    "Bypass".into(),
                    "-File".into(),
                    path.to_string_lossy().to_string(),
                ],
            );
        }
    }

    (path.to_string_lossy().to_string(), Vec::new())
}

fn paths_from_stdout(stdout: &[u8]) -> Vec<PathBuf> {
    String::from_utf8_lossy(stdout)
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .map(PathBuf::from)
        .collect()
}

#[cfg(target_os = "windows")]
fn find_with_powershell(name: &str) -> Vec<PathBuf> {
    let script = format!(
        "Get-Command {} -ErrorAction SilentlyContinue | Select-Object -ExpandProperty Source",
        name
    );
    std::process::Command::new("powershell.exe")
        .args(["-NoProfile", "-Command", &script])
        .output()
        .map(|output| paths_from_stdout(&output.stdout))
        .unwrap_or_default()
}

fn preferred_command_path(candidates: Vec<PathBuf>) -> Option<PathBuf> {
    let executable = candidates
        .iter()
        .find(|path| has_any_extension(path, &["exe", "cmd", "bat"]));
    if let Some(path) = executable {
        return Some(path.clone());
    }

    let no_extension = candidates.iter().find(|path| path.extension().is_none());
    if let Some(path) = no_extension {
        return Some(path.clone());
    }

    let powershell = candidates
        .iter()
        .find(|path| has_any_extension(path, &["ps1"]));
    if let Some(path) = powershell {
        return Some(path.clone());
    }

    candidates.into_iter().next()
}

fn has_any_extension(path: &Path, extensions: &[&str]) -> bool {
    path.extension()
        .and_then(|ext| ext.to_str())
        .is_some_and(|ext| {
            extensions
                .iter()
                .any(|wanted| ext.eq_ignore_ascii_case(wanted))
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preferred_command_path_chooses_spawnable_shim_before_ps1() {
        let base = PathBuf::from("C:/Tools");
        let chosen = preferred_command_path(vec![
            base.join("claude.ps1"),
            base.join("claude.cmd"),
            base.join("claude.exe"),
        ])
        .unwrap();

        assert_eq!(chosen, base.join("claude.cmd"));
    }

    #[test]
    fn powershell_shim_uses_powershell_invocation() {
        let (program, args) = command_invocation(Path::new("C:/Tools/claude.ps1"));
        #[cfg(target_os = "windows")]
        {
            assert_eq!(program, "powershell.exe");
            assert!(args.contains(&"-File".to_string()));
        }
        #[cfg(not(target_os = "windows"))]
        {
            assert_eq!(program, "C:/Tools/claude.ps1");
            assert!(args.is_empty());
        }
    }
}
