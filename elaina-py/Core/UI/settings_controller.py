# -*- coding: utf-8 -*-
from __future__ import annotations

from PySide6.QtWidgets import QMenu

from Main.utils import PROJ
from UI.dialogs import LorebookManagerDialog, MemoryCleanupDialog


class SettingsController:
    """Builds and handles the companion settings/debug menu."""

    def __init__(self, companion) -> None:
        self.companion = companion

    def show_menu(self) -> None:
        menu = QMenu(self.companion)
        menu.setStyleSheet(self._menu_stylesheet())

        main_settings = menu.addAction("⚙️ 偏好设置 (Settings)")
        main_settings.triggered.connect(self.open_settings_dialog)

        menu.addSeparator()

        scale_menu = menu.addMenu("偏好缩放")
        scale_menu.setStyleSheet(menu.styleSheet())
        scale_menu.addAction("0.8x 迷你").triggered.connect(lambda: self.adjust_scale(0.8))
        scale_menu.addAction("1.0x 标准").triggered.connect(lambda: self.adjust_scale(1.0))
        scale_menu.addAction("1.2x 大号").triggered.connect(lambda: self.adjust_scale(1.2))
        scale_menu.addAction("1.5x 超大").triggered.connect(lambda: self.adjust_scale(1.5))

        menu.addSeparator()

        state_menu = menu.addMenu("调控状态 (Debug)")
        state_menu.setStyleSheet(menu.styleSheet())

        intimacy_menu = state_menu.addMenu("设定亲密度")
        intimacy_menu.setStyleSheet(menu.styleSheet())
        intimacy_menu.addAction("10 (冷淡疏离)").triggered.connect(
            lambda: self.force_intimacy(10.0, "polite_cold")
        )
        intimacy_menu.addAction("35 (日常毒舌)").triggered.connect(
            lambda: self.force_intimacy(35.0, "normal")
        )
        intimacy_menu.addAction("65 (温柔同伴)").triggered.connect(
            lambda: self.force_intimacy(65.0, "friendly")
        )
        intimacy_menu.addAction("90 (甜度拉满)").triggered.connect(
            lambda: self.force_intimacy(90.0, "cherished")
        )

        mood_menu = state_menu.addMenu("设定心情")
        mood_menu.setStyleSheet(menu.styleSheet())
        for mood, label in [
            ("Normal", "Normal (普通)"),
            ("Happy", "Happy (开心)"),
            ("Teasing", "Teasing (调戏)"),
            ("Sulking", "Sulking (生闷气)"),
            ("Proud", "Proud (得意)"),
        ]:
            mood_menu.addAction(label).triggered.connect(lambda checked=False, m=mood: self.force_mood(m))

        menu.addSeparator()

        wardrobe_action = menu.addAction("👗 衣柜/切换皮肤 (Wardrobe)")
        wardrobe_action.triggered.connect(self.open_wardrobe_dialog)

        lore_action = menu.addAction("📖 世界书设定 (Lorebook)")
        lore_action.triggered.connect(self.open_lorebook_dialog)

        cleanup_action = menu.addAction("🧠 记忆库管理与清理 (Memory)")
        cleanup_action.triggered.connect(self.open_memory_cleanup_dialog)

        button = self.companion.toolbar.settings_btn
        menu.exec(self.companion.toolbar.mapToGlobal(button.geometry().bottomLeft()))

    def adjust_scale(self, factor: float) -> None:
        self.companion.resize(int(360 * factor), int(460 * factor))
        self.companion.window_controller.layout_widgets()

    def open_settings_dialog(self) -> None:
        from UI.dialogs.settings_dialog import SettingsDialog

        env_path = PROJ / ".env"
        config_dir = PROJ / "Config"
        if not config_dir.exists():
            config_dir = PROJ / "Startup" / "config"

        dialog = SettingsDialog(self.companion.runtime.config, env_path, config_dir, self.companion)
        dialog.settings_saved_sig.connect(self.companion._on_settings_saved)
        dialog.exec()

    def open_wardrobe_dialog(self) -> None:
        from PySide6.QtWidgets import QFileDialog
        from pathlib import Path
        from Loader.config_loader import save_runtime_config
        
        if not self.companion.runtime:
            self.companion._add_system("[错误] 运行时未就绪，无法打开衣柜")
            return
            
        models_dir = PROJ / "Models"
        start_dir = models_dir / "Elaina" / "Clothing"
        if not start_dir.exists():
            start_dir = models_dir
            
        file_path, _ = QFileDialog.getOpenFileName(
            self.companion,
            "👗 选择皮肤/Live2D模型 (Wardrobe)",
            str(start_dir),
            "Live2D Models (*.model3.json *.psd *.moc3);;All Files (*)"
        )
        if file_path:
            selected_path = Path(file_path)
            elaina_dir = models_dir / "Elaina"
            
            try:
                rel = selected_path.relative_to(elaina_dir)
                skin_val = str(rel).replace("\\", "/")
            except ValueError:
                try:
                    rel = selected_path.relative_to(models_dir)
                    skin_val = str(rel).replace("\\", "/")
                except ValueError:
                    skin_val = str(selected_path).replace("\\", "/")
                    
            try:
                config = self.companion.runtime.config
                config.companion.skin = skin_val
                
                config_dir = PROJ / "Config"
                if not config_dir.exists():
                    config_dir = PROJ / "Startup" / "config"
                
                save_runtime_config(config_dir, config)
                self.companion.runtime_reloader.apply_settings_saved()
                self.companion._add_system(f"[系统] 衣柜皮肤更换成功，已应用新装扮: {selected_path.name}")
            except Exception as e:
                self.companion._add_system(f"[错误] 更换皮肤失败: {e}")

    def open_lorebook_dialog(self) -> None:
        if not self.companion.runtime:
            self.companion._add_system("[错误] 运行时未就绪，无法打开世界书")
            return
        try:
            repo = self.companion.runtime.task_router.reasoner.memory_service.repo
            dialog = LorebookManagerDialog(repo, self.companion)
            dialog.exec()
        except Exception as exc:
            self.companion._add_system(f"[错误] 打开世界书失败: {exc}")

    def open_memory_cleanup_dialog(self) -> None:
        if not self.companion.runtime:
            self.companion._add_system("[错误] 运行时未就绪，无法清理记忆库")
            return
        try:
            repo = self.companion.runtime.task_router.reasoner.memory_service.repo
            dialog = MemoryCleanupDialog(repo, self.companion)
            dialog.exec()
        except Exception as exc:
            self.companion._add_system(f"[错误] 打开记忆库清理失败: {exc}")


    def force_intimacy(self, value: float, level_desc: str) -> None:
        if not self.companion.runtime:
            self.companion._add_system("[错误] 运行时未就绪，无法修改亲密度")
            return
        try:
            repo = self.companion.runtime.task_router.reasoner.memory_service.repo
            repo.set_character_state("intimacy", val_text=level_desc, val_num=value)
            self.companion.mood_updated_sig.emit(self.companion.current_mood, value)
        except Exception as exc:
            self.companion._add_system(f"[错误] 调控亲密度失败: {exc}")

    def force_mood(self, mood: str) -> None:
        if not self.companion.runtime:
            self.companion._add_system("[错误] 运行时未就绪，无法修改心情")
            return
        try:
            repo = self.companion.runtime.task_router.reasoner.memory_service.repo
            repo.set_character_state("mood", val_text=mood, val_num=0.0)
            self.companion.mood_updated_sig.emit(mood, self.companion.current_intimacy)
        except Exception as exc:
            self.companion._add_system(f"[错误] 调控心情失败: {exc}")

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
