# -*- coding: utf-8 -*-
from __future__ import annotations

import threading

from PySide6.QtCore import QObject, Signal

from Engine.hardware.keyboard_hook import KeyboardHookManager, VK_T
from Engine.hardware.mic_device import MicCapture


class AuditoryEngine(QObject):
    speech_transcribed = Signal(str)
    status_changed = Signal(str)
    system_message_emitted = Signal(str)
    mic_checked_sig = Signal(bool)

    def __init__(self, parent_companion):
        super().__init__(parent_companion)
        self.companion = parent_companion

    def set_mic_enabled(self, checked: bool) -> None:
        if checked:
            mic_mode = getattr(
                self.companion.runtime.config.companion if self.companion.runtime else None,
                "mic_mode",
                "",
            )
            if mic_mode == "ptt":
                self.start_ptt_mode()
                self.companion.tray_mic_action.setChecked(checked)
                return
            self.start_mic()
        else:
            if self.companion._ptt_mode_active:
                self.stop_ptt_mode()
            else:
                self.stop_mic()
        self.companion.tray_mic_action.setChecked(checked)

    def start_mic(self) -> None:
        if self.companion.mic_active:
            return
        try:
            self.companion.mic_active = True
            self.companion._mic_suspended_for_reply = False
            self.start_mic_stream()
            self.status_changed.emit("listening")
            mic_mode = (
                getattr(self.companion.runtime.config.companion, "mic_mode", "fast")
                if self.companion.runtime
                else "fast"
            )
            label = "长文" if mic_mode == "long" else "快速"
            self.system_message_emitted.emit(f"[麦克风] 已开启 ({label}模式)，请说话...")
        except Exception as exc:
            self.companion.mic_active = False
            self.system_message_emitted.emit(f"[麦克风] 启动失败: {exc}")
            self.mic_checked_sig.emit(False)

    def start_mic_stream(self) -> None:
        mic_mode = self.companion.runtime.config.companion.mic_mode
        if mic_mode == "long":
            silence_dur = 2.5
            max_rec_dur = 40.0
        else:
            silence_dur = 0.8
            max_rec_dur = 15.0
        self.companion.mic = MicCapture(
            silence_duration=silence_dur,
            max_record_duration=max_rec_dur,
        )
        self.companion.mic.start(
            on_speech_result=self.handle_speech_detected,
            mode="vad",
            on_speech_start=None,
        )

    def suspend(self) -> None:
        if not self.companion.mic_active or self.companion._mic_suspended_for_reply:
            return
        self.companion._mic_suspended_for_reply = True
        if self.companion.mic:
            self.companion.mic.stop()
            self.companion.mic = None

    def resume(self) -> None:
        if not self.companion.mic_active or not self.companion._mic_suspended_for_reply:
            return
        try:
            self.start_mic_stream()
            self.companion._mic_suspended_for_reply = False
            self.status_changed.emit("listening")
        except Exception as exc:
            self.companion.mic_active = False
            self.companion._mic_suspended_for_reply = False
            self.system_message_emitted.emit(f"[麦克风] 恢复失败: {exc}")
            self.mic_checked_sig.emit(False)

    def stop_mic(self) -> None:
        if not self.companion.mic_active:
            return
        try:
            audio_data = self.companion.mic.get_and_clear_buffer() if self.companion.mic else None
            self.companion.mic_active = False
            self.companion._mic_suspended_for_reply = False
            if self.companion.mic:
                self.companion.mic.stop()
                self.companion.mic = None
            self.status_changed.emit("ready")

            if audio_data and len(audio_data) >= 16000 * 0.4 * 2:
                self.system_message_emitted.emit("[麦克风] 已关闭，正在识别最后一段语音...")
                self.handle_speech_detected(audio_data, force=True)
            else:
                self.system_message_emitted.emit("[麦克风] 已关闭")
        except Exception as exc:
            self.system_message_emitted.emit(f"[麦克风] 关闭错误: {exc}")

    def start_ptt_mode(self) -> None:
        if self.companion._ptt_mode_active:
            return
        ptt_vk = VK_T
        if self.companion.runtime:
            ptt_vk_cfg = getattr(self.companion.runtime.config.companion, "ptt_key", None)
            if ptt_vk_cfg and isinstance(ptt_vk_cfg, int):
                ptt_vk = ptt_vk_cfg
        self.companion._ptt_key_hook = KeyboardHookManager(ptt_key=ptt_vk)
        self.companion._ptt_key_hook.signals.ptt_pressed.connect(
            lambda _vk: self.companion.ptt_press_sig.emit()
        )
        self.companion._ptt_key_hook.signals.ptt_released.connect(
            lambda _vk: self.companion.ptt_release_sig.emit()
        )
        self.companion._ptt_key_hook.install()
        self.companion._ptt_mode_active = True
        self.system_message_emitted.emit("[PTT] 按键交谈模式已启动 (按住 T 键说话)")

    def stop_ptt_mode(self) -> None:
        if not self.companion._ptt_mode_active:
            return
        if self.companion._ptt_key_hook:
            self.companion._ptt_key_hook.uninstall()
            self.companion._ptt_key_hook = None
        self.companion._ptt_mode_active = False

    def handle_ptt_pressed(self) -> None:
        if self.companion.is_ptt_recording or not self.companion._ptt_mode_active:
            return
        if self.companion.voice_engine.is_pipeline_busy():
            self.companion.voice_engine.interrupt_response()
        self.companion.is_ptt_recording = True
        try:
            self.companion.mic = MicCapture(silence_duration=60.0, max_record_duration=120.0)
            self.companion.mic.start(
                on_speech_result=lambda pcm: None,
                mode="continuous",
                on_speech_start=None,
            )
        except Exception:
            try:
                self.companion.mic = MicCapture(silence_duration=60.0, max_record_duration=120.0)
                self.companion.mic.start(on_speech_result=lambda pcm: None, mode="vad")
            except Exception as exc:
                self.system_message_emitted.emit(f"[PTT] 麦克风启动失败: {exc}")
                self.companion.is_ptt_recording = False
                return
        self.status_changed.emit("● 聆听中...")
        self.system_message_emitted.emit("🎙️ 正在倾听中，请说话...松开按键结束对讲✨")

    def handle_ptt_released(self) -> None:
        if not self.companion.is_ptt_recording:
            return
        self.companion.is_ptt_recording = False
        pcm_bytes = b""
        if self.companion.mic:
            try:
                pcm_bytes = self.companion.mic.get_and_clear_buffer() or b""
                self.companion.mic.stop()
            except Exception:
                pass
            self.companion.mic = None
        self.status_changed.emit("● 识别中...")
        if pcm_bytes and len(pcm_bytes) >= 16000 * 0.3 * 2:
            threading.Thread(
                target=lambda: self.handle_speech_detected(pcm_bytes, force=True),
                daemon=True,
            ).start()
        else:
            self.system_message_emitted.emit("[PTT] 没有检测到有效语音")
            self.status_changed.emit("ready")

    def handle_speech_detected(self, pcm_bytes: bytes, force: bool = False) -> None:
        self.companion.dialogue_engine.handle_speech_audio(pcm_bytes, force=force)

    def handle_speech_start(self) -> None:
        # Continuous microphone mode must not interrupt Elaina's reply. The only
        # intentional interruption path is push-to-talk (T), handled above.
        return

    def maybe_resume_after_reply(self) -> None:
        if not self.companion._mic_suspended_for_reply:
            return
        self.companion._pending_mic_resume = True
        if self.companion.voice_engine.is_pipeline_busy():
            return
        self.companion._pending_mic_resume = False
        self.resume()
