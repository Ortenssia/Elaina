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
    pub request_timeout_secs: u64,
    pub port_argument: Option<&'static str>,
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
        request_timeout_secs: 60,
        port_argument: None, // Bundled Torch server reads its port from config.yml.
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
            // The bundled worker starts a detached Python subprocess and is
            // intermittently unable to establish its localhost control socket
            // during supervised cold starts. Style-Bert explicitly supports
            // the in-process path; it keeps the same user dictionary and G2P
            // implementation without the second process lifecycle.
            ("DISABLE_PYOPENJTALK_WORKER", "true"),
        ],
        python_path_vars: &[],
    },
    TtsServiceSpec {
        id: "gpt-sovits-v2proplus",
        label: "GPT-SoVITS-V2ProPlus",
        port: 9880,
        request_timeout_secs: 180,
        port_argument: Some("-p"),
        working_dir_rel: "Voice/Engines/GPT-SoVITS",
        env_type: PythonEnv::SharedConda {
            env_name: "GPTSoVITS",
        },
        script: "api_v2.py",
        args: &["-c", "GPT_SoVITS/configs/tts_infer.yaml"],
        env_vars: &[],
        python_path_vars: &[
            "Voice/Engines/GPT-SoVITS",
            "Voice/Engines/GPT-SoVITS/GPT_SoVITS",
        ],
    },
];

impl TtsServiceSpec {
    pub fn base_url(&self) -> String {
        format!("http://127.0.0.1:{}", self.port)
    }

    pub fn connection(&self) -> crate::Result<super::connection::TtsConnection> {
        super::connection::TtsConnection::new(
            &self.base_url(),
            std::time::Duration::from_secs(self.request_timeout_secs),
        )
    }
}

pub fn service_spec(provider: &str) -> crate::Result<&'static TtsServiceSpec> {
    let id = super::identity::normalize_tts_provider(provider)?;
    TTS_SERVICES
        .iter()
        .find(|spec| spec.id == id)
        .ok_or_else(|| crate::AppError::Config(format!("Unknown TTS service: {provider}")))
}

pub fn is_port_online(port: u16) -> bool {
    use std::net::{SocketAddr, TcpStream};
    use std::time::Duration;
    let addr = SocketAddr::from(([127, 0, 0, 1], port));
    TcpStream::connect_timeout(&addr, Duration::from_millis(450)).is_ok()
}

pub fn get_python_executable(
    env: &PythonEnv,
    engine_dir: &std::path::Path,
    project_root: &std::path::Path,
) -> std::path::PathBuf {
    match env {
        PythonEnv::LocalVenv { relative_dir } => {
            #[cfg(target_os = "windows")]
            {
                engine_dir.join(format!("{}/Scripts/python.exe", relative_dir))
            }
            #[cfg(not(target_os = "windows"))]
            {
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

/// An isolated runtime is opt-in through local validation evidence. An
/// environment override provides rollback without touching model/config files.
pub(super) fn style_bert_onnx_command(
    project_root: &std::path::Path,
    engine_dir: &std::path::Path,
    mode: &str,
) -> std::result::Result<Option<(std::path::PathBuf, Vec<String>)>, String> {
    if mode == "torch" {
        return Ok(None);
    }
    if !matches!(mode, "auto" | "onnx") {
        return Err("ELAINA_STYLE_BERT_RUNTIME must be auto, onnx, or torch".into());
    }
    let runtime_dir = engine_dir.join("onnx-runtime");
    let validated = std::fs::read(runtime_dir.join("validated.json"))
        .ok()
        .and_then(|bytes| serde_json::from_slice::<serde_json::Value>(&bytes).ok())
        .is_some_and(|record| {
            let model_ready = record
                .get("validated_model")
                .and_then(|v| v.as_str())
                .is_some_and(|identity| {
                    let parts: Vec<_> = identity.split('/').collect();
                    parts.len() == 2
                        && parts.iter().all(|part| {
                            !part.is_empty()
                                && !matches!(*part, "." | "..")
                                && !part.contains(['\\', ':'])
                        })
                        && runtime_dir
                            .join(format!("models/{identity}.onnx"))
                            .is_file()
                        && runtime_dir
                            .join(format!("models/{identity}.onnx.data"))
                            .is_file()
                });
            model_ready
                && record.get("schema").and_then(|v| v.as_u64()) == Some(1)
                && record.get("runtime").and_then(|v| v.as_str()) == Some("onnx-cuda")
                && record.get("peak_ram_verified").and_then(|v| v.as_bool()) == Some(true)
        });
    let rp_enabled = std::fs::read(runtime_dir.join("rp-deployment.json"))
        .ok()
        .and_then(|bytes| serde_json::from_slice::<serde_json::Value>(&bytes).ok())
        .is_some_and(|record| {
            record.get("schema").and_then(|v| v.as_u64()) == Some(1)
                && record.get("enabled").and_then(|v| v.as_bool()) == Some(true)
                && record.get("python_env").and_then(|v| v.as_str()) == Some("venv-onnx-rp")
        });
    let python = get_python_executable(
        &PythonEnv::LocalVenv {
            relative_dir: if rp_enabled {
                "venv-onnx-rp"
            } else {
                "venv-onnx"
            },
        },
        engine_dir,
        project_root,
    );
    if rp_enabled
        && (!python.is_file()
            || !engine_dir
                .join("style_bert_vits2_rp/tts_model.py")
                .is_file())
    {
        return Err("The selected RP voice runtime is incomplete; repair its Python environment and package".into());
    }
    let server = project_root.join("elaina-rs/scripts/tts_onnx/server.py");
    let ready = validated
        && python.is_file()
        && server.is_file()
        && runtime_dir.join("dictionary").is_dir()
        && runtime_dir.join("assets.json").is_file()
        && runtime_dir.join("bert/model_fp16.onnx").is_file()
        && runtime_dir.join("bert/model_fp16.onnx.data").is_file();
    if !ready {
        if mode == "onnx" || rp_enabled {
            return Err("ONNX voice runtime is not prepared and peak-RAM validated; run its setup/validation or select torch".into());
        }
        return Ok(None);
    }
    Ok(Some((
        python,
        vec![
            "-B".into(),
            server.to_string_lossy().into_owned(),
            "--engine-root".into(),
            engine_dir.to_string_lossy().into_owned(),
        ],
    )))
}

/// Project-owned adapter; the bundled API remains the portable fallback.
pub(super) fn gpt_sovits_command(
    project_root: &std::path::Path,
    engine_dir: &std::path::Path,
    mode: &str,
    upstream_args: Vec<String>,
) -> std::result::Result<Vec<String>, String> {
    if mode == "original" {
        return Ok(upstream_args);
    }
    if !matches!(mode, "auto" | "cached") {
        return Err("ELAINA_GPT_SOVITS_RUNTIME must be auto, cached, or original".into());
    }
    let adapter = project_root.join("elaina-rs/scripts/tts_gpt_sovits/server.py");
    let ready = [
        "server.py",
        "runtime.py",
        "mode.py",
        "decoder.py",
        "graph_decoder.py",
        "cleanup.py",
    ]
    .iter()
    .all(|name| adapter.with_file_name(name).is_file());
    if !ready {
        return if mode == "auto" {
            Ok(upstream_args)
        } else {
            Err(
                "GPT-SoVITS speaker-cache adapter is missing; select original or restore scripts"
                    .into(),
            )
        };
    }
    let mut args = vec![
        "-B".into(),
        adapter.to_string_lossy().into_owned(),
        "--engine-root".into(),
        engine_dir.to_string_lossy().into_owned(),
    ];
    args.extend(upstream_args.into_iter().skip(1));
    Ok(args)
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

    let mut python_path = get_python_executable(&spec.env_type, &engine_dir, &project_root);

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
    // The supervised process writes directly into a UTF-8 log file. Force
    // Python/Loguru away from the Windows console code page so Japanese text
    // and traceback details are neither corrupted nor lost during startup.
    env.insert("PYTHONUTF8".to_string(), "1".to_string());
    env.insert("PYTHONIOENCODING".to_string(), "utf-8".to_string());
    env.insert("PYTHONUNBUFFERED".to_string(), "1".to_string());
    for (k, v) in spec.env_vars {
        env.insert(k.to_string(), v.to_string());
    }

    let mut args = vec![spec.script.to_string()];
    for arg in spec.args {
        args.push(arg.to_string());
    }
    if let Some(flag) = spec.port_argument {
        args.extend([flag.to_string(), spec.port.to_string()]);
    }
    if spec.id == "style-bert-vits2-jpextra" {
        let mode = std::env::var("ELAINA_STYLE_BERT_RUNTIME").unwrap_or_else(|_| "auto".into());
        if let Some((onnx_python, onnx_args)) =
            style_bert_onnx_command(&project_root, &engine_dir, &mode)?
        {
            python_path = onnx_python;
            args = onnx_args;
            args.extend(["--port".to_string(), spec.port.to_string()]);
            let webui_enabled = std::fs::read(engine_dir.join("onnx-runtime/rp-deployment.json"))
                .ok()
                .and_then(|bytes| serde_json::from_slice::<serde_json::Value>(&bytes).ok())
                .is_some_and(|record| {
                    record.get("webui_enabled").and_then(|v| v.as_bool()) == Some(true)
                });
            if webui_enabled {
                args.push("--webui".into());
            }
            tracing::info!("Using validated ONNX CUDA voice runtime (FP32)");
        }
    } else if spec.id == "gpt-sovits-v2proplus" {
        let mode = std::env::var("ELAINA_GPT_SOVITS_RUNTIME").unwrap_or_else(|_| "auto".into());
        args = gpt_sovits_command(&project_root, &engine_dir, &mode, args)?;
    }

    if !python_path.is_file() {
        return Err(format!(
            "Python executable not found at: {}",
            python_path.display()
        ));
    }

    Ok(crate::infra::supervisor::ExternalServiceManifest {
        id: spec.id.to_string(),
        kind: "tts".to_string(),
        label: spec.label.to_string(),
        command: python_path.to_string_lossy().to_string(),
        args,
        cwd: engine_dir,
        env,
        health_check_url: Some(spec.base_url()),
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

#[cfg(test)]
mod tests {
    use super::{
        get_python_executable, gpt_sovits_command, style_bert_onnx_command, PythonEnv, TTS_SERVICES,
    };

    #[test]
    fn gpt_adapter_preserves_api_arguments_and_original_fallback() {
        let root = std::env::temp_dir().join(format!(
            "elaina-gpt-adapter-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let engine = root.join("voice engine");
        let original: Vec<String> = ["api_v2.py", "-c", "config path.yaml", "-p", "19880"]
            .into_iter()
            .map(str::to_string)
            .collect();
        assert_eq!(
            gpt_sovits_command(&root, &engine, "auto", original.clone()).unwrap(),
            original
        );
        assert!(gpt_sovits_command(&root, &engine, "cached", original.clone()).is_err());
        assert!(gpt_sovits_command(&root, &engine, "typo", original.clone()).is_err());
        let adapter = root.join("elaina-rs/scripts/tts_gpt_sovits/server.py");
        std::fs::create_dir_all(adapter.parent().unwrap()).unwrap();
        std::fs::write(&adapter, b"fixture").unwrap();
        assert_eq!(
            gpt_sovits_command(&root, &engine, "auto", original.clone()).unwrap(),
            original
        );
        for name in [
            "runtime.py",
            "mode.py",
            "decoder.py",
            "graph_decoder.py",
            "cleanup.py",
        ] {
            std::fs::write(adapter.with_file_name(name), b"fixture").unwrap();
        }
        let args = gpt_sovits_command(&root, &engine, "auto", original.clone()).unwrap();
        assert_eq!(
            &args[..4],
            &[
                "-B",
                &adapter.to_string_lossy(),
                "--engine-root",
                &engine.to_string_lossy()
            ]
        );
        assert_eq!(args[4..], original[1..]);
        assert_eq!(
            gpt_sovits_command(&root, &engine, "original", original.clone()).unwrap(),
            original
        );
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn style_bert_uses_single_process_pyopenjtalk_startup() {
        let style_bert = TTS_SERVICES
            .iter()
            .find(|spec| spec.id == "style-bert-vits2-jpextra")
            .expect("Style-Bert service spec");

        assert!(style_bert
            .env_vars
            .contains(&("DISABLE_PYOPENJTALK_WORKER", "true")));
    }

    #[test]
    fn onnx_requires_validation_and_complete_artifacts_with_explicit_rollback() {
        let root = std::env::temp_dir().join(format!(
            "elaina-onnx-route-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let engine = root.join("voice engine");
        assert!(style_bert_onnx_command(&root, &engine, "auto")
            .unwrap()
            .is_none());
        assert!(style_bert_onnx_command(&root, &engine, "onnx").is_err());
        assert!(style_bert_onnx_command(&root, &engine, "typo").is_err());
        let runtime = engine.join("onnx-runtime");
        let python = get_python_executable(
            &PythonEnv::LocalVenv {
                relative_dir: "venv-onnx",
            },
            &engine,
            &root,
        );
        for path in [
            python.clone(),
            root.join("elaina-rs/scripts/tts_onnx/server.py"),
            runtime.join("assets.json"),
            runtime.join("bert/model_fp16.onnx"),
            runtime.join("bert/model_fp16.onnx.data"),
            runtime.join("models/Elaina/Elaina_e100_s41000.onnx"),
            runtime.join("models/Elaina/Elaina_e100_s41000.onnx.data"),
        ] {
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, b"fixture").unwrap();
        }
        std::fs::create_dir_all(runtime.join("dictionary")).unwrap();
        std::fs::write(runtime.join("validated.json"), b"{}").unwrap();
        assert!(style_bert_onnx_command(&root, &engine, "auto")
            .unwrap()
            .is_none());
        std::fs::write(
            runtime.join("validated.json"),
            br#"{"schema":1,"runtime":"onnx-cuda","peak_ram_verified":true,"validated_model":"Elaina/Elaina_e100_s41000"}"#,
        )
        .unwrap();
        let (selected, args) = style_bert_onnx_command(&root, &engine, "auto")
            .unwrap()
            .unwrap();
        assert_eq!(selected, python);
        assert_eq!(args[0], "-B");
        assert_eq!(args[3], engine.to_string_lossy());
        std::fs::write(
            runtime.join("rp-deployment.json"),
            br#"{"schema":1,"enabled":true,"python_env":"venv-onnx-rp"}"#,
        )
        .unwrap();
        assert!(style_bert_onnx_command(&root, &engine, "auto").is_err());
        let rp_python = get_python_executable(
            &PythonEnv::LocalVenv {
                relative_dir: "venv-onnx-rp",
            },
            &engine,
            &root,
        );
        for path in [&rp_python, &engine.join("style_bert_vits2_rp/tts_model.py")] {
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, b"fixture").unwrap();
        }
        assert_eq!(
            style_bert_onnx_command(&root, &engine, "auto")
                .unwrap()
                .unwrap()
                .0,
            rp_python,
        );
        std::fs::remove_file(runtime.join("rp-deployment.json")).unwrap();
        assert!(style_bert_onnx_command(&root, &engine, "torch")
            .unwrap()
            .is_none());
        let acoustic_data = runtime.join("models/Elaina/Elaina_e100_s41000.onnx.data");
        std::fs::remove_file(&acoustic_data).unwrap();
        assert!(style_bert_onnx_command(&root, &engine, "auto")
            .unwrap()
            .is_none());
        std::fs::write(acoustic_data, b"fixture").unwrap();
        std::fs::remove_file(runtime.join("bert/model_fp16.onnx.data")).unwrap();
        assert!(style_bert_onnx_command(&root, &engine, "auto")
            .unwrap()
            .is_none());
        std::fs::remove_dir_all(root).unwrap();
    }
}
