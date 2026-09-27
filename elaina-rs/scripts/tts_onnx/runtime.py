"""Torch-free host for the bundled Style-Bert-VITS2 ONNX inference API."""
import os
import json
import sys
from pathlib import Path
from runtime_mode import PERFORMANCE_POLICY, requested_mode, select_mode

_dll_directories = []
LATENCY_PROFILES = {
    "spatial-fp32": ("spatial", "spatial-validated.json"),
    "pointwise-fp32": ("pointwise", "latency-validated.json"),
}
PROFILE_CHOICES = ("auto", "baseline", *LATENCY_PROFILES)


def latency_record(engine, profile="pointwise-fp32", identity=None):
    try:
        marker = LATENCY_PROFILES[profile][1]
        root = Path(engine) / "onnx-runtime"
        selected = root / marker
        if identity is not None:
            parts = identity.split("/")
            if len(parts) != 2 or any(p in ("", ".", "..") or "\\" in p or ":" in p for p in parts):
                return {}
            scoped = root / "validation" / identity / marker
            if scoped.is_file():
                selected = scoped
        record = json.loads(selected.read_text(encoding="utf-8"))
        identity = record.get("validated_model") if isinstance(record, dict) else None
        parts = identity.split("/") if isinstance(identity, str) else []
        if len(parts) != 2 or any(p in ("", ".", "..") or "\\" in p or ":" in p for p in parts):
            return {}
        return record
    except (OSError, ValueError):
        return {}


def optimized_session_options(profile="pointwise-fp32", *, rp=False):
    import onnxruntime as ort
    options = ort.SessionOptions()
    options.graph_optimization_level = (ort.GraphOptimizationLevel.ORT_ENABLE_BASIC
        if rp else ort.GraphOptimizationLevel.ORT_ENABLE_ALL)
    options.intra_op_num_threads = 2
    options.log_severity_level = 3
    if profile == "spatial-fp32" or rp:
        options.add_session_config_entry("session.intra_op.allow_spinning", "0")
    return options


def acoustic_graph(engine, identity, mode=None):
    """Select only the locally validated optimization; keep baseline rollback."""
    parts = identity.split("/") if isinstance(identity, str) else []
    if len(parts) != 2 or any(p in ("", ".", "..") or "\\" in p or ":" in p for p in parts):
        raise ValueError("Expected a model identity in directory/checkpoint form")
    mode = mode if mode is not None else os.environ.get("ELAINA_ONNX_PROFILE", "auto")
    if mode not in PROFILE_CHOICES:
        raise ValueError("ELAINA_ONNX_PROFILE must be one of " + ", ".join(PROFILE_CHOICES))
    root = Path(engine) / "onnx-runtime"
    baseline = root / "models" / (identity + ".onnx")
    if mode == "baseline":
        return baseline, mode
    profiles = LATENCY_PROFILES if mode == "auto" else (mode,)
    for profile in profiles:
        optimized = root / LATENCY_PROFILES[profile][0] / "models" / (identity + ".onnx")
        ready = optimized.is_file() and optimized.with_name(optimized.name + ".data").is_file()
        record = latency_record(engine, profile, identity)
        approved = (record.get("schema") == 1 and record.get("profile") == profile
                    and record.get("latency_verified") is True
                    and record.get("waveform_verified") is True
                    and record.get("validated_model") == identity)
        if ready and (approved or mode != "auto"):
            return optimized, profile
        if mode != "auto":
            raise RuntimeError(f"{profile} graph/data missing; prepare the candidate or select baseline")
    return baseline, "baseline"


def configure(engine):
    engine = Path(engine).resolve()
    sys.path.insert(0, str(engine))
    for name in ("HF_HUB_OFFLINE", "TRANSFORMERS_OFFLINE", "HF_HUB_DISABLE_TELEMETRY"):
        os.environ[name] = "1"
    os.environ["DISABLE_PYOPENJTALK_WORKER"] = "true"
    os.environ["USE_TORCH"] = "0"
    os.environ["USE_TF"] = "0"
    os.environ["USE_FLAX"] = "0"
    os.environ["GRADIO_ANALYTICS_ENABLED"] = "False"
    dictionary = engine / "onnx-runtime/dictionary"
    if not dictionary.is_dir():
        raise RuntimeError("Offline pronunciation dictionary missing; run setup_runtime.py")
    os.environ["OPEN_JTALK_DICT_DIR"] = str(dictionary)
    return engine


def cuda_providers():
    import onnxruntime as ort
    ort.set_default_logger_severity(3)

    if sys.platform == "win32":
        from importlib.metadata import distribution

        bins = []
        for package, folder in (("nvidia-cudnn-cu12", "cudnn"),
                                ("nvidia-cublas-cu12", "cublas"),
                                ("nvidia-cuda-runtime-cu12", "cuda_runtime"),
                                ("nvidia-cuda-nvrtc-cu12", "cuda_nvrtc"),
                                ("nvidia-nvjitlink-cu12", "nvjitlink")):
            directory = Path(distribution(package).locate_file(f"nvidia/{folder}/bin"))
            if directory.is_dir():
                bins.append(str(directory))
                _dll_directories.append(os.add_dll_directory(str(directory)))
        # cuDNN loads additional engine DLLs on first convolution. Its internal
        # LoadLibrary calls also need a process-local PATH, beyond ORT preloading.
        os.environ["PATH"] = os.pathsep.join(bins + [os.environ.get("PATH", "")])
    # Resolve the isolated environment's NVIDIA wheels, without importing torch
    # or relying on a system-wide CUDA installation/PATH change.
    ort.preload_dlls(directory="")
    if "CUDAExecutionProvider" not in ort.get_available_providers():
        raise RuntimeError("ONNX CUDA provider unavailable; use the PyTorch runtime or repair the isolated environment")
    return [("CUDAExecutionProvider", {
        "arena_extend_strategy": "kSameAsRequested",
        "cudnn_conv_use_max_workspace": "0",
        "cudnn_conv_algo_search": "DEFAULT",
        "use_tf32": "0",
    })]


def require_cuda(session):
    session.disable_fallback()
    if session.get_providers()[0] != "CUDAExecutionProvider":
        raise RuntimeError("ONNX CUDA initialization failed; CPU-only fallback is disabled")


def acoustic_session(graph, options, providers, retain_arena=False):
    import onnxruntime as ort

    class RetainedArenaSession(ort.InferenceSession):
        def run_with_iobinding(self, iobinding, run_options=None):
            options = run_options if run_options is not None else ort.RunOptions()
            # Override only reclamation. Preserve logging, cancellation and any
            # other upstream run options; session destruction still frees memory.
            options.add_run_config_entry("memory.enable_memory_arena_shrinkage", "")
            return super().run_with_iobinding(iobinding, options)

    session_type = RetainedArenaSession if retain_arena else ort.InferenceSession
    return session_type(str(graph), sess_options=options, providers=providers)


class OnnxVoice:
    def __init__(self, engine, mode=None, *, candidate_mode=False):
        self.engine = configure(engine)
        from reference_audio import ReferenceEncoder
        self.reference = ReferenceEncoder(self.engine)
        self.requested_mode = requested_mode(self.engine, mode)
        self.candidate_mode = candidate_mode
        self.providers = cuda_providers()
        from style_bert_vits2.constants import Languages
        from style_bert_vits2.nlp import onnx_bert_models
        from rp_adapter import prepare_user_dictionary

        prepare_user_dictionary(self.engine)
        onnx_bert_models.load_tokenizer(
            Languages.JP, str(self.engine / "bert/deberta-v2-large-japanese-char-wwm")
        )
        mode = os.environ.get("ELAINA_ONNX_PROFILE", "auto")
        if mode not in PROFILE_CHOICES:
            raise ValueError("ELAINA_ONNX_PROFILE must be one of " + ", ".join(PROFILE_CHOICES))
        self.session_profile = "baseline" if mode == "auto" else mode
        if mode == "auto":
            for profile in LATENCY_PROFILES:
                identity = latency_record(self.engine, profile).get("validated_model")
                if identity:
                    selected = acoustic_graph(self.engine, identity, mode)[1]
                    if selected != "baseline":
                        self.session_profile = selected
                        break
        if self.session_profile in LATENCY_PROFILES:
            import onnxruntime as ort
            # The bundled upstream API does not accept SessionOptions. Register
            # the prepared session in its existing language cache so all feature
            # extraction/assist-text calls still use the upstream implementation.
            # Fail clearly if an upstream update changes this adapter contract.
            cache = getattr(onnx_bert_models, "__loaded_models", None)
            if not isinstance(cache, dict) or Languages.JP in cache:
                raise RuntimeError("Incompatible or already initialized upstream BERT cache; select baseline")
            options = optimized_session_options(self.session_profile)
            options.enable_cpu_mem_arena = False
            cache[Languages.JP] = ort.InferenceSession(
                str(self.engine / "onnx-runtime/bert/model_fp16.onnx"),
                sess_options=options, providers=self.providers,
            )
        self.bert = onnx_bert_models.load_model(
            Languages.JP, str(self.engine / "onnx-runtime/bert"),
            onnx_providers=self.providers, enable_cpu_mem_arena=False,
        )
        require_cuda(self.bert)
        self.active_model = None
        self.active_identity = None
        self.active_profile = None
        self.active_mode = None
        self.mode_reason = None

    def load(self, identity):
        if self.active_identity == identity:
            return self.active_model
        from rp_adapter import is_rp, model_factory, prepare_frontend

        parts = identity.split("/")
        if len(parts) != 2 or any(p in ("", ".", "..") or "\\" in p for p in parts):
            raise ValueError("Expected a model identity in directory/checkpoint form")
        graph, profile = acoustic_graph(self.engine, identity)
        if not graph.is_file():
            raise ValueError(f"ONNX export not found for {identity}; prepare its export or select the PyTorch runtime")
        import onnxruntime as ort
        active_mode, reason = select_mode(self.engine, self.requested_mode, identity, profile,
                                         graph, ort.__version__, candidate=self.candidate_mode)
        performance = active_mode == "performance"
        providers = [(name, dict(settings, **PERFORMANCE_POLICY["provider_options"]) if performance
                      else dict(settings)) for name, settings in self.providers]
        # Load at most one acoustic checkpoint. Switching must not retain old
        # weights while allocating the next model.
        if self.active_model is not None:
            self.active_model.unload()
            self.active_model = None
            self.active_identity = None
            self.active_profile = None
            self.active_mode = None
            self.mode_reason = None
        assets = self.engine / "model_assets" / parts[0]
        rp = is_rp(assets / "config.json")
        if rp:
            prepare_frontend(self.engine, self.bert)
            if profile in LATENCY_PROFILES:
                providers = [(name, dict(settings, cudnn_conv_algo_search="HEURISTIC",
                    cudnn_conv_use_max_workspace="1")) for name, settings in providers]
        model = model_factory(graph, assets / "config.json", assets / "style_vectors.npy",
                         device="cuda", onnx_providers=providers)
        model.style_vector_inference = self.reference.extract
        if profile in LATENCY_PROFILES:
            # Aggressive Conv fusions regressed the RP graph on deployed cuDNN.
            options = optimized_session_options(profile, rp=rp)
            model.onnx_session = acoustic_session(graph, options, providers,
                retain_arena=performance and PERFORMANCE_POLICY["retain_acoustic_arena"])
        else:
            model.load()
        require_cuda(model.onnx_session)
        self.active_model = model
        self.active_identity = identity
        self.active_profile = profile
        self.active_mode = active_mode
        self.mode_reason = reason
        if reason:
            print(f"ONNX runtime mode: {reason}", flush=True)
        return model

    def infer(self, identity, text, **kwargs):
        import numpy as np

        model = self.load(identity)
        sr, audio = model.infer(text=text, **kwargs)
        if "torch" in sys.modules:
            raise RuntimeError("Unexpected torch import in ONNX runtime")
        if audio.size == 0 or not np.isfinite(audio).all():
            raise RuntimeError("ONNX returned empty or non-finite audio")
        return sr, audio
