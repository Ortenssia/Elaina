# -*- coding: utf-8 -*-
from __future__ import annotations

from Loader.bootstrap import build_runtime


class RuntimeReloader:
    """Applies saved settings to the live companion runtime."""

    def __init__(self, companion, model_path_resolver) -> None:
        self.companion = companion
        self.model_path_resolver = model_path_resolver

    def apply_settings_saved(self) -> None:
        c = self.companion
        c._add_system("[系统] 配置已保存，正在重载大模型和 API...")
        c.runtime = build_runtime()

        # Pre-warm local ASR model in background thread after settings reload
        import threading
        def pre_warm_asr():
            try:
                if c.runtime and c.runtime.task_router and c.runtime.task_router.asr:
                    c.runtime.task_router.asr._load_model()
                    print("[ASR Pre-warm] Local ASR model pre-warmed successfully!")
            except Exception as e:
                print(f"[ASR Pre-warm] Failed to pre-warm ASR model: {e}")
        threading.Thread(target=pre_warm_asr, daemon=True).start()

        c.voice_engine.set_tts_provider(c.runtime.config.tts_primary.provider)
        self._reload_microphone_if_active()
        self._reload_auto_watch_timer_if_active()
        self._reload_live2d_skin()

        c._add_system("[系统] 引擎与桌宠偏好设置重载完毕！")

    def _reload_microphone_if_active(self) -> None:
        c = self.companion
        if not c.mic_active:
            return

        c._add_system("[系统] 正在应用新的麦克风接收配置...")
        c.auditory_engine.stop_mic()
        c.auditory_engine.start_mic()

    def _reload_auto_watch_timer_if_active(self) -> None:
        c = self.companion
        if not c.auto_watch_timer.isActive():
            return

        interval_mins = getattr(c.runtime.config.companion.roast, "interval_minutes", 5)
        c.auto_watch_timer.setInterval(interval_mins * 60 * 1000)
        c._add_system(f"[系统] 自动围观时间间隔已调整为 {interval_mins} 分钟。")

    def _reload_live2d_skin(self) -> None:
        c = self.companion
        skin_path = self.model_path_resolver.resolve(c.runtime)
        c._add_system(f"[系统] 正在应用皮肤服装: {skin_path.stem}...")
        c.l2d.load_model(str(skin_path))
