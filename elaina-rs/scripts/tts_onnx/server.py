"""Local Style-Bert HTTP adapter using validated ONNX CUDA model exports."""
import argparse
import io
import threading
import time
from pathlib import Path
from urllib.parse import unquote

from runtime import OnnxVoice
from runtime_mode import MODES
from model_catalog import refresh_catalog


def create_app(engine, mode=None, *, candidate_mode=False, default_model=None, webui=False):
    from fastapi import FastAPI, HTTPException, Query
    from fastapi.responses import Response
    from scipy.io import wavfile
    from style_bert_vits2.constants import (
        DEFAULT_ASSIST_TEXT_WEIGHT, DEFAULT_LENGTH, DEFAULT_LINE_SPLIT,
        DEFAULT_NOISE, DEFAULT_NOISEW, DEFAULT_SDP_RATIO, DEFAULT_SPLIT_INTERVAL,
        DEFAULT_STYLE, DEFAULT_STYLE_WEIGHT,
    )
    from rp_adapter import model_factory, default_identity

    startup_started = time.perf_counter()
    voice = OnnxVoice(engine, mode, candidate_mode=candidate_mode)
    lock = threading.Lock()
    app = FastAPI(title="Elaina ONNX voice runtime")
    catalog = []
    refresh_catalog(catalog, voice.engine, voice.providers, model_factory)
    if not catalog:
        raise RuntimeError("No prepared ONNX voice exports; run prepare_assets.py")

    # Startup is not voice-ready until the selected model and its first CUDA
    # inference have completed. Otherwise the first real speech request pays
    # both costs (and may appear hung while the companion is already visible).
    selected_default = default_identity(voice.engine, catalog, default_model)
    load_started = time.perf_counter()
    voice.load(selected_default)
    acoustic_load_seconds = time.perf_counter() - load_started
    warmup_started = time.perf_counter()
    sample_rate, warmup_audio = voice.infer(
        selected_default, "準備できました。", language="JP",
        speaker_id=0, line_split=False, style="Neutral",
    )
    warmup_seconds = time.perf_counter() - warmup_started
    if sample_rate != 44100 or warmup_audio.size == 0:
        raise RuntimeError("ONNX voice warm-up did not produce audio")
    startup_seconds = time.perf_counter() - startup_started
    webui_seconds = 0.0
    print(
        f"ONNX voice ready: model={selected_default} "
        f"acoustic_load={acoustic_load_seconds:.2f}s "
        f"first_inference={warmup_seconds:.2f}s "
        f"startup={startup_seconds:.2f}s",
        flush=True,
    )

    def reject(message, parameter):
        raise HTTPException(422, detail=[{"type": "invalid_params", "msg": message,
                                          "loc": ["query", parameter]}])

    def resolve(model_name, model_id):
        if model_name:
            matches = [entry for entry in catalog
                       if entry[0] == model_name or entry[1].model_path.stem == model_name]
            if not matches:
                matches = [entry for entry in catalog if entry[0].split("/")[0] == model_name]
            if not matches:
                reject(f"model_name={model_name} not found in prepared ONNX exports; use PyTorch for unexported models", "model_name")
            return matches[0]
        if model_id is None:
            return next(entry for entry in catalog if entry[0] == selected_default)
        if model_id < 0 or model_id >= len(catalog):
            reject(f"model_id={model_id} not found", "model_id")
        return catalog[model_id]

    @app.get("/")
    @app.get("/health")
    def health():
        import psutil
        import sys
        usage = psutil.Process().memory_info()
        return {"status": "ok", "runtime": "onnx-cuda", "precision": "float32",
                "providers": voice.bert.get_providers(), "active_model": voice.active_identity,
                "active_profile": voice.active_profile,
                "session_profile": voice.session_profile,
                "requested_mode": voice.requested_mode, "mode": voice.active_mode,
                "mode_reason": voice.mode_reason,
                "acoustic_load_seconds": round(acoustic_load_seconds, 3),
                "first_inference_seconds": round(warmup_seconds, 3),
                "startup_seconds": round(startup_seconds, 3),
                "webui_setup_seconds": round(webui_seconds, 3),
                "torch_imported": "torch" in sys.modules,
                "reference_audio": voice.reference.status(),
                "memory": {key: getattr(usage, key) for key in
                           ("rss", "peak_wset", "private", "peak_pagefile") if hasattr(usage, key)}}

    @app.get("/models/info")
    def models_info():
        with lock:
            refresh_catalog(catalog, voice.engine, voice.providers, model_factory)
            return {str(index): {"config_path": str(model.config_path),
                                "model_path": str(model.model_path), "device": "cuda",
                                "spk2id": model.spk2id, "id2spk": model.id2spk,
                                "style2id": model.style2id}
                    for index, (_, model) in enumerate(catalog)}

    @app.api_route("/voice", methods=["GET", "POST"])
    def synthesize(
        text: str = Query(..., min_length=1, max_length=1000),
        encoding: str = "utf-8", model_name: str = None, model_id: int | None = None,
        speaker_name: str = None, speaker_id: int = 0,
        sdp_ratio: float = DEFAULT_SDP_RATIO, noise: float = DEFAULT_NOISE,
        noisew: float = DEFAULT_NOISEW, length: float = DEFAULT_LENGTH,
        language: str = "JP", auto_split: bool = DEFAULT_LINE_SPLIT,
        split_interval: float = DEFAULT_SPLIT_INTERVAL,
        assist_text: str = None, assist_text_weight: float = DEFAULT_ASSIST_TEXT_WEIGHT,
        style: str = DEFAULT_STYLE, style_weight: float = DEFAULT_STYLE_WEIGHT,
        reference_audio_path: str = None,
    ):
        with lock:
            refresh_catalog(catalog, voice.engine, voice.providers, model_factory)
            identity, metadata = resolve(model_name, model_id)
        if language != "JP":
            reject("JP-Extra model only supports JP", "language")
        if speaker_name is not None:
            if speaker_name not in metadata.spk2id:
                reject(f"speaker_name={speaker_name} not found", "speaker_name")
            speaker_id = metadata.spk2id[speaker_name]
        elif speaker_id not in metadata.id2spk:
            reject(f"speaker_id={speaker_id} not found", "speaker_id")
        if style not in metadata.style2id:
            reject(f"style={style} not found", "style")
        if length <= 0 or split_interval < 0 or not 0 <= sdp_ratio <= 1:
            reject("Invalid synthesis timing controls", "length")
        with lock:
            if reference_audio_path:
                try:
                    voice.reference.extract(reference_audio_path)
                except ValueError as error:
                    reject(str(error), "reference_audio_path")
                except RuntimeError as error:
                    raise HTTPException(503, detail=str(error)) from error
            sr, audio = voice.infer(
                identity, unquote(text, encoding=encoding), language=language,
                reference_audio_path=reference_audio_path,
                speaker_id=speaker_id, sdp_ratio=sdp_ratio, noise=noise,
                noise_w=noisew, length=length, line_split=auto_split,
                split_interval=split_interval, assist_text=assist_text,
                assist_text_weight=assist_text_weight, use_assist_text=bool(assist_text),
                style=style, style_weight=style_weight,
            )
        stream = io.BytesIO()
        wavfile.write(stream, sr, audio)
        return Response(content=stream.getvalue(), media_type="audio/wav")

    if webui:
        from webui import mount_webui
        webui_started = time.perf_counter()
        app = mount_webui(app, voice, lock, selected_default)
        webui_seconds = time.perf_counter() - webui_started
        startup_seconds = time.perf_counter() - startup_started
    return app


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--webui", action="store_true", help="Serve the official synthesis UI at /ui/")
    parser.add_argument("--engine-root", type=Path, required=True)
    parser.add_argument("--port", type=int, default=5000)
    parser.add_argument("--default-model", help="Explicit prewarm identity for isolated verification")
    parser.add_argument("--mode", choices=MODES)
    parser.add_argument("--candidate-mode", action="store_true",
                        help="Validate performance mode before publishing its acceptance marker")
    args = parser.parse_args()
    if args.candidate_mode and args.mode != "performance":
        parser.error("--candidate-mode requires --mode performance")
    from runtime import configure
    configure(args.engine_root)
    import uvicorn
    uvicorn.run(create_app(args.engine_root, args.mode, candidate_mode=args.candidate_mode,
                          default_model=args.default_model, webui=args.webui), host="127.0.0.1", port=args.port,
                log_level="info", access_log=False)


if __name__ == "__main__":
    main()
