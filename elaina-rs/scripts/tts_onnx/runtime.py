"""Torch-free host for the bundled Style-Bert-VITS2 ONNX inference API."""
import os
import json
import sys
from pathlib import Path

_dll_directories = []


def latency_record(engine):
    try:
        record = json.loads((Path(engine) / "onnx-runtime/latency-validated.json").read_text(encoding="utf-8"))
        identity = record.get("validated_model") if isinstance(record, dict) else None
        parts = identity.split("/") if isinstance(identity, str) else []
        if len(parts) != 2 or any(p in ("", ".", "..") or "\\" in p or ":" in p for p in parts):
            return {}
        return record
    except (OSError, ValueError):
        return {}


def optimized_session_options():
    import onnxruntime as ort
    options = ort.SessionOptions()
    options.graph_optimization_level = ort.GraphOptimizationLevel.ORT_ENABLE_ALL
    options.intra_op_num_threads = 2
    options.log_severity_level = 3
    return options


def acoustic_graph(engine, identity, mode=None):
    """Select only the locally validated optimization; keep baseline rollback."""
    parts = identity.split("/") if isinstance(identity, str) else []
    if len(parts) != 2 or any(p in ("", ".", "..") or "\\" in p or ":" in p for p in parts):
        raise ValueError("Expected a model identity in directory/checkpoint form")
    mode = mode if mode is not None else os.environ.get("ELAINA_ONNX_PROFILE", "auto")
    if mode not in ("auto", "baseline", "pointwise-fp32"):
        raise ValueError("ELAINA_ONNX_PROFILE must be auto, baseline, or pointwise-fp32")
    root = Path(engine) / "onnx-runtime"
    baseline = root / "models" / (identity + ".onnx")
    optimized = root / "pointwise/models" / (identity + ".onnx")
    ready = optimized.is_file() and optimized.with_name(optimized.name + ".data").is_file()
    if mode == "auto":
        record = latency_record(engine)
        approved = (record.get("schema") == 1 and record.get("profile") == "pointwise-fp32"
                    and record.get("latency_verified") is True
                    and record.get("waveform_verified") is True
                    and record.get("validated_model") == identity)
        mode = "pointwise-fp32" if approved and ready else "baseline"
    if mode == "pointwise-fp32":
        if not ready:
            raise RuntimeError("Pointwise FP32 graph/data missing; prepare the candidate or select baseline")
        return optimized, mode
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
    dictionary = engine / "onnx-runtime/dictionary"
    if not dictionary.is_dir():
        raise RuntimeError("Offline pronunciation dictionary missing; run setup_runtime.py")
    os.environ["OPEN_JTALK_DICT_DIR"] = str(dictionary)
    return engine


def cuda_providers():
    import onnxruntime as ort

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


class OnnxVoice:
    def __init__(self, engine):
        self.engine = configure(engine)
        self.providers = cuda_providers()
        from style_bert_vits2.constants import Languages
        from style_bert_vits2.nlp import onnx_bert_models
        from style_bert_vits2.nlp.japanese.user_dict import update_dict

        update_dict()
        onnx_bert_models.load_tokenizer(
            Languages.JP, str(self.engine / "bert/deberta-v2-large-japanese-char-wwm")
        )
        mode = os.environ.get("ELAINA_ONNX_PROFILE", "auto")
        identity = latency_record(self.engine).get("validated_model", "__unvalidated__/__unvalidated__")
        if not isinstance(identity, str) or len(identity.split("/")) != 2:
            identity = "__unvalidated__/__unvalidated__"
        self.session_profile = ("pointwise-fp32" if mode == "pointwise-fp32"
                                else acoustic_graph(self.engine, identity, mode)[1])
        if self.session_profile == "pointwise-fp32":
            import onnxruntime as ort
            # The bundled upstream API does not accept SessionOptions. Register
            # the prepared session in its existing language cache so all feature
            # extraction/assist-text calls still use the upstream implementation.
            # Fail clearly if an upstream update changes this adapter contract.
            cache = getattr(onnx_bert_models, "__loaded_models", None)
            if not isinstance(cache, dict) or Languages.JP in cache:
                raise RuntimeError("Incompatible or already initialized upstream BERT cache; select baseline")
            options = optimized_session_options()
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

    def load(self, identity):
        if self.active_identity == identity:
            return self.active_model
        from style_bert_vits2.tts_model import TTSModel

        parts = identity.split("/")
        if len(parts) != 2 or any(p in ("", ".", "..") or "\\" in p for p in parts):
            raise ValueError("Expected a model identity in directory/checkpoint form")
        graph, profile = acoustic_graph(self.engine, identity)
        if not graph.is_file():
            raise ValueError(f"ONNX export not found for {identity}; prepare its export or select the PyTorch runtime")
        # Load at most one acoustic checkpoint. Switching must not retain old
        # weights while allocating the next model.
        if self.active_model is not None:
            self.active_model.unload()
            self.active_model = None
            self.active_identity = None
            self.active_profile = None
        assets = self.engine / "model_assets" / parts[0]
        model = TTSModel(graph, assets / "config.json", assets / "style_vectors.npy",
                         device="cuda", onnx_providers=self.providers)
        if profile == "pointwise-fp32":
            import onnxruntime as ort
            options = optimized_session_options()
            # Retain upstream CPU/GPU arena reclamation and bounded CUDA workspace.
            model.onnx_session = ort.InferenceSession(str(graph), sess_options=options,
                                                     providers=self.providers)
        else:
            model.load()
        require_cuda(model.onnx_session)
        self.active_model = model
        self.active_identity = identity
        self.active_profile = profile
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
