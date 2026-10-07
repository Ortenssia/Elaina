use std::path::{Path, PathBuf};

/// Locate an executable on `PATH` in a Windows-friendly way.
///
/// `where.exe` sees executable shims such as `.exe` and `.cmd`; PowerShell can
/// also see npm `.ps1` shims. Prefer executable shims first because Rust's
/// `Command::new()` can spawn them directly.
pub fn find_command(name: &str) -> Option<PathBuf> {
    find_command_in(name, &std::env::var_os("PATH")?)
}

/// `find_command`, searching `path_var` instead of the process `PATH`.
pub fn find_command_in(name: &str, path_var: &std::ffi::OsStr) -> Option<PathBuf> {
    let paths = std::env::split_paths(path_var);
    let mut candidates = Vec::new();

    #[cfg(target_os = "windows")]
    {
        let pathext_var = std::env::var_os("PATHEXT")
            .unwrap_or_else(|| std::ffi::OsString::from(".EXE;.CMD;.BAT;.PS1"));
        let extensions: Vec<String> = pathext_var
            .to_string_lossy()
            .split(';')
            .map(|ext| ext.trim().to_lowercase())
            .filter(|ext| !ext.is_empty())
            .collect();

        let has_ext = name.contains('.');

        for path in paths {
            if has_ext {
                let file_path = path.join(name);
                if file_path.is_file() {
                    candidates.push(file_path);
                }
            } else {
                for ext in &extensions {
                    let normalized_ext = if ext.starts_with('.') { &ext[1..] } else { ext };
                    let file_path = path.join(format!("{}.{}", name, normalized_ext));
                    if file_path.is_file() {
                        candidates.push(file_path);
                    }
                }
            }
        }
    }

    #[cfg(not(target_os = "windows"))]
    {
        for path in paths {
            let file_path = path.join(name);
            #[cfg(unix)]
            {
                use std::os::unix::fs::MetadataExt;
                if file_path.is_file() {
                    if let Ok(metadata) = file_path.metadata() {
                        if metadata.mode() & 0o111 != 0 {
                            candidates.push(file_path);
                        }
                    }
                }
            }
            #[cfg(not(unix))]
            {
                if file_path.is_file() {
                    candidates.push(file_path);
                }
            }
        }
    }

    preferred_command_path(candidates)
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
    fn executable_shims_win_over_bare_names_and_powershell_scripts() {
        let pick = |names: &[&str]| {
            preferred_command_path(names.iter().map(PathBuf::from).collect())
                .map(|path| path.to_string_lossy().into_owned())
        };
        assert_eq!(
            pick(&["bin/tool.ps1", "bin/tool", "bin/tool.cmd"]).as_deref(),
            Some("bin/tool.cmd")
        );
        assert_eq!(
            pick(&["bin/tool.ps1", "bin/tool"]).as_deref(),
            Some("bin/tool")
        );
        assert_eq!(pick(&["bin/tool.ps1"]).as_deref(), Some("bin/tool.ps1"));
        assert_eq!(pick(&[]), None);
    }
}
