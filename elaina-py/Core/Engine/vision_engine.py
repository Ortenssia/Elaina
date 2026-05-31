# -*- coding: utf-8 -*-
from __future__ import annotations

import tempfile
import threading
import time
from pathlib import Path
import re

from PySide6.QtCore import QObject, QPoint, Signal
from PySide6.QtGui import QGuiApplication
from PySide6.QtWidgets import QApplication, QMenu

REMINDER_PATTERN = re.compile(r"\[REMINDER:\s*([^|\]]+)\s*\|\s*([^\]]+)\]")


class VisionEngine(QObject):
    vision_summary_ready = Signal(str)
    reply_ready = Signal(str)
    system_message_emitted = Signal(str)
    status_changed = Signal(str)
    send_enabled_sig = Signal(bool)
    vision_enabled_sig = Signal(bool)

    def __init__(self, parent_companion):
        super().__init__(parent_companion)
        self.companion = parent_companion

    def show_capture_menu(self) -> None:
        menu = QMenu(self.companion)
        menu.setStyleSheet("""
            QMenu {
                background-color: #1a1a2e;
                color: #e0e0e0;
                border: 1px solid rgba(255, 255, 255, 0.15);
                border-radius: 6px;
                padding: 4px;
            }
            QMenu::item:selected {
                background-color: #e94560;
                color: white;
            }
        """)

        hide_opt = menu.addAction("📷 抓拍桌面 (隐藏桌宠)")
        hide_opt.triggered.connect(lambda: self.handle_screen_question(hide_character=True))

        show_opt = menu.addAction("👥 抓拍桌面 (包含桌宠)")
        show_opt.triggered.connect(lambda: self.handle_screen_question(hide_character=False))

        button = self.companion.toolbar.vision_btn
        pos = button.mapToGlobal(QPoint(0, 0))
        menu.exec(QPoint(pos.x() - 40, pos.y() - 65))

    def toggle_auto_watch(self, checked: bool) -> None:
        if checked:
            interval_mins = getattr(self.companion.runtime.config.companion.roast, "interval_minutes", 5)
            self.companion.auto_watch_timer.setInterval(interval_mins * 60 * 1000)
            self.companion.auto_watch_timer.start()
            self.system_message_emitted.emit(
                f"[自动围观] 已开启，伊蕾娜将每隔 {interval_mins} 分钟观察您的屏幕。"
            )
        else:
            self.companion.auto_watch_timer.stop()
            self.system_message_emitted.emit("[自动围观] 已关闭。")
        self.companion.tray_watch_action.setChecked(checked)

    def handle_screen_question(self, hide_character: bool = True) -> None:
        user_input = self.companion.input_bar.input_entry.text().strip()
        question = user_input if user_input else "请帮我分析一下当前屏幕上的内容。"
        self.companion.input_bar.input_entry.clear()

        self.system_message_emitted.emit("[视觉] 正在截取屏幕并分析...")
        self.status_changed.emit("processing")
        self.send_enabled_sig.emit(False)
        self.vision_enabled_sig.emit(False)

        if hide_character:
            self.companion.hide()
            self.companion.bubble.hide()
            QApplication.processEvents()
            time.sleep(0.3)

        try:
            screenshot_path = self._capture_screen("screenshot.png")
        except Exception as exc:
            self.system_message_emitted.emit(f"[视觉] 截图失败: {exc}")
            self.companion.show()
            self.status_changed.emit("ready")
            self.send_enabled_sig.emit(True)
            self.vision_enabled_sig.emit(True)
            return

        self.companion.show()
        QApplication.processEvents()
        self.companion._add_message("You (截图提问)", question)

        threading.Thread(
            target=self._process_capture_question,
            args=(user_input, question, screenshot_path),
            daemon=True,
        ).start()

    def handle_auto_watch_tick(self) -> None:
        if not self.companion.runtime:
            return
        if self.companion.voice_engine.is_pipeline_busy() or not self.companion._hover_reaction_allowed():
            print("[Auto Watch] Pipeline busy or user interacting, skipping roast.")
            return

        self.companion.hide()
        self.companion.bubble.hide()
        QApplication.processEvents()
        time.sleep(0.25)

        try:
            screenshot_path = self._capture_screen("auto_watch.png")
        except Exception as exc:
            self.system_message_emitted.emit(f"[自动围观] 截图失败: {exc}")
            self.companion.show()
            return

        self.companion.show()
        QApplication.processEvents()

        threading.Thread(
            target=self._process_auto_watch,
            args=(screenshot_path,),
            daemon=True,
        ).start()

    def _process_auto_watch(self, screenshot_path: Path) -> None:
        try:
            def callback(new_mood, new_intimacy, new_lore=None):
                self.companion.mood_updated_sig.emit(new_mood, new_intimacy)
                if new_lore:
                    self.companion.new_lore_detected_sig.emit(new_lore)

            roast_cfg = self.companion.runtime.config.companion.roast
            style_prompts = {
                "sarcastic": "请用极其犀利、傲慢、毒舌且有些冷酷的傲娇语气来吐槽我。",
                "gentle": "请用温柔、体贴、关心且体谅我的语气来对我说些暖心的话。",
                "normal": "请用平常、自然、冷静旁观且带有淡淡幽默的口吻来评论我。",
            }
            style_prompt = style_prompts.get(roast_cfg.style, style_prompts["sarcastic"])

            length_prompts = {
                "short": "请只用一句话（15字以内）极其精炼地表达。",
                "medium": "请用一到两句话（30-50字）适度表达。",
                "long": "请用一整段详细的话（100字左右）展开点评和抒发看法。",
            }
            length_prompt = length_prompts.get(roast_cfg.length, length_prompts["medium"])

            user_text = f"请看一眼我的屏幕，我正在干什么？结合当前的画面内容，{style_prompt}{length_prompt}"
            result = self.companion.runtime.chat_with_vision(
                user_text=user_text,
                vision_request="分析桌面内容",
                image_paths=[screenshot_path],
                on_consolidated_cb=callback,
            )
            if result.vision_summary:
                self.system_message_emitted.emit(f"[悄悄观察] {result.vision_summary}")

            self.reply_ready.emit(result.zh_text)

            if self.companion.voice_enabled and (
                result.ja_text.strip() or result.zh_text.strip()
            ):
                self.status_changed.emit("● 语音合成中...")
                wav = self.companion.voice_engine.synthesize_tts(
                    result.ja_text, result.zh_text, mood=self.companion.current_mood
                )
                if wav and (wav.endswith(".wav") or wav.endswith(".mp3")):
                    self.companion.play_audio_sig.emit(wav)
        except Exception as exc:
            self.system_message_emitted.emit(f"[自动围观错误] {exc}")
        finally:
            self.status_changed.emit("ready")

    def _capture_screen(self, filename: str) -> Path:
        screen = QGuiApplication.primaryScreen()
        if not screen:
            raise RuntimeError("无法获取主屏幕")
        pixmap = screen.grabWindow(0)
        temp_dir = Path(tempfile.gettempdir()) / "elaina_vision"
        temp_dir.mkdir(parents=True, exist_ok=True)
        screenshot_path = temp_dir / filename
        pixmap.save(str(screenshot_path), "PNG")
        return screenshot_path

    def _process_capture_question(
        self, user_input: str, question: str, screenshot_path: Path
    ) -> None:
        try:
            def callback(new_mood, new_intimacy, new_lore=None):
                self.companion.mood_updated_sig.emit(new_mood, new_intimacy)
                if new_lore:
                    self.companion.new_lore_detected_sig.emit(new_lore)

            result = self.companion.runtime.chat_with_vision(
                user_text="请结合视觉摘要回答用户意图。" if not user_input else user_input,
                vision_request=question,
                image_paths=[screenshot_path],
                on_consolidated_cb=callback,
            )

            if result.vision_summary:
                self.system_message_emitted.emit(f"[视觉摘要] {result.vision_summary}")

            zh_clean = self.companion._check_and_register_reminder(result.zh_text)
            ja_clean = REMINDER_PATTERN.sub("", result.ja_text).strip()

            self.reply_ready.emit(zh_clean)

            if self.companion.voice_enabled and (ja_clean.strip() or zh_clean.strip()):
                self.status_changed.emit("● 语音合成中...")
                wav = self.companion.voice_engine.synthesize_tts(
                    ja_clean, zh_clean, mood=self.companion.current_mood
                )
                if wav and (wav.endswith(".wav") or wav.endswith(".mp3")):
                    self.companion.play_audio_sig.emit(wav)
                else:
                    print("[TTS] Vision reply synthesis skipped or failed.")
        except Exception as exc:
            self.system_message_emitted.emit(f"[视觉分析错误] {exc}")
        finally:
            next_status = "listening" if self.companion.mic_active else "ready"
            self.status_changed.emit(next_status)
            self.send_enabled_sig.emit(True)
            self.vision_enabled_sig.emit(True)
