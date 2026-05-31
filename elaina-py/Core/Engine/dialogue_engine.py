# -*- coding: utf-8 -*-
from __future__ import annotations

import os
import re
import threading
from urllib.parse import unquote

from PySide6.QtCore import QObject
from PySide6.QtWidgets import QApplication


class DialogueEngine(QObject):
    """Desktop dialogue orchestration for text and speech input."""

    def __init__(self, parent_companion):
        super().__init__(parent_companion)
        self.companion = parent_companion

    def handle_text_input(self) -> None:
        user_input = self.companion.input_bar.input_entry.text().strip()
        if not user_input:
            return

        self.companion.input_bar.input_entry.clear()
        self.companion._add_message("You", user_input)
        self.companion._update_status_pill("thinking")
        self.companion.input_bar.send_btn.setEnabled(False)

        threading.Thread(
            target=self.handle_text_prompt,
            args=(user_input,),
            daemon=True,
        ).start()

    def handle_text_prompt(self, user_input: str) -> None:
        try:
            if user_input == "/exit":
                QApplication.quit()
                return

            self._run_reply_stream(
                user_prompt=user_input,
                error_prefix="[错误]",
                play_filler=True,
            )
        except Exception as exc:
            self.companion.add_system_sig.emit(f"[错误] {exc}")
            self.companion._stream_finished = True
            self.companion.set_send_enabled_sig.emit(True)
        finally:
            self._set_idle_status_if_audio_done()

    def handle_speech_audio(self, pcm_bytes: bytes, force: bool = False) -> None:
        if (
            (not self.companion.mic_active and not force)
            or self.companion._mic_processing
            or not pcm_bytes
        ):
            return

        self.companion._mic_processing = True
        if not force:
            self.companion.auditory_engine.suspend()
        self.companion.status_sig.emit("● 识别中...")

        threading.Thread(
            target=self._process_speech_worker,
            args=(pcm_bytes, force),
            daemon=True,
        ).start()

    def _process_speech_worker(self, pcm_bytes: bytes, force: bool = False) -> None:
        try:
            asr_text = self._normalize_asr_text(
                self.companion.runtime.task_router.asr.transcribe_bytes(pcm_bytes)
            )
            if not asr_text.strip():
                self.companion.add_system_sig.emit("[麦克风] 没有识别到有效语音")
                self._set_idle_status()
                return
            if self._is_asr_error_text(asr_text):
                self.companion.add_system_sig.emit(asr_text)
                self._set_idle_status()
                return
            if self._is_asr_noise_text(asr_text, force=force):
                self.companion.add_system_sig.emit(f"[麦克风] 已忽略疑似误识别: {asr_text}")
                self._set_idle_status()
                return

            self.companion.add_system_sig.emit(f"[听到你说] {asr_text}")
            self.companion.add_message_sig.emit("You (语音)", asr_text)
            self._prime_visual_reaction(asr_text)

            fast_match = self.companion.fast_reply_mgr.get_fast_reply(asr_text)
            if fast_match:
                zh_text, ja_text, audio_path = fast_match
                self.companion.display_reply_sig.emit(zh_text)
                if self.companion.voice_enabled and (ja_text.strip() or zh_text.strip()):
                    if audio_path and os.path.exists(audio_path):
                        self.companion.play_queue.put((audio_path, ja_text))
                    else:
                        self.companion.tts_queue.put(ja_text)
                return

            self._run_reply_stream(
                user_prompt=asr_text,
                error_prefix="[语音处理错误]",
                play_filler=False,
            )
        except Exception as exc:
            self.companion.add_system_sig.emit(f"[语音处理错误] {exc}")
            self.companion._stream_finished = True
        finally:
            self.companion._mic_processing = False
            if self.companion._mic_suspended_for_reply:
                self.companion.auditory_engine.maybe_resume_after_reply()
            elif self.companion.tts_queue.empty() and self.companion.play_queue.empty():
                self._set_idle_status()

    def _run_reply_stream(
        self,
        user_prompt: str,
        error_prefix: str,
        play_filler: bool,
    ) -> None:
        try:
            self.companion.voice_engine.interrupt_response()
            self._reset_stream_state()
            self._prime_visual_reaction(user_prompt)

            self.companion.start_reply_stream_sig.emit(360, False)
            self.companion.status_sig.emit("● 思考中...")
            if play_filler:
                self.companion.voice_engine.play_random_filler()

            stream = self.companion.runtime.task_router.reasoner.reply_bilingual_stream(
                user_prompt=user_prompt,
                on_consolidated_cb=self._on_consolidated,
            )
            for item in stream:
                if self.companion._generation_interrupted:
                    break

                if item["type"] == "zh_token":
                    self.companion.zh_token_sig.emit(item["text"])
                elif item["type"] == "ja_sentence":
                    self.companion.ja_sentence_sig.emit(item["text"])
                elif item["type"] == "mood":
                    self.companion.mood_updated_sig.emit(item["text"], self.companion.current_intimacy)

            self.companion.stream_finished_sig.emit()
        except Exception as exc:
            self.companion.add_system_sig.emit(f"{error_prefix} {exc}")
            self.companion._stream_finished = True
            self.companion.fade_bubble_sig.emit()
            self.companion.set_send_enabled_sig.emit(True)
            raise

    def _reset_stream_state(self) -> None:
        self.companion._generation_interrupted = False
        self.companion.play_stop_event.clear()
        self.companion._stream_finished = False
        self.companion._stream_zh_accumulated = ""
        self.companion._stream_ja_accumulated = ""
        self.companion._stream_zh_sent_idx = 0
        self.companion._stream_ja_sent_in_realtime = False

    def _on_consolidated(self, new_mood, new_intimacy, new_lore=None) -> None:
        self.companion.mood_updated_sig.emit(new_mood, new_intimacy)
        if new_lore:
            self.companion.new_lore_detected_sig.emit(new_lore)

    def _set_idle_status_if_audio_done(self) -> None:
        if self.companion.tts_queue.empty() and self.companion.play_queue.empty():
            self._set_idle_status()

    def _set_idle_status(self) -> None:
        self.companion.status_sig.emit(
            "listening" if self.companion.mic_active else "ready"
        )

    @staticmethod
    def _is_asr_error_text(text: str) -> bool:
        stripped = text.strip()
        if stripped.startswith("[") and stripped.endswith("]"):
            return False
        markers = ("ASR", "WAV", "音频", "读取", "请求异常", "错误", "不可用")
        return any(marker in stripped for marker in markers)

    @staticmethod
    def _normalize_asr_text(text: str) -> str:
        stripped = (text or "").strip()
        if re.search(r"%[0-9A-Fa-f]{2}", stripped):
            decoded = unquote(stripped)
            if decoded.strip():
                stripped = decoded.strip()
        return stripped

    @staticmethod
    def _is_asr_noise_text(text: str, force: bool = False) -> bool:
        if force:
            return False
        normalized = re.sub(
            r"[\s\.,!?;:'\"`~，。！？、…・「」『』（）()\[\]{}<>《》【】]+",
            "",
            text,
        ).lower()
        if re.fullmatch(r"(嗯|唔|呃|额|啊|哦|喔|哎|诶|呐)+", normalized):
            return True
        return normalized in {
            "stop",
            "stopped",
            "嗯",
            "嗯嗯",
            "嗯哼",
            "唔",
            "呃",
            "额",
            "啊",
            "哦",
            "喔",
            "哎",
            "诶",
            "呐",
            "um",
            "uh",
            "uhh",
            "hmm",
            "hm",
            "mm",
            "mhm",
            "ん",
            "うん",
            "え",
            "ええ",
            "あ",
            "ストップ",
            "すとっぷ",
            "停止",
            "停",
            "结束",
            "中止",
        }

    def _prime_visual_reaction(self, text: str) -> None:
        mood = self._infer_reaction_mood(text)
        if not mood:
            return
        try:
            l2d = self.companion.l2d
            if hasattr(l2d, "set_transient_expression"):
                l2d.set_transient_expression(mood, duration=1.8)
            l2d.play_random_motion("Tap" if mood in ("Happy", "Teasing", "Proud") else "Flick")
        except Exception:
            pass

    @staticmethod
    def _infer_reaction_mood(text: str) -> str:
        lowered = (text or "").lower()
        if any(word in lowered for word in ("笨", "蠢", "讨厌", "烦", "生气", "闭嘴", "吵", "坏", "气死")):
            return "Sulking"
        if any(word in lowered for word in ("可爱", "漂亮", "喜欢", "爱你", "夸", "厉害", "真棒", "好看")):
            return "Proud"
        if any(word in lowered for word in ("哈哈", "笑死", "好玩", "开心", "高兴", "嘿嘿", "嘻嘻")):
            return "Happy"
        if any(word in lowered for word in ("?", "？", "为什么", "怎么", "真的假的", "不会吧")):
            return "Teasing"
        return ""
