//! Conservative recovery of a project-owned voice listener left behind by a
//! previous application process. Port ownership alone is never sufficient.

use super::service::TtsServiceSpec;
use crate::Result;

#[cfg(target_os = "windows")]
#[derive(serde::Deserialize)]
struct ListenerProcess {
    pid: u32,
    command_line: String,
}

#[cfg(target_os = "windows")]
fn windows_command_args(command_line: &str) -> Vec<String> {
    let mut args = Vec::new();
    let mut current = String::new();
    let mut quoted = false;
    for ch in command_line.chars() {
        match ch {
            '"' => quoted = !quoted,
            c if c.is_whitespace() && !quoted => {
                if !current.is_empty() {
                    args.push(std::mem::take(&mut current));
                }
            }
            c => current.push(c),
        }
    }
    if !current.is_empty() {
        args.push(current);
    }
    args
}

#[cfg(target_os = "windows")]
fn same_windows_argument(actual: &str, expected: &str) -> bool {
    actual
        .replace('/', "\\")
        .eq_ignore_ascii_case(&expected.replace('/', "\\"))
}

#[cfg(target_os = "windows")]
fn verified_service_command_line(
    command_line: &str,
    spec: &TtsServiceSpec,
    project_root: &std::path::Path,
) -> bool {
    let args = windows_command_args(command_line);
    let engine_dir = project_root.join(spec.working_dir_rel);
    let has_pair = |flag: &str, expected: &str| {
        args.windows(2)
            .any(|pair| pair[0] == flag && same_windows_argument(&pair[1], expected))
    };
    if spec.id == "style-bert-vits2-jpextra" {
        let adapter = project_root.join("elaina-rs/scripts/tts_onnx/server.py");
        let onnx_command = args
            .iter()
            .any(|arg| same_windows_argument(arg, &adapter.to_string_lossy()))
            && has_pair("--engine-root", &engine_dir.to_string_lossy())
            && has_pair("--port", &spec.port.to_string());
        let torch_python = engine_dir.join("venv/Scripts/python.exe");
        let torch_command = args
            .first()
            .is_some_and(|arg| same_windows_argument(arg, &torch_python.to_string_lossy()))
            && args.iter().any(|arg| arg.eq_ignore_ascii_case(spec.script));
        return onnx_command || torch_command;
    }
    if spec.id.starts_with("gpt-sovits-v5") {
        let adapter = project_root.join("elaina-rs/scripts/tts_gpt_sovits/server.py");
        let config = spec.args.iter().skip_while(|arg| **arg != "-c").nth(1).copied().unwrap_or("");
        let adapter_command = args
            .iter()
            .any(|arg| same_windows_argument(arg, &adapter.to_string_lossy()))
            && has_pair("--engine-root", &engine_dir.to_string_lossy())
            && has_pair("-p", &spec.port.to_string());
        let original_python = project_root.join(".conda/envs/GPTSoVITS/python.exe");
        let original_command = args
            .first()
            .is_some_and(|arg| same_windows_argument(arg, &original_python.to_string_lossy()))
            && args.iter().any(|arg| arg.eq_ignore_ascii_case("api_v2.py"))
            && has_pair("-c", config)
            && has_pair("-p", &spec.port.to_string());
        return adapter_command || original_command;
    }
    false
}

#[cfg(target_os = "windows")]
fn listening_processes(port: u16) -> Result<Vec<ListenerProcess>> {
    use std::os::windows::process::CommandExt;
    let script = format!(
        "$ErrorActionPreference = 'Stop'; \
         [Console]::OutputEncoding = [Text.UTF8Encoding]::new($false); \
         Get-NetTCPConnection -LocalPort {port} -State Listen | \
         Where-Object {{ $_.LocalAddress -in @('127.0.0.1', '0.0.0.0', '::1', '::') }} | \
         ForEach-Object {{ \
           $ownerProcess = Get-CimInstance Win32_Process -Filter \"ProcessId=$($_.OwningProcess)\"; \
           if ($ownerProcess) {{ \
             @{{ pid = [uint32]$ownerProcess.ProcessId; command_line = [string]$ownerProcess.CommandLine }} | ConvertTo-Json -Compress \
           }} \
         }}"
    );
    let output = std::process::Command::new("powershell.exe")
        .args(["-NoProfile", "-NonInteractive", "-Command", &script])
        .creation_flags(0x08000000)
        .output()?;
    if !output.status.success() {
        return Err(crate::AppError::Other(format!(
            "Could not inspect TTS listener on port {port}: {}",
            String::from_utf8_lossy(&output.stderr)
                .trim()
                .chars()
                .take(400)
                .collect::<String>()
        )));
    }
    String::from_utf8_lossy(&output.stdout)
        .lines()
        .filter(|line| !line.trim().is_empty())
        .map(|line| {
            serde_json::from_str::<ListenerProcess>(line).map_err(|error| {
                crate::AppError::Parse(format!("Invalid TTS listener inspection: {error}"))
            })
        })
        .collect()
}

/// Stop only a listener whose command line proves that it is this project's
/// registered voice service. An unknown listener remains untouched.
#[cfg(target_os = "windows")]
pub fn stop_verified_orphan(spec: &TtsServiceSpec) -> Result<()> {
    use std::os::windows::process::CommandExt;
    let root = crate::infra::loader::paths::get_project_root();
    let find_verified = || -> Result<Option<u32>> {
        Ok(listening_processes(spec.port)?
            .into_iter()
            .find(|process| verified_service_command_line(&process.command_line, spec, &root))
            .map(|process| process.pid))
    };
    let pid = find_verified()?.ok_or_else(|| {
        crate::AppError::Other(format!(
            "Listener on port {} could not be verified as this project's {} service",
            spec.port, spec.id
        ))
    })?;
    if find_verified()? != Some(pid) {
        return Err(crate::AppError::Other(
            "TTS listener changed during ownership verification".into(),
        ));
    }
    let output = std::process::Command::new("taskkill")
        .args(["/F", "/T", "/PID", &pid.to_string()])
        .creation_flags(0x08000000)
        .output()?;
    if !output.status.success() && super::service::is_port_online(spec.port) {
        return Err(crate::AppError::Other(format!(
            "Could not stop verified TTS listener {pid}: {}",
            String::from_utf8_lossy(&output.stderr)
                .trim()
                .chars()
                .take(400)
                .collect::<String>()
        )));
    }
    Ok(())
}

#[cfg(not(target_os = "windows"))]
pub fn stop_verified_orphan(spec: &TtsServiceSpec) -> Result<()> {
    Err(crate::AppError::Other(format!(
        "Automatic recovery of unmanaged TTS listener on port {} is unsupported on this platform",
        spec.port
    )))
}

#[cfg(all(test, target_os = "windows"))]
mod tests {
    use super::verified_service_command_line;
    use crate::infra::providers::local_tts::service::TTS_SERVICES;

    #[test]
    fn accepts_only_exact_project_style_bert_adapter() {
        let root = std::path::Path::new("E:/Voice Workspace");
        let spec = &TTS_SERVICES[0];
        let owned = r#""E:\Voice Workspace\.conda\envs\GPTSoVITS\python.exe" -B "E:\Voice Workspace\elaina-rs\scripts\tts_onnx\server.py" --engine-root "E:\Voice Workspace\Voice\Engines\Style-Bert-VITS2" --port 5000"#;
        assert!(verified_service_command_line(owned, spec, root));
        assert!(!verified_service_command_line(
            &owned.replace("--port 5000", "--port 5001"),
            spec,
            root
        ));
        assert!(!verified_service_command_line(
            &owned.replace("tts_onnx\\server.py", "other\\server.py"),
            spec,
            root
        ));
        assert!(!verified_service_command_line(
            &owned.replace("Style-Bert-VITS2", "OtherEngine"),
            spec,
            root
        ));
        let torch = r#""E:\Voice Workspace\Voice\Engines\Style-Bert-VITS2\venv\Scripts\python.exe" server_fastapi.py"#;
        assert!(verified_service_command_line(torch, spec, root));
        assert!(!verified_service_command_line(
            &torch.replace("Style-Bert-VITS2", "OtherEngine"),
            spec,
            root
        ));
    }

    #[test]
    fn recognizes_project_gpt_adapter_and_original_server() {
        let root = std::path::Path::new("E:/Voice Workspace");
        let spec = &TTS_SERVICES[1];
        let adapter = r#""E:\Voice Workspace\.conda\envs\GPTSoVITS\python.exe" -B "E:\Voice Workspace\elaina-rs\scripts\tts_gpt_sovits\server.py" --engine-root "E:\Voice Workspace\Voice\Engines\GPT-SoVITS" -c GPT_SoVITS/configs/tts_infer_v5dev.yaml -p 9880"#;
        let original = r#""E:\Voice Workspace\.conda\envs\GPTSoVITS\python.exe" api_v2.py -c GPT_SoVITS/configs/tts_infer_v5dev.yaml -p 9880"#;
        assert!(verified_service_command_line(adapter, spec, root));
        assert!(verified_service_command_line(original, spec, root));
        assert!(!verified_service_command_line(
            &adapter.replace("-p 9880", "-p 9881"),
            spec,
            root
        ));
        assert!(!verified_service_command_line(
            &original.replace("Voice Workspace", "Other Workspace"),
            spec,
            root
        ));
    }
}
