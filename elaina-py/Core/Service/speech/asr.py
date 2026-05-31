from __future__ import annotations

import io
import re
import tempfile
import wave
from pathlib import Path
from urllib.parse import unquote

import numpy as np

from Loader.config_loader import RuntimeConfig


class ASRService:
    def __init__(self, config: RuntimeConfig, model_size: str = "turbo") -> None:
        self.config = config
        self._model = None
        self._model_size = model_size

    def _load_model(self):
        """Lazy-load faster_whisper. Returns None on failure."""
        if self._model is None:
            try:
                from faster_whisper import WhisperModel
                self._model = WhisperModel(
                    self._model_size,
                    device="cpu",
                    compute_type="int8",
                )
            except ImportError:
                pass
        return self._model

    def transcribe_bytes(self, pcm_bytes: bytes, sample_rate: int = 16000) -> str:
        """Transcribe raw PCM int16 audio bytes (16kHz mono).

        Uses remote API if configured (e.g. SpeechAPI), otherwise falls back to local faster_whisper.
        """
        if not pcm_bytes or len(pcm_bytes) < sample_rate * 0.3 * 2:
            return ""

        # Check ASR configuration for remote API
        asr_route = getattr(self.config, "asr_primary", None)
        if asr_route:
            provider_name = asr_route.provider
            model_name = asr_route.model
            provider_cfg = self.config.providers.get(provider_name) if self.config.providers else None
            
            if provider_cfg and provider_cfg.api_key and provider_cfg.base_url:
                base_url = provider_cfg.base_url
                api_key = provider_cfg.api_key
                
                # Check if this is DashScope
                if "dashscope.aliyuncs.com" in base_url:
                    return self._transcribe_dashscope(pcm_bytes, base_url, api_key, model_name, sample_rate)
                else:
                    return self._transcribe_openai_compatible(pcm_bytes, base_url, api_key, model_name, sample_rate)

        # Fallback to local faster_whisper
        model = self._load_model()
        if model is None:
            return "[ASR 不可用 — faster_whisper 未安装]"

        # Convert PCM bytes to numpy float32
        audio_int16 = np.frombuffer(pcm_bytes, dtype=np.int16)
        audio_float32 = audio_int16.astype(np.float32) / 32768.0

        try:
            segments, _info = model.transcribe(
                audio_float32,
                vad_filter=True,
                vad_parameters=dict(
                    threshold=0.5,
                    min_speech_duration_ms=250,
                    min_silence_duration_ms=100,
                ),
            )
            lines = []
            for seg in segments:
                text = seg.text.strip()
                if text:
                    lines.append(text)
            return "\n".join(lines) if lines else ""
        except Exception:
            return ""

    def transcribe(self, audio_hint: str) -> str:
        """Transcribe from text hint or audio file path.

        If audio_hint is a path to an existing audio file, transcribe it.
        Otherwise treats it as text already transcribed.
        """
        path = Path(audio_hint)
        if path.exists() and path.suffix.lower() in (".wav", ".mp3", ".flac", ".ogg"):
            return self._transcribe_file(path)
        return self._normalize_text(audio_hint)

    def _transcribe_file(self, path: Path) -> str:
        """Run whisper transcription on an audio file (local or remote)."""
        # Check ASR configuration for remote API
        asr_route = getattr(self.config, "asr_primary", None)
        if asr_route:
            provider_name = asr_route.provider
            model_name = asr_route.model
            provider_cfg = self.config.providers.get(provider_name) if self.config.providers else None
            
            if provider_cfg and provider_cfg.api_key and provider_cfg.base_url:
                base_url = provider_cfg.base_url
                api_key = provider_cfg.api_key
                
                try:
                    with open(path, "rb") as f:
                        file_bytes = f.read()
                except Exception as e:
                    return f"[读取音频文件错误] {e}"
                
                if "dashscope.aliyuncs.com" in base_url:
                    return self._transcribe_dashscope_file(file_bytes, path.suffix.lower().strip("."), base_url, api_key, model_name)
                else:
                    return self._transcribe_openai_compatible_file(file_bytes, path.name, base_url, api_key, model_name)

        # Fallback to local faster_whisper
        model = self._load_model()
        if model is None:
            return "[ASR 不可用 — faster_whisper 未安装]"
        segments, info = model.transcribe(
            str(path),
            vad_filter=True,
            vad_parameters=dict(
                threshold=0.5,
                min_speech_duration_ms=250,
                min_silence_duration_ms=100,
            ),
        )
        lines = []
        for seg in segments:
            text = seg.text.strip()
            if text:
                lines.append(text)
        return "\n".join(lines) if lines else "[no speech detected]"

    def _normalize_text(self, text: str) -> str:
        """Normalize text when no audio file is provided."""
        stripped = (text or "").strip()
        if re.search(r"%[0-9A-Fa-f]{2}", stripped):
            decoded = unquote(stripped)
            if decoded.strip():
                stripped = decoded.strip()
        return stripped

    def _extract_text_from_obj(self, obj) -> str:
        """Best-effort transcript extraction across slightly different ASR response schemas."""
        if isinstance(obj, str):
            return self._normalize_text(obj)
        if isinstance(obj, dict):
            for key in ("text", "transcript", "sentence"):
                value = obj.get(key)
                if isinstance(value, str) and value.strip():
                    return self._normalize_text(value)
            for value in obj.values():
                found = self._extract_text_from_obj(value)
                if found:
                    return found
        if isinstance(obj, list):
            for item in obj:
                found = self._extract_text_from_obj(item)
                if found:
                    return found
        return ""

    def _transcribe_dashscope(self, pcm_bytes: bytes, base_url: str, api_key: str, model_name: str, sample_rate: int) -> str:
        import base64
        import requests
        
        # Build WAV file from PCM bytes in memory for DashScope
        wav_io = io.BytesIO()
        try:
            with wave.open(wav_io, 'wb') as wav_file:
                wav_file.setnchannels(1)
                wav_file.setsampwidth(2) # 16-bit
                wav_file.setframerate(sample_rate)
                wav_file.writeframes(pcm_bytes)
            wav_data = wav_io.getvalue()
        except Exception as e:
            return f"[构建WAV失败] {e}"
            
        return self._transcribe_dashscope_file(wav_data, "wav", base_url, api_key, model_name)

    def _transcribe_dashscope_file(self, file_bytes: bytes, audio_format: str, base_url: str, api_key: str, model_name: str) -> str:
        import base64
        import requests
        
        audio_format = audio_format.lower().replace("jpg", "wav")
        # Ensure we construct the correct DashScope API endpoint
        if "compatible-mode" in base_url:
            api_url = base_url.split("/compatible-mode")[0] + "/api/v1/services/aigc/multimodal-generation/generation"
        else:
            api_url = "https://dashscope.aliyuncs.com/api/v1/services/aigc/multimodal-generation/generation"
            
        # Model mapping safety check
        model = model_name
        if "omni" in model_name.lower() or "asr" in model_name.lower():
            model = "qwen3-asr-flash"
            
        base64_audio = "data:audio/" + audio_format + ";base64," + base64.b64encode(file_bytes).decode('utf-8')
        
        try:
            headers = {
                "Authorization": f"Bearer {api_key}",
                "Content-Type": "application/json"
            }
            payload = {
                "model": model,
                "input": {
                    "messages": [
                        {
                            "role": "user",
                            "content": [
                                {
                                    "audio": base64_audio
                                }
                            ]
                        }
                    ]
                }
            }
            resp = requests.post(api_url, headers=headers, json=payload, timeout=20)
            if resp.status_code != 200:
                return f"[DashScope ASR 错误 {resp.status_code}]"
                
            data = resp.json()
            choices = data.get("output", {}).get("choices", [])
            if choices:
                msg = choices[0].get("message", {})
                content = msg.get("content", [])
                if isinstance(content, list) and len(content) > 0:
                    item = content[0]
                    if isinstance(item, dict) and "text" in item:
                        return self._normalize_text(item["text"])
                elif isinstance(content, str):
                    return self._normalize_text(content)
            transcript = self._extract_text_from_obj(data.get("output", {}))
            if transcript:
                return transcript
            return ""
        except Exception as e:
            return f"[DashScope ASR 请求异常] {e}"

    def _transcribe_openai_compatible(self, pcm_bytes: bytes, base_url: str, api_key: str, model_name: str, sample_rate: int) -> str:
        import requests
        
        # Build WAV file from PCM bytes in memory
        wav_io = io.BytesIO()
        try:
            with wave.open(wav_io, 'wb') as wav_file:
                wav_file.setnchannels(1)
                wav_file.setsampwidth(2) # 16-bit
                wav_file.setframerate(sample_rate)
                wav_file.writeframes(pcm_bytes)
            wav_data = wav_io.getvalue()
        except Exception as e:
            return f"[构建WAV失败] {e}"
            
        return self._transcribe_openai_compatible_file(wav_data, "audio.wav", base_url, api_key, model_name)

    def _transcribe_openai_compatible_file(self, file_bytes: bytes, filename: str, base_url: str, api_key: str, model_name: str) -> str:
        import requests
        
        # Ensure correct audio transcriptions path
        api_url = base_url.rstrip("/")
        if not api_url.endswith("/audio/transcriptions"):
            api_url = f"{api_url}/audio/transcriptions"
            
        try:
            headers = {
                "Authorization": f"Bearer {api_key}"
            }
            files = {
                "file": (filename, file_bytes, "audio/wav" if filename.endswith(".wav") else "audio/mpeg")
            }
            data = {
                "model": model_name
            }
            
            resp = requests.post(api_url, headers=headers, files=files, data=data, timeout=20)
            if resp.status_code != 200:
                return f"[OpenAI ASR 错误 {resp.status_code}]"
                
            data = resp.json()
            return self._normalize_text(data.get("text", ""))
        except Exception as e:
            return f"[OpenAI ASR 请求异常] {e}"
