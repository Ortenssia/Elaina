# -*- coding: utf-8 -*-
from __future__ import annotations

import random
import re
import time
import threading
import wave

import numpy as np
import sounddevice as sd
from PySide6.QtCore import QObject, Signal, QTimer
import sys
import subprocess
from urllib.parse import unquote

from Main.utils import PROJ


REMINDER_PATTERN = re.compile(r"\[REMINDER:\s*([^|\]]+)\s*\|\s*([^\]]+)\]")


class VoiceEngine(QObject):
    lipsync_mouth_changed = Signal(float)
    playback_started = Signal()
    playback_finished = Signal()
    system_message_emitted = Signal(str)
    status_changed = Signal(str)
    start_bubble_fade_timer_sig = Signal()
    tts_failed_sig = Signal(str)

    def __init__(self, parent_companion):
        super().__init__(parent_companion)
        self.companion = parent_companion
        self.tts_queue = parent_companion.tts_queue
        self.play_queue = parent_companion.play_queue
        self.play_stop_event = parent_companion.play_stop_event
        self.tts_process = None
        self.voice_enabled = False
        self._tts_ready_poll_attempts = 0
        self._last_tts_error = ""
        self._last_tts_failure_notice_at = 0.0

    def start_workers(self) -> None:
        threading.Thread(target=self._tts_worker, daemon=True).start()
        threading.Thread(target=self._play_worker, daemon=True).start()

    def play_audio(self, wav_path: str) -> None:
        if wav_path:
            self.play_queue.put((wav_path, ""))

    def play_audio_blocking(self, wav_path: str) -> None:
        if not wav_path:
            return
        self.play_audio(wav_path)
        while not self.play_queue.empty() and not self.companion._generation_interrupted:
            time.sleep(0.05)

    def play_random_filler(self) -> None:
        if not self.companion.voice_enabled or not self.companion.toolbar.voice_btn.isChecked():
            return

        fillers_dir = PROJ / "Voice" / "Elaina" / "fillers"
        try:
            fillers_dir.mkdir(parents=True, exist_ok=True)
            audio_files = [
                path
                for path in fillers_dir.iterdir()
                if path.is_file() and path.suffix.lower() in (".wav", ".mp3")
            ]
            if audio_files:
                selected = random.choice(audio_files)
                print(f"[Fillers] Playing gap filler audio: {selected.name}")
                self.play_audio(str(selected))
            else:
                print("[Fillers] No filler audio files found in fillers directory.")
        except Exception as exc:
            print(f"[Fillers] Error trying to play filler: {exc}")

    def is_pipeline_busy(self) -> bool:
        return (
            self.companion._mic_processing
            or self.companion._tts_synth_active
            or self.companion._playback_active
            or not self.companion._stream_finished
            or not self.tts_queue.empty()
            or not self.play_queue.empty()
        )

    def is_elaina_speaking(self) -> bool:
        return (
            not self.tts_queue.empty()
            or not self.play_queue.empty()
            or not self.companion._stream_finished
            or getattr(self.companion, "_mic_processing", False)
        )

    def interrupt_response(self) -> None:
        """Interrupt model generation, queued TTS, and active audio playback."""
        self.companion._generation_interrupted = True
        self._drain_queue(self.tts_queue)
        self._drain_queue(self.play_queue)

        self.play_stop_event.set()
        try:
            sd.stop()
        except Exception:
            pass

        self.companion.mouth_open_sig.emit(0.0)

        if not self.companion._stream_finished:
            self.companion._stream_finished = True
            self.companion.user_bubble.fade_out()
            self.companion.elaina_bubble.fade_out()
            self.companion.set_send_enabled_sig.emit(True)
            self.companion.add_system_sig.emit("[系统] 已中断发言")

    def interrupt_for_standalone_response(self) -> None:
        """Stop current audio, then allow a new non-LLM interaction voice line."""
        self.interrupt_response()
        self.companion._generation_interrupted = False
        self.play_stop_event.clear()

    def synthesize_tts(self, ja_text: str, zh_text: str = None, mood: str = None):
        if not self.companion.runtime or not self.companion.voice_enabled:
            return None

        speak_text = ja_text
        if not getattr(self.companion.runtime.config.companion, "voice_thoughts", False):
            speak_text = re.sub(r"\([^)]*\)", "", speak_text)
            speak_text = re.sub(r"（[^）]*）", "", speak_text)
            speak_text = re.sub(r"\[[^\]]*\]", "", speak_text)
            speak_text = re.sub(r"【[^】]*】", "", speak_text)
            speak_text = speak_text.strip()

        if not speak_text.strip():
            return None

        self._last_tts_error = ""
        try:
            return self.companion.runtime.task_router.tts.synthesize(speak_text)
        except Exception as exc:
            self._last_tts_error = str(exc)
            print(f"[TTS] Synthesis error: {exc}")
            return None

    def start_local_tts_process(self) -> None:
        if self.tts_process:
            self.system_message_emitted.emit("[语音] 服务器已在运行中。")
            return

        if not self.companion.runtime:
            return

        provider = self.companion.runtime.task_router.tts.active_provider
        if provider == "aliyun":
            self.companion.voice_enabled = True
            self.voice_enabled = True
            self.system_message_emitted.emit("[语音] 阿里云云端 TTS 服务就绪")
            self.status_changed.emit("ready")
            self.companion.tray_voice_action.setChecked(True)
            return

        self.status_changed.emit("启动中...")

        try:
            startupinfo = None
            if sys.platform == "win32":
                startupinfo = subprocess.STARTUPINFO()
                startupinfo.dwFlags |= subprocess.STARTF_USESHOWWINDOW
                startupinfo.wShowWindow = subprocess.SW_HIDE

            if "gpt-sovits" in provider:
                self.system_message_emitted.emit("[语音] 正在启动 GPT-SoVITS 本地服务...")
                from Main.utils import GPT_SOVITS_PY, GPT_SOVITS_API, GPT_SOVITS_CONFIG
                cmd = [
                    str(GPT_SOVITS_PY),
                    str(GPT_SOVITS_API),
                    "-c", str(GPT_SOVITS_CONFIG)
                ]
                cwd = str(GPT_SOVITS_API.parent)
            elif "style-bert-vits" in provider or "style_bert_vits" in provider:
                self.system_message_emitted.emit("[语音] 正在启动 Style-Bert-VITS2 本地服务...")
                from Main.utils import STYLE_BERT_VITS2_PY, STYLE_BERT_VITS2_API
                cmd = [
                    str(STYLE_BERT_VITS2_PY),
                    str(STYLE_BERT_VITS2_API)
                ]
                cwd = str(STYLE_BERT_VITS2_API.parent)
            else:  # cosyvoice / default
                self.system_message_emitted.emit("[语音] 正在启动 CosyVoice 本地服务...")
                from Main.utils import COSYVOICE_PY, TTS_SERVER
                cmd = [
                    str(COSYVOICE_PY),
                    str(TTS_SERVER)
                ]
                cwd = str(TTS_SERVER.parent)

            import os
            sub_env = os.environ.copy()
            # Clean PyInstaller environment variables to avoid subprocess path pollution
            pyinstaller_keys = [
                "PYTHONPATH", "PYTHONHOME", "PAST_PYTHONPATH", "PYTHONEXECUTABLE",
                "PYI_MULTIPROCESSING_API_LEVEL", "PYI_CHILD_FILE", "PYI_PARENT_FILE"
            ]
            for key in pyinstaller_keys:
                sub_env.pop(key, None)
            for key in list(sub_env.keys()):
                if key.upper().startswith("_MEI") or key.upper().startswith("PYI"):
                    sub_env.pop(key, None)

            # Force child process to output standard streams in UTF-8 to resolve encoding mojibake
            sub_env["PYTHONIOENCODING"] = "utf-8"
            # Prevent Intel OpenMP DLL multiple initialization failures
            sub_env["KMP_DUPLICATE_LIB_OK"] = "TRUE"

            if "PATH" in sub_env:
                paths = sub_env["PATH"].split(os.pathsep)
                filtered_paths = []
                for p in paths:
                    p_upper = p.upper()
                    if "_MEI" in p_upper:
                        continue
                    if getattr(sys, "frozen", False):
                        exe_parent = os.path.dirname(sys.executable).upper()
                        if p_upper == exe_parent or p_upper.startswith(exe_parent + os.sep):
                            continue
                    filtered_paths.append(p)
                sub_env["PATH"] = os.pathsep.join(filtered_paths)

            self.tts_process = subprocess.Popen(
                cmd,
                cwd=cwd,
                stdout=subprocess.PIPE,
                stderr=subprocess.PIPE,
                text=True,
                encoding="utf-8",
                errors="ignore",
                startupinfo=startupinfo,
                env=sub_env
            )
            self._start_process_log_drainers()

            self._tts_ready_poll_attempts = 0
            # Start polling timer to check if server is actually up.
            QTimer.singleShot(2500, self._poll_ready)
        except Exception as e:
            self.system_message_emitted.emit(f"[语音] 启动失败: {e}")
            self.status_changed.emit("ready")

    def _poll_ready(self) -> None:
        if not self.companion.runtime:
            return

        provider = self.companion.runtime.task_router.tts.active_provider
        if self.tts_process and self.tts_process.poll() is not None:
            self.tts_process = None
            self.voice_enabled = False
            self.companion.voice_enabled = False
            self.system_message_emitted.emit(f"[语音] {provider.upper()} 服务进程已退出，未能启动。")
            self.status_changed.emit("ready")
            self.companion.tray_voice_action.setChecked(False)
            self.companion.toolbar.voice_btn.setChecked(False)
            return

        if self.companion.runtime.task_router.tts.healthcheck():
            self.voice_enabled = True
            self.companion.voice_enabled = True
            self.system_message_emitted.emit(f"[语音] 本地 {provider.upper()} 服务已就绪！")
            self.status_changed.emit("ready")
            self.companion.tray_voice_action.setChecked(True)
            return

        self._tts_ready_poll_attempts += 1
        if self._tts_ready_poll_attempts < 12:
            self.status_changed.emit("启动中...")
            QTimer.singleShot(2000, self._poll_ready)
            return

        self.voice_enabled = False
        self.companion.voice_enabled = False
        self.system_message_emitted.emit(f"[语音] {provider.upper()} 服务暂未响应，语音已保持关闭。")
        self.status_changed.emit("ready")
        self.companion.tray_voice_action.setChecked(False)
        self.companion.toolbar.voice_btn.setChecked(False)

    def stop_local_tts_process(self) -> None:
        if not self.tts_process:
            self.voice_enabled = False
            self.companion.voice_enabled = False
            self.companion.tray_voice_action.setChecked(False)
            return

        self.system_message_emitted.emit("[语音] 正在关闭语音服务器...")
        pid = self.tts_process.pid
        try:
            if sys.platform == "win32":
                subprocess.run(["taskkill", "/F", "/T", "/PID", str(pid)], capture_output=True, check=False)
            else:
                self.tts_process.terminate()
                self.tts_process.wait(timeout=3)
        except Exception:
            try:
                self.tts_process.kill()
            except Exception:
                pass
        self.tts_process = None
        self.voice_enabled = False
        self.companion.voice_enabled = False
        self.system_message_emitted.emit("[语音] 服务器已关闭")
        self.companion.tray_voice_action.setChecked(False)

    def set_tts_provider(self, provider: str) -> None:
        if self.companion.runtime:
            self.companion.runtime.task_router.tts.set_active_provider(provider)
        if self.companion.voice_enabled:
            self.companion._add_system(f"[语音] 切换引擎至 {provider.upper()}...")
            self.stop_local_tts_process()
            self.start_local_tts_process()

    def set_voice_enabled(self, checked: bool) -> None:
        if checked:
            self.start_local_tts_process()
        else:
            self.stop_local_tts_process()
        self.companion.tray_voice_action.setChecked(checked)

    def play_wav_with_lipsync(self, wav_path: str) -> None:
        try:
            with wave.open(wav_path, "rb") as wf:
                channels = wf.getnchannels()
                sampwidth = wf.getsampwidth()
                sample_rate = wf.getframerate()
                n_frames = wf.getnframes()
                data = wf.readframes(n_frames)

            if sampwidth == 1:
                audio_data = np.frombuffer(data, dtype=np.uint8) - 128
                audio_data = audio_data.astype(np.float32) / 128.0
            elif sampwidth == 2:
                audio_data = np.frombuffer(data, dtype=np.int16)
                audio_data = audio_data.astype(np.float32) / 32768.0
            elif sampwidth == 4:
                audio_data = np.frombuffer(data, dtype=np.int32)
                audio_data = audio_data.astype(np.float32) / 2147483648.0
            else:
                raise ValueError("Unsupported sample width")

            if channels > 1:
                audio_data = audio_data.reshape(-1, channels)

            self.play_stop_event.clear()
            smooth_coeff = 0.56
            last_mouth_val = 0.0
            chunk_size = 1024

            is_interaction = False
            if hasattr(self.companion, "elaina_bubble") and self.companion.elaina_bubble:
                is_interaction = getattr(self.companion.elaina_bubble, "is_interaction", False)

            sd.play(audio_data, sample_rate)
            start_time = time.time()
            for i in range(0, len(audio_data), chunk_size):
                if self.companion._generation_interrupted or self.play_stop_event.is_set():
                    sd.stop()
                    break

                chunk = audio_data[i : i + chunk_size]
                rms = float(np.sqrt(np.mean(chunk**2)))
                target_mouth = min(1.0, max(0.0, (rms - 0.008) * 22.0) ** 0.75)
                if target_mouth < 0.04:
                    target_mouth = 0.0
                elif target_mouth < 0.18:
                    target_mouth = 0.18

                mouth_val = last_mouth_val + (target_mouth - last_mouth_val) * smooth_coeff
                last_mouth_val = mouth_val
                self.companion.mouth_open_sig.emit(mouth_val)

                elapsed = time.time() - start_time
                expected = (i + chunk_size) / sample_rate
                sleep_duration = expected - elapsed
                if sleep_duration > 0:
                    time.sleep(sleep_duration)

            sd.wait()
            self.companion.mouth_open_sig.emit(0.0)
        except Exception as exc:
            self.system_message_emitted.emit(f"[语音播放错误] {exc}")

    def _tts_worker(self) -> None:
        while True:
            try:
                text = self.tts_queue.get()
                if text is None:
                    break
                self.companion._tts_synth_active = True

                if self.companion._generation_interrupted:
                    self.tts_queue.task_done()
                    continue

                clean_text = REMINDER_PATTERN.sub("", text)
                if not getattr(self.companion.runtime.config.companion, "voice_thoughts", False):
                    # Strip standard/mismatched parentheses (e.g. (内心...) or （内心... )
                    clean_text = re.sub(r'[（(][^）)]*[）)]', '', clean_text)
                    # Strip standard/mismatched square brackets (e.g. [内心...] or 【内心... 】
                    clean_text = re.sub(r'[【\[][^】\]]*[】\]]', '', clean_text)
                clean_text = clean_text.strip()

                if not clean_text or not self.companion.voice_enabled or not self.companion.runtime:
                    self.tts_queue.task_done()
                    continue

                wav_path = self.synthesize_tts(
                    clean_text, mood=self.companion.current_mood
                )
                if wav_path and (wav_path.endswith(".wav") or wav_path.endswith(".mp3")):
                    if not self.companion._generation_interrupted:
                        self.play_audio(wav_path)
                else:
                    service_error = ""
                    if self.companion.runtime:
                        service_error = getattr(self.companion.runtime.task_router.tts, "last_error", "")
                    reason = self._last_tts_error or service_error or "语音合成失败，已切换为仅显示文字。"
                    print(f"[TTS] Synthesis failed: {self._log_safe(reason)}")
                    print(f"[TTS] Text: {self._log_safe(clean_text, limit=160)}")
                    if self.companion.runtime and not self.companion.runtime.task_router.tts.healthcheck():
                        reason = "语音引擎没有响应或已崩溃，已切换为仅显示文字。"
                        self.voice_enabled = False
                        self.companion.voice_enabled = False
                        self.companion.set_voice_checked_sig.emit(False)
                        try:
                            self.companion.tray_voice_action.setChecked(False)
                        except Exception:
                            pass
                    self._notify_tts_failure(reason)
                    if (
                        self.tts_queue.empty()
                        and self.play_queue.empty()
                        and getattr(self.companion, "_stream_finished", True)
                    ):
                        self.tts_failed_sig.emit(reason)

                self.tts_queue.task_done()
            except Exception as exc:
                print(f"[TTS Worker Error] {exc}")
                try:
                    self.tts_queue.task_done()
                except Exception:
                    pass
            finally:
                self.companion._tts_synth_active = False
                self.companion.auditory_engine.maybe_resume_after_reply()

    def _play_worker(self) -> None:
        while True:
            try:
                while True:
                    if self.companion._generation_interrupted or self.play_stop_event.is_set():
                        break

                    q_size = self.play_queue.qsize()
                    is_finished = getattr(self.companion, "_stream_finished", True)
                    if q_size >= 2 or (is_finished and q_size > 0):
                        break

                    time.sleep(0.05)

                if self.companion._generation_interrupted or self.play_stop_event.is_set():
                    time.sleep(0.05)
                    continue

                item = self.play_queue.get()
                if item is None:
                    break

                wav_path, _clean_text = item
                self.companion._playback_active = True
                try:
                    if self.companion._generation_interrupted or self.play_stop_event.is_set():
                        continue

                    self.playback_started.emit()
                    self.status_changed.emit("● 播放语音中...")
                    self.play_wav_with_lipsync(wav_path)
                    time.sleep(0.1)
                finally:
                    self.companion._playback_active = False
                    self.play_queue.task_done()
            except Exception as exc:
                print(f"[Play Worker Error] {exc}")
            finally:
                self.playback_finished.emit()
                if (
                    self.tts_queue.empty()
                    and self.play_queue.empty()
                    and getattr(self.companion, "_stream_finished", True)
                ):
                    next_status = "listening" if self.companion.mic_active else "ready"
                    self.status_changed.emit(next_status)
                    self.start_bubble_fade_timer_sig.emit()

    @staticmethod
    def _drain_queue(target_queue) -> None:
        import queue

        while not target_queue.empty():
            try:
                target_queue.get_nowait()
                target_queue.task_done()
            except queue.Empty:
                break

    def _notify_tts_failure(self, reason: str) -> None:
        now = time.time()
        if now - self._last_tts_failure_notice_at < 6.0:
            return
        self._last_tts_failure_notice_at = now
        self.system_message_emitted.emit(f"[语音] {reason}")

    def _start_process_log_drainers(self) -> None:
        if not self.tts_process:
            return
        for name, stream in (("stdout", self.tts_process.stdout), ("stderr", self.tts_process.stderr)):
            if stream is None:
                continue
            threading.Thread(
                target=self._drain_process_stream,
                args=(name, stream),
                daemon=True,
            ).start()

    def _drain_process_stream(self, name: str, stream) -> None:
        from Main.utils import PROJ
        log_file = PROJ / "voice_server.log"
        try:
            for line in iter(stream.readline, ""):
                line = line.rstrip()
                if line:
                    log_line = f"[{time.strftime('%Y-%m-%d %H:%M:%S')}] [{name.upper()}] {line}\n"
                    try:
                        with open(log_file, "a", encoding="utf-8") as lf:
                            lf.write(log_line)
                    except Exception:
                        pass
                    print(f"[TTS Server {name}] {self._log_safe(line, limit=300)}")
        except Exception:
            pass

    @staticmethod
    def _log_safe(text: str, limit: int = 260) -> str:
        raw = str(text or "")
        if re.search(r"%[0-9A-Fa-f]{2}", raw):
            raw = unquote(raw)
        raw = raw.replace("\r", " ").replace("\n", " ")
        if len(raw) > limit:
            raw = raw[:limit] + "..."
        return raw
