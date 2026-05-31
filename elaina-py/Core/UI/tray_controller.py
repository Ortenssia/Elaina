# -*- coding: utf-8 -*-
from __future__ import annotations

from PySide6.QtGui import QIcon
from PySide6.QtWidgets import QMenu, QStyle, QSystemTrayIcon

from Main.utils import PROJ


class TrayController:
    """Owns the system tray icon, menu, and tray-to-toolbar actions."""

    def __init__(self, companion) -> None:
        self.companion = companion
        self.tray = QSystemTrayIcon(companion)
        self.mic_action = None
        self.voice_action = None
        self.watch_action = None
        self.setup()

    def setup(self) -> None:
        icon_candidates = [
            PROJ / "Tool" / "build" / "assets" / "Elaina.ico",
            PROJ / "Elaina.ico",
        ]
        ico_path = next((path for path in icon_candidates if path.exists()), None)
        if ico_path:
            self.tray.setIcon(QIcon(str(ico_path)))
        else:
            icon = self.companion.style().standardIcon(QStyle.StandardPixmap.SP_ComputerIcon)
            self.tray.setIcon(icon)

        tray_menu = QMenu(self.companion)
        tray_menu.setStyleSheet(self._menu_stylesheet())

        show_action = tray_menu.addAction("显示 / 隐藏")
        show_action.triggered.connect(self.toggle_visibility)

        tray_menu.addSeparator()

        self.mic_action = tray_menu.addAction("开启麦克风")
        self.mic_action.setCheckable(True)
        self.mic_action.triggered.connect(self.toggle_mic)

        self.voice_action = tray_menu.addAction("开启语音")
        self.voice_action.setCheckable(True)
        self.voice_action.triggered.connect(self.toggle_voice)

        self.watch_action = tray_menu.addAction("开启自动围观")
        self.watch_action.setCheckable(True)
        self.watch_action.triggered.connect(self.toggle_watch)

        tray_menu.addSeparator()

        engine_menu = tray_menu.addMenu("切换语音引擎")
        engine_menu.setStyleSheet(tray_menu.styleSheet())
        label_map = {
            "cosyvoice": "CosyVoice",
            "gpt-sovits-v2proplus": "GPT-SoVITS-V2ProPlus",
            "gpt-sovits-v4": "GPT-SoVITS-V4",
            "style-bert-vits2-extra": "Style-Bert-VITS2-EXTRA",
            "aliyun": "Aliyun",
        }
        save_map = {
            "CosyVoice": "cosyvoice",
            "GPT-SoVITS-V2ProPlus": "gpt-sovits-v2proplus",
            "GPT-SoVITS-V4": "gpt-sovits-v4",
            "Style-Bert-VITS2-EXTRA": "style-bert-vits2-extra",
            "Aliyun": "aliyun"
        }
        for engine in self._discover_engines():
            label = label_map.get(engine.lower(), engine)
            action = engine_menu.addAction(label)
            action.triggered.connect(
                lambda checked=False, e=engine: self._change_tts_provider(save_map.get(e, e.lower()))
            )

        tray_menu.addSeparator()

        settings_action = tray_menu.addAction("⚙️ 偏好设置 (Settings)")
        settings_action.triggered.connect(lambda: self.companion.settings_controller.open_settings_dialog())

        wardrobe_action = tray_menu.addAction("👗 衣柜/切换皮肤 (Wardrobe)")
        wardrobe_action.triggered.connect(lambda: self.companion.settings_controller.open_wardrobe_dialog())

        lore_action = tray_menu.addAction("📖 世界书设定 (Lorebook)")
        lore_action.triggered.connect(lambda: self.companion.settings_controller.open_lorebook_dialog())

        cleanup_action = tray_menu.addAction("🧠 记忆库管理与清理 (Memory)")
        cleanup_action.triggered.connect(lambda: self.companion.settings_controller.open_memory_cleanup_dialog())

        tray_menu.addSeparator()

        exit_action = tray_menu.addAction("退出")
        exit_action.triggered.connect(self.companion._exit_app)

        self.tray.setContextMenu(tray_menu)
        self.tray.activated.connect(self.on_activated)
        self.tray.setToolTip("Elaina")
        self.tray.show()

    def hide(self) -> None:
        self.tray.hide()

    def toggle_visibility(self) -> None:
        if self.companion.isVisible():
            self.companion.hide()
            self.companion.bubble.hide()
        else:
            self.companion.show()
            self.companion.raise_()
            self.companion.activateWindow()

    def on_activated(self, reason) -> None:
        if reason == QSystemTrayIcon.ActivationReason.DoubleClick:
            self.toggle_visibility()

    def toggle_mic(self, checked: bool) -> None:
        self.companion.toolbar.mic_btn.setChecked(checked)

    def toggle_voice(self, checked: bool) -> None:
        self.companion.toolbar.voice_btn.setChecked(checked)

    def toggle_watch(self, checked: bool) -> None:
        self.companion.toolbar.watch_btn.setChecked(checked)

    def _change_tts_provider(self, provider: str) -> None:
        if not self.companion.runtime:
            return
        self.companion.voice_engine.set_tts_provider(provider)
        
        # Save persistently
        from Loader.config_loader import save_runtime_config
        try:
            config_dir = PROJ / "Config"
            if not config_dir.exists():
                config_dir = PROJ / "Startup" / "config"
            save_runtime_config(config_dir, self.companion.runtime.config)
            self.companion._add_system(f"[系统] 已成功切换并保存语音引擎为: {provider.upper()}")
        except Exception as e:
            self.companion._add_system(f"[错误] 保存语音引擎配置失败: {e}")

    def _discover_engines(self) -> list[str]:
        return ["CosyVoice", "GPT-SoVITS-V2ProPlus", "GPT-SoVITS-V4", "Style-Bert-VITS2-EXTRA", "Aliyun"]


    @staticmethod
    def _menu_stylesheet() -> str:
        return """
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
        """
