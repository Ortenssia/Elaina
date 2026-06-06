import os
import sys
import argparse
import traceback
import signal
import torch
import torchaudio
import soundfile as sf
from io import BytesIO
from fastapi import FastAPI, Response
from fastapi.responses import JSONResponse
import uvicorn
from pydantic import BaseModel
from typing import Optional

os.environ.setdefault("HF_ENDPOINT", "https://huggingface.co")

higgs_proxy = os.environ.get("HIGGS_PROXY")
if higgs_proxy:
    for proxy_name in ("http_proxy", "https_proxy", "HTTP_PROXY", "HTTPS_PROXY"):
        os.environ.setdefault(proxy_name, higgs_proxy)


def env_bool(name: str, default: bool) -> bool:
    value = os.environ.get(name)
    if value is None:
        return default
    return value.strip().lower() in {"1", "true", "yes", "on"}


MODEL_REPO = os.environ.get("HIGGS_MODEL_REPO", "bosonai/higgs-audio-v3-tts-4b")
COMPAT_REPO = os.environ.get(
    "HIGGS_COMPAT_REPO",
    "multimodalart/higgs-audio-v3-tts-4b-transformers",
)
AUDIO_TOKENIZER_REPO = os.environ.get(
    "HIGGS_AUDIO_TOKENIZER_REPO",
    "bosonai/higgs-audio-v2-tokenizer",
)
LOCAL_FILES_ONLY = env_bool("HIGGS_LOCAL_FILES_ONLY", True)
DEVICE_MAP = os.environ.get("HIGGS_DEVICE_MAP", "auto")


class ModelAssetsUnavailable(RuntimeError):
    pass


def missing_local_assets() -> list[str]:
    if not LOCAL_FILES_ONLY:
        return []

    from huggingface_hub import try_to_load_from_cache

    required_files = (
        (MODEL_REPO, "model.safetensors"),
        (MODEL_REPO, "tokenizer.json"),
        (COMPAT_REPO, "config.json"),
        (COMPAT_REPO, "configuration_higgs_multimodal_qwen3.py"),
        (COMPAT_REPO, "modeling_higgs_multimodal_qwen3.py"),
        (AUDIO_TOKENIZER_REPO, "model.safetensors"),
    )
    missing = []
    for repo, filename in required_files:
        cached_path = try_to_load_from_cache(repo, filename)
        if not isinstance(cached_path, str) or not os.path.exists(cached_path):
            missing.append(f"{repo}/{filename}")
    return missing

parser = argparse.ArgumentParser(description="Higgs-Audio-V3 TTS API")
parser.add_argument("-a", "--bind_addr", type=str, default="127.0.0.1", help="default: 127.0.0.1")
parser.add_argument("-p", "--port", type=int, default=9882, help="default: 9882")
args = parser.parse_args()

host = args.bind_addr
port = args.port

app = FastAPI(title="Higgs-Audio-V3 TTS Service")

# Lazy load model variables
tokenizer = None
model = None
model_error = None
import threading
model_lock = threading.Lock()


def load_model():
    global tokenizer, model, model_error
    with model_lock:
        if model is not None:
            return
        missing = missing_local_assets()
        if missing:
            model_error = (
                "Higgs Audio model assets are not installed locally: "
                + ", ".join(missing)
                + ". Download the official repositories with "
                f"'hf download {MODEL_REPO}' and "
                f"'hf download {AUDIO_TOKENIZER_REPO}', or explicitly set "
                "HIGGS_LOCAL_FILES_ONLY=0 to permit downloads."
            )
            raise ModelAssetsUnavailable(model_error)

        print(
            "Loading Higgs-Audio-V3 model "
            f"(weights={MODEL_REPO}, compatibility={COMPAT_REPO}, "
            f"device_map={DEVICE_MAP})..."
        )
        from transformers import AutoConfig, AutoModelForCausalLM, AutoTokenizer

        try:
            compat_config = AutoConfig.from_pretrained(
                COMPAT_REPO,
                trust_remote_code=True,
                local_files_only=LOCAL_FILES_ONLY,
            )
            model_class_ref = compat_config.auto_map.get("AutoModelForCausalLM")
            if model_class_ref and "--" not in model_class_ref:
                compat_config.auto_map["AutoModelForCausalLM"] = (
                    f"{COMPAT_REPO}--{model_class_ref}"
                )
            compat_config.audio_tokenizer_id = AUDIO_TOKENIZER_REPO
            tokenizer = AutoTokenizer.from_pretrained(
                MODEL_REPO,
                local_files_only=LOCAL_FILES_ONLY,
            )
            model = AutoModelForCausalLM.from_pretrained(
                MODEL_REPO,
                config=compat_config,
                trust_remote_code=True,
                dtype=torch.bfloat16,
                device_map=DEVICE_MAP,
                low_cpu_mem_usage=True,
                local_files_only=LOCAL_FILES_ONLY,
            ).eval()
            model_error = None
            print("Higgs-Audio-V3 model loaded successfully!")
        except Exception as exc:
            model = None
            model_error = str(exc)
            raise

class TTSRequest(BaseModel):
    text: str
    ref_audio_path: Optional[str] = None
    prompt_text: Optional[str] = None

@app.post("/tts")
async def tts_endpoint(request: TTSRequest):
    global tokenizer, model
    try:
        if model is None:
            load_model()

        text = request.text
        ref_path = request.ref_audio_path
        prompt = request.prompt_text

        print(f"Synthesizing: '{text}' (Cloning: {ref_path is not None})")

        if ref_path and os.path.exists(ref_path):
            try:
                ref, sr = torchaudio.load(ref_path)
                # Ensure reference is loaded on CPU/GPU correctly or wrapper does it
                # generate_speech requires CPU or same device tensor
                wav = model.generate_speech(
                    text,
                    tokenizer,
                    reference_audio=ref,
                    reference_sample_rate=sr,
                    reference_text=prompt if prompt else "",
                    temperature=0.7,
                    top_p=0.95
                )
            except Exception as e:
                print(f"Voice cloning failed: {e}. Falling back to zero-shot synthesis.")
                wav = model.generate_speech(text, tokenizer)
        else:
            wav = model.generate_speech(text, tokenizer)

        # Convert mono float32 tensor to WAV bytes
        # Sample rate is specified in model config
        sample_rate = getattr(model.config, "sample_rate", 24000)
        wav_numpy = wav.cpu().numpy()

        io_buffer = BytesIO()
        sf.write(io_buffer, wav_numpy, sample_rate, format="wav")
        audio_bytes = io_buffer.getvalue()

        return Response(content=audio_bytes, media_type="audio/wav")

    except ModelAssetsUnavailable as e:
        return JSONResponse(
            status_code=503,
            content={"message": "Higgs Audio model assets unavailable", "error": str(e)}
        )
    except Exception as e:
        traceback.print_exc()
        return JSONResponse(
            status_code=500,
            content={"message": "TTS synthesis failed", "error": str(e)}
        )

@app.get("/model_status")
async def model_status_endpoint():
    global model, model_error
    return {
        "model_loaded": model is not None,
        "model_repo": MODEL_REPO,
        "compat_repo": COMPAT_REPO,
        "audio_tokenizer_repo": AUDIO_TOKENIZER_REPO,
        "local_files_only": LOCAL_FILES_ONLY,
        "device_map": DEVICE_MAP,
        "missing_local_assets": missing_local_assets(),
        "last_error": model_error,
    }

@app.get("/control")
async def control_endpoint(command: str):
    if command == "exit":
        print("Exiting Higgs-Audio TTS API...")
        os.kill(os.getpid(), signal.SIGTERM)
        return Response(status_code=200)
    return JSONResponse(status_code=400, content={"message": "unknown command"})

if __name__ == "__main__":
    uvicorn.run(app, host=host, port=port)
