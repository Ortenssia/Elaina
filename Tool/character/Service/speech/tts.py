from __future__ import annotations

import hashlib
import io
import os
import re
import tempfile
import wave
from pathlib import Path
from urllib.parse import quote

import requests

from Loader.config_loader import RuntimeConfig


COSYVOICE_SERVER_URL = os.getenv("COSYVOICE_SERVER_URL", "http://127.0.0.1:5001")
GPT_SOVITS_V2PROPLUS_SERVER_URL = os.getenv("GPT_SOVITS_SERVER_URL", "http://127.0.0.1:9880")
GPT_SOVITS_V4_SERVER_URL = os.getenv("GPT_SOVITS_V4_SERVER_URL", "http://127.0.0.1:9881")
STYLE_BERT_VITS2_EXTRA_SERVER_URL = os.getenv("STYLE_BERT_VITS2_SERVER_URL", "http://127.0.0.1:5000")
ELAINA_REF_AUDIO = Path(os.getenv("ELAINA_REF_AUDIO", "F:/Elaina/Characters/Elaina/Voice/ref/Neutral/Neutral_Soft_01.wav"))
DEFAULT_GPT_SOVITS_PROMPT = "他の受験生があまり幸いにも弱かったので"


def _strip_inner_voice(text: str) -> str:
    """Remove inner monologue and action markers (e.g. （内心：...）, (内心...), （内心... )) before TTS."""
    # Strip standard/mismatched parentheses (e.g. (内心...) or （内心... )
    clean = re.sub(r'[（(][^）)]*[）)]', '', text)
    # Strip standard/mismatched square brackets (e.g. [内心...] or 【内心... 】
    clean = re.sub(r'[【\[][^】\]]*[】\]]', '', clean)
    return clean.strip()


def _reference_prompt(ref_audio: Path) -> str:
    transcript = ref_audio.with_name(f"{ref_audio.stem}_transcript.txt")
    try:
        text = transcript.read_text(encoding="utf-8").strip()
        if text:
            return text
    except Exception:
        pass
    try:
        alt_transcript = ref_audio.with_name("Elaina_best_transcript.txt")
        text = alt_transcript.read_text(encoding="utf-8").strip()
        if text:
            return text
    except Exception:
        pass
    return DEFAULT_GPT_SOVITS_PROMPT


class TTSService:
    def __init__(self, config: RuntimeConfig) -> None:
        self.config = config
        self._cache_dir = Path("F:/Elaina/.cache/elaina_tts_cache")
        self._cache_dir.mkdir(parents=True, exist_ok=True)
        self.last_error = ""
        
        # Auto-create fillers directory for processing fill audio
        try:
            fillers_dir = ELAINA_REF_AUDIO.parent.parent / "fillers"
            fillers_dir.mkdir(parents=True, exist_ok=True)
        except Exception:
            pass

    @property
    def active_provider(self) -> str:
        """Returns the active TTS provider config name: 'cosyvoice', 'gpt-sovits', or 'aliyun'."""
        prov = getattr(self.config.tts_primary, "provider", "cosyvoice")
        if prov:
            return prov.lower().strip()
        return "cosyvoice"

    def set_active_provider(self, provider: str) -> None:
        """Dynamically set the active TTS provider."""
        self.config.tts_primary.provider = provider

    def _resolve_ref_audio(self, mood: str) -> Path:
        """Dynamically resolve the best reference WAV file for GPT-SoVITS based on companion mood."""
        base_ref_dir = Path("F:/Elaina/Characters/Elaina/Voice/ref")
        if not base_ref_dir.exists():
            return ELAINA_REF_AUDIO

        # Normalization mapping of LLM moods to actual reference directories
        mood_lower = mood.lower().strip()
        folder_name = "Neutral"
        if "happy" in mood_lower:
            folder_name = "Happy"
        elif "teasing" in mood_lower:
            folder_name = "Teasing"
        elif "sulking" in mood_lower or "sad" in mood_lower or "depressed" in mood_lower:
            folder_name = "Sad"
        elif "angry" in mood_lower or "annoyed" in mood_lower:
            folder_name = "Angry"
        elif "proud" in mood_lower or "smug" in mood_lower:
            folder_name = "Sumg"
        elif "gentle" in mood_lower:
            folder_name = "Gentle"
        elif "confused" in mood_lower:
            folder_name = "Confused"
        
        folder_path = base_ref_dir / folder_name
        if folder_path.exists():
            if folder_name == "Neutral":
                soft_01 = folder_path / "Neutral_Soft_01.wav"
                if soft_01.exists():
                    return soft_01
            wavs = sorted(list(folder_path.glob("*.wav")))
            if wavs:
                return wavs[0]
                
        # Default robust fallback
        return ELAINA_REF_AUDIO

    def synthesize(self, text: str, mood: str = "Normal") -> str:
        """Synthesize speech from text via the active TTS server.
        
        Returns a file path to the generated WAV/MP3, or the original text on failure.
        """
        if not text.strip():
            return text

        clean = _strip_inner_voice(text)
        if not clean.strip():
            return ""
        provider = self.active_provider
        self.last_error = ""

        # Resolve ref audio dynamically based on mood
        ref_audio = self._resolve_ref_audio(mood)
        ref_prompt = _reference_prompt(ref_audio)
        try:
            ref_stamp = str(ref_audio.stat().st_mtime_ns)
        except OSError:
            ref_stamp = "missing-ref"
        cache_seed = "|".join([provider, clean, str(ref_audio), ref_stamp, ref_prompt])
        key = hashlib.md5(cache_seed.encode()).hexdigest()[:12]
        ext = ".mp3" if provider == "aliyun" else ".wav"
        wav_path = self._cache_dir / f"elaina_{provider}_{key}{ext}"
        if wav_path.exists() and wav_path.stat().st_size > 1024:
            return str(wav_path)

        try:
            if provider == "aliyun":
                import os
                api_url = os.getenv("SPEECHAPI_BASE_URL", "https://dashscope.aliyuncs.com/compatible-mode/v1")
                api_key = os.getenv("SPEECHAPI_API_KEY", "")
                
                resp = requests.post(
                    f"{api_url}/audio/speech",
                    headers={
                        "Authorization": f"Bearer {api_key}",
                        "Content-Type": "application/json"
					},
                    json={
                        "model": "qwen3-tts-vd-2026-01-26",
                        "input": clean,
                        "voice": "default"
                    },
                    timeout=(5, 45)
                )
            elif provider in ("gpt-sovits", "gpt-sovits-v2proplus", "gpt-sovits-v4"):
                mode = getattr(self.config.companion, "tts_speech_mode", "ja_only")
                if mode == "zh_only":
                    lang = "zh"
                elif mode == "bilingual":
                    lang = "auto"
                else:
                    lang = "ja"
                
                url = GPT_SOVITS_V2PROPLUS_SERVER_URL if provider in ("gpt-sovits", "gpt-sovits-v2proplus") else GPT_SOVITS_V4_SERVER_URL
                
                try:
                    resp = requests.post(
                        f"{url}/tts",
                        json={
                            "text": clean,
                            "text_lang": lang,
                            "ref_audio_path": str(ref_audio),
                            "prompt_text": ref_prompt,
                            "prompt_lang": "ja",
                            "text_split_method": "cut5",
                            "batch_size": 1,
                            "parallel_infer": False,
                            "sample_steps": 32,
                            "speed_factor": 1.0,
                            "streaming_mode": False,
                        },
                        timeout=(5, 90),
                    )
                except Exception as exc:
                    if provider == "gpt-sovits-v4":
                        # Automatic high-availability fallback to port 9880
                        fallback_url = GPT_SOVITS_V2PROPLUS_SERVER_URL
                        resp = requests.post(
                            f"{fallback_url}/tts",
                            json={
                                "text": clean,
                                "text_lang": lang,
                                "ref_audio_path": str(ref_audio),
                                "prompt_text": ref_prompt,
                                "prompt_lang": "ja",
                                "text_split_method": "cut5",
                                "batch_size": 1,
                                "parallel_infer": False,
                                "sample_steps": 32,
                                "speed_factor": 1.0,
                                "streaming_mode": False,
                            },
                            timeout=(5, 90),
                        )
                    else:
                        raise exc
            elif self._is_style_bert_provider(provider):
                # Style-Bert-VITS2 docs recommend POST for /voice; GET can be
                # fragile with longer unicode query strings. The bundled
                # server also rejects text over server.limit (100 by default),
                # so long replies are synthesized in safe chunks and stitched.
                mode = getattr(self.config.companion, "tts_speech_mode", "ja_only")
                lang = "JP" if mode in ("ja_only", "bilingual") else "ZH"
                audio_chunks: list[bytes] = []
                text_chunks = self._split_for_style_bert(clean)
                if not text_chunks:
                    return ""
                for index, chunk in enumerate(text_chunks, start=1):
                    # Resolve style name and dynamic speed based on mood (must belong to our 7 trained styles)
                    style_name = "Neutral"
                    speed_factor = 1.0
                    mood_lower = mood.lower().strip()
                    if "happy" in mood_lower or "teasing" in mood_lower:
                        style_name = "Happy"
                        speed_factor = 1.02
                    elif "angry" in mood_lower:
                        style_name = "Angry"
                        speed_factor = 1.08
                    elif "annoyed" in mood_lower:
                        style_name = "Annoyed"
                        speed_factor = 1.05
                    elif "sad" in mood_lower or "sulking" in mood_lower or "depressed" in mood_lower:
                        style_name = "Sad"
                        speed_factor = 0.90
                    elif "scared" in mood_lower or "fear" in mood_lower:
                        style_name = "Scared"
                        speed_factor = 1.06
                    elif "surprised" in mood_lower:
                        style_name = "Surprised"
                        speed_factor = 1.08

                    resp = requests.post(
                        f"{STYLE_BERT_VITS2_EXTRA_SERVER_URL}/voice",
                        params={
                            "text": quote(chunk, safe=""),
                            "encoding": "utf-8",
                            "language": lang,
                            "model_id": 0,
                            "speaker_name": "Elaina",
                            "style": style_name,
                            "style_weight": 1.2,
                            "speed": speed_factor,
                            "auto_split": True,
                            "split_interval": 0.18,
                        },
                        timeout=(5, 45),
                    )
                    resp.raise_for_status()
                    if not self._looks_like_audio(resp.content, ".wav"):
                        content_type = resp.headers.get("content-type", "")
                        preview = resp.text[:300].replace("\n", " ")
                        self.last_error = (
                            f"{provider} returned non-audio chunk {index}/{len(text_chunks)} "
                            f"(HTTP {resp.status_code}, content-type={content_type}): {preview}"
                        )
                        return ""
                    audio_chunks.append(resp.content)

                wav_path.write_bytes(self._combine_wav_audio(audio_chunks))
                return str(wav_path)
            else:
                resp = requests.post(
                    f"{COSYVOICE_SERVER_URL}/v1/tts",
                    json={"text": clean},
                    timeout=(5, 90),
                )

            resp.raise_for_status()
            if not self._looks_like_audio(resp.content, ext):
                content_type = resp.headers.get("content-type", "")
                preview = resp.text[:300].replace("\n", " ")
                self.last_error = (
                    f"{provider} returned non-audio response "
                    f"(HTTP {resp.status_code}, content-type={content_type}): {preview}"
                )
                return ""

            wav_path.write_bytes(resp.content)

            return str(wav_path)
        except requests.exceptions.ConnectionError:
            self.last_error = (
                f"{provider} server is not reachable at {self._provider_base_url(provider)}; "
                "local TTS may have crashed or not started."
            )
            return ""
        except requests.exceptions.Timeout:
            self.last_error = (
                f"{provider} request timed out at {self._provider_base_url(provider)}. "
                "The local TTS server may be blocked or overloaded."
            )
            return ""
        except requests.exceptions.HTTPError as exc:
            response = exc.response
            status_code = response.status_code if response is not None else "unknown"
            preview = ""
            if response is not None:
                preview = response.text[:300].replace("\n", " ")
            self.last_error = f"{provider} HTTP {status_code}: {preview}".strip()
            return ""
        except Exception as exc:
            self.last_error = f"{provider} request failed: {type(exc).__name__}: {exc}"
            return ""

    def healthcheck(self) -> bool:
        """Check if the active TTS server is reachable."""
        provider = self.active_provider
        try:
            if provider == "aliyun":
                return True # Assume cloud API is always up, or check connectivity if needed
            elif provider in ("gpt-sovits", "gpt-sovits-v2proplus"):
                resp = requests.get(f"{GPT_SOVITS_V2PROPLUS_SERVER_URL}/", timeout=5)
                return resp.status_code in (200, 404)
            elif provider == "gpt-sovits-v4":
                try:
                    resp = requests.get(f"{GPT_SOVITS_V4_SERVER_URL}/", timeout=5)
                    if resp.status_code in (200, 404):
                        return True
                except Exception:
                    pass
                # HA Fallback check
                resp = requests.get(f"{GPT_SOVITS_V2PROPLUS_SERVER_URL}/", timeout=5)
                return resp.status_code in (200, 404)
            elif provider in ("style-bert-vits2", "style_bert_vits2", "style-bert-vits", "style-bert-vits2-extra"):
                resp = requests.get(f"{STYLE_BERT_VITS2_EXTRA_SERVER_URL}/models/info", timeout=5)
                return resp.status_code == 200
            else:
                resp = requests.get(f"{COSYVOICE_SERVER_URL}/v1/health", timeout=5)
                return resp.status_code == 200
        except Exception:
            return False

    @staticmethod
    def _looks_like_audio(content: bytes, ext: str) -> bool:
        if len(content) <= 1024:
            return False
        if ext == ".mp3":
            return content.startswith(b"ID3") or content[:1] == b"\xff"
        return content.startswith(b"RIFF") or content.startswith(b"OggS")

    @staticmethod
    def _is_style_bert_provider(provider: str) -> bool:
        return provider in (
            "style-bert-vits2",
            "style_bert_vits2",
            "style-bert-vits",
            "style-bert-vits2-extra",
        )

    @staticmethod
    def _split_for_style_bert(text: str, max_chars: int = 90) -> list[str]:
        normalized = re.sub(r"\s+", " ", text).strip()
        if not normalized:
            return []

        chunks: list[str] = []
        current = ""
        parts = re.split(r"(?<=[。！？!?、,.，…])", normalized)

        def push_long(part: str) -> None:
            for start in range(0, len(part), max_chars):
                chunk = part[start : start + max_chars].strip()
                if chunk:
                    chunks.append(chunk)

        for part in parts:
            part = part.strip()
            if not part:
                continue
            if len(part) > max_chars:
                if current:
                    chunks.append(current)
                    current = ""
                push_long(part)
            elif not current:
                current = part
            elif len(current) + len(part) <= max_chars:
                current += part
            else:
                chunks.append(current)
                current = part

        if current:
            chunks.append(current)
        return chunks

    @staticmethod
    def _combine_wav_audio(audio_chunks: list[bytes], silence_ms: int = 160) -> bytes:
        if not audio_chunks:
            return b""

        with wave.open(io.BytesIO(audio_chunks[0]), "rb") as first:
            params = first.getparams()
            frames = [first.readframes(first.getnframes())]

        frame_bytes = params.nchannels * params.sampwidth
        silence_frames = int(params.framerate * silence_ms / 1000)
        silence = b"\x00" * silence_frames * frame_bytes

        for chunk in audio_chunks[1:]:
            with wave.open(io.BytesIO(chunk), "rb") as wf:
                if (
                    wf.getnchannels() != params.nchannels
                    or wf.getsampwidth() != params.sampwidth
                    or wf.getframerate() != params.framerate
                ):
                    raise ValueError("Style-Bert-VITS2 returned incompatible WAV chunks")
                frames.append(silence)
                frames.append(wf.readframes(wf.getnframes()))

        # Always append a small trailing silence at the very end to prevent abrupt vocoder cut-off/click sound
        frames.append(silence)

        out = io.BytesIO()
        with wave.open(out, "wb") as wf:
            wf.setnchannels(params.nchannels)
            wf.setsampwidth(params.sampwidth)
            wf.setframerate(params.framerate)
            wf.setcomptype(params.comptype, params.compname)
            for frame_data in frames:
                wf.writeframes(frame_data)
        return out.getvalue()

    @staticmethod
    def _provider_base_url(provider: str) -> str:
        if TTSService._is_style_bert_provider(provider):
            return STYLE_BERT_VITS2_EXTRA_SERVER_URL
        if provider in ("gpt-sovits", "gpt-sovits-v2proplus"):
            return GPT_SOVITS_V2PROPLUS_SERVER_URL
        if provider == "gpt-sovits-v4":
            return GPT_SOVITS_V4_SERVER_URL
        if provider == "cosyvoice":
            return COSYVOICE_SERVER_URL
        return provider
