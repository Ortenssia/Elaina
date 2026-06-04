use std::sync::{Mutex, OnceLock};

static SPAWNED_PIDS: OnceLock<Mutex<Vec<u32>>> = OnceLock::new();

pub fn register_spawned_pid(pid: u32) {
    SPAWNED_PIDS
        .get_or_init(|| Mutex::new(Vec::new()))
        .lock()
        .unwrap()
        .push(pid);
}

pub fn cleanup_spawned_services() {
    if let Some(pids) = SPAWNED_PIDS.get() {
        let pids = pids.lock().unwrap();
        for &pid in pids.iter() {
            #[cfg(target_os = "windows")]
            {
                let _ = std::process::Command::new("taskkill")
                    .arg("/F")
                    .arg("/T")
                    .arg("/PID")
                    .arg(pid.to_string())
                    .output();
            }
            #[cfg(not(target_os = "windows"))]
            {
                let _ = std::process::Command::new("kill")
                    .arg(pid.to_string())
                    .output();
            }
        }
    }
}

#[derive(Debug, Clone)]
pub enum PythonEnv {
    /// Python in a local virtual environment (e.g. "venv" relative to the engine directory)
    LocalVenv { relative_dir: &'static str },
    /// Python in a shared conda environment in the project root's ".conda/envs/<name>"
    SharedConda { env_name: &'static str },
}

#[derive(Debug)]
pub struct TtsServiceSpec {
    pub id: &'static str,
    pub label: &'static str,
    pub port: u16,
    pub working_dir_rel: &'static str, // Relative to project root
    pub env_type: PythonEnv,
    pub script: &'static str,
    pub args: &'static [&'static str],
    pub env_vars: &'static [(&'static str, &'static str)],
    pub python_path_vars: &'static [&'static str], // Relative paths to append to PYTHONPATH
}

pub const TTS_SERVICES: &[TtsServiceSpec] = &[
    TtsServiceSpec {
        id: "style-bert-vits2-jpextra",
        label: "Style-Bert-VITS2-JPEXTRA",
        port: 5000,
        working_dir_rel: "Voice/Engines/Style-Bert-VITS2",
        env_type: PythonEnv::LocalVenv {
            relative_dir: "venv",
        },
        script: "server_fastapi.py",
        args: &[],
        env_vars: &[
            ("HF_ENDPOINT", "https://hf-mirror.com"),
            ("HF_HUB_DISABLE_TELEMETRY", "1"),
            ("HF_HUB_OFFLINE", "1"),
            ("TRANSFORMERS_OFFLINE", "1"),
        ],
        python_path_vars: &[],
    },
    TtsServiceSpec {
        id: "gpt-sovits-v2proplus",
        label: "GPT-SoVITS-V2ProPlus",
        port: 9880,
        working_dir_rel: "Voice/Engines/GPT-SoVITS",
        env_type: PythonEnv::SharedConda {
            env_name: "GPTSoVITS",
        },
        script: "api_v2.py",
        args: &["-p", "9880", "-c", "GPT_SoVITS/configs/tts_infer.yaml"],
        env_vars: &[],
        python_path_vars: &[
            "Voice/Engines/GPT-SoVITS",
            "Voice/Engines/GPT-SoVITS/GPT_SoVITS",
        ],
    },
    TtsServiceSpec {
        id: "gpt-sovits-v4",
        label: "GPT-SoVITS-V4",
        port: 9881,
        working_dir_rel: "Voice/Engines/GPT-SoVITS",
        env_type: PythonEnv::SharedConda {
            env_name: "GPTSoVITS",
        },
        script: "api_v2.py",
        args: &["-p", "9881", "-c", "GPT_SoVITS/configs/tts_infer_v4.yaml"],
        env_vars: &[],
        python_path_vars: &[
            "Voice/Engines/GPT-SoVITS",
            "Voice/Engines/GPT-SoVITS/GPT_SoVITS",
        ],
    },
    TtsServiceSpec {
        id: "cosyvoice3",
        label: "CosyVoice3",
        port: 5001,
        working_dir_rel: "Voice/Engines/CosyVoice",
        env_type: PythonEnv::SharedConda {
            env_name: "CosyVoice3",
        },
        script: "cosyvoice_server.py",
        args: &[],
        env_vars: &[("PYTHONUNBUFFERED", "1")],
        python_path_vars: &[
            "Voice/Engines/CosyVoice",
            "Voice/Engines/CosyVoice/third_party/Matcha-TTS",
        ],
    },
];

pub fn is_port_online(port: u16) -> bool {
    use std::net::{SocketAddr, TcpStream};
    use std::time::Duration;
    let addr = SocketAddr::from(([127, 0, 0, 1], port));
    TcpStream::connect_timeout(&addr, Duration::from_millis(450)).is_ok()
}

fn get_python_executable(
    env: &PythonEnv,
    engine_dir: &std::path::Path,
    project_root: &std::path::Path,
) -> std::path::PathBuf {
    match env {
        PythonEnv::LocalVenv { relative_dir } => {
            #[cfg(target_os = "windows")]
            {
                // Prefer relative_dir + "2" (e.g. venv2) if it exists, to bypass locked venv folders
                let venv2_path = engine_dir.join(format!("{}2/Scripts/python.exe", relative_dir));
                if venv2_path.exists() {
                    return venv2_path;
                }
                engine_dir.join(format!("{}/Scripts/python.exe", relative_dir))
            }
            #[cfg(not(target_os = "windows"))]
            {
                let venv2_path = engine_dir.join(format!("{}2/bin/python", relative_dir));
                if venv2_path.exists() {
                    return venv2_path;
                }
                engine_dir.join(format!("{}/bin/python", relative_dir))
            }
        }
        PythonEnv::SharedConda { env_name } => {
            #[cfg(target_os = "windows")]
            {
                project_root.join(format!(".conda/envs/{}/python.exe", env_name))
            }
            #[cfg(not(target_os = "windows"))]
            {
                project_root.join(format!(".conda/envs/{}/bin/python", env_name))
            }
        }
    }
}

pub fn get_manifest(
    spec: &TtsServiceSpec,
) -> std::result::Result<crate::infra::supervisor::ExternalServiceManifest, String> {
    let project_root = crate::infra::loader::paths::get_project_root();
    let engine_dir = project_root.join(spec.working_dir_rel);
    if !engine_dir.exists() {
        return Err(format!(
            "TTS engine directory not found: {}",
            engine_dir.display()
        ));
    }

    let python_path = get_python_executable(&spec.env_type, &engine_dir, &project_root);
    if !python_path.exists() {
        return Err(format!(
            "Python executable not found at: {}",
            python_path.display()
        ));
    }

    // Assemble PYTHONPATH
    let mut python_paths = Vec::new();
    for rel_path in spec.python_path_vars {
        python_paths.push(project_root.join(rel_path));
    }

    let path_sep = if cfg!(target_os = "windows") {
        ";"
    } else {
        ":"
    };

    let mut current_pythonpath = std::env::var("PYTHONPATH").unwrap_or_default();
    for p in python_paths {
        if !current_pythonpath.is_empty() {
            current_pythonpath = format!("{}{}{}", p.display(), path_sep, current_pythonpath);
        } else {
            current_pythonpath = p.display().to_string();
        }
    }

    let mut env = std::collections::HashMap::new();
    env.insert("PYTHONPATH".to_string(), current_pythonpath);
    for (k, v) in spec.env_vars {
        env.insert(k.to_string(), v.to_string());
    }

    let mut args = vec![spec.script.to_string()];
    for arg in spec.args {
        args.push(arg.to_string());
    }

    Ok(crate::infra::supervisor::ExternalServiceManifest {
        id: spec.id.to_string(),
        kind: "tts".to_string(),
        label: spec.label.to_string(),
        command: python_path.to_string_lossy().to_string(),
        args,
        cwd: engine_dir,
        env,
        health_check_url: Some(format!("http://127.0.0.1:{}", spec.port)),
        expected_port: Some(spec.port),
        restart: crate::infra::supervisor::RestartPolicy::OnFailure,
        log_path: Some(
            project_root
                .join("Data")
                .join("Logs")
                .join("services")
                .join(format!("{}.log", spec.id)),
        ),
    })
}
