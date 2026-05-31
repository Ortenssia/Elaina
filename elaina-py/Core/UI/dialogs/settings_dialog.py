# -*- coding: utf-8 -*-
from __future__ import annotations

import json
import os
import urllib.request
import urllib.error
import threading
from pathlib import Path
from PySide6.QtCore import Qt, Signal, Slot
from PySide6.QtWidgets import (
    QDialog, QTabWidget, QWidget, QVBoxLayout, QHBoxLayout, QLabel, 
    QComboBox, QLineEdit, QCheckBox, QPushButton, QTableWidget, 
    QTableWidgetItem, QHeaderView, QMessageBox, QSpinBox, QDoubleSpinBox, 
    QFileDialog, QGroupBox, QGridLayout
)
from PySide6.QtGui import QFont, QColor
from Main.utils import PROJ


class SettingsDialog(QDialog):
    """Modern Settings Panel with Dynamic Provider Configuration, Cascading Model menus and Preferences."""
    settings_saved_sig = Signal()
    test_connection_done = Signal(bool, str, list)  # success, message, model_list

    def __init__(self, config, env_path, config_dir, parent=None):
        super().__init__(parent)
        self.config = config
        self.env_path = env_path
        self.config_dir = config_dir
        self.parent_win = parent

        self.setWindowTitle("⚙️ 偏好与模型管理 (Settings)")
        self.resize(650, 520)
        self.setWindowFlags(Qt.WindowType.Dialog | Qt.WindowType.WindowCloseButtonHint)

        # Copy data transactionally
        from Loader.config_loader import ProviderConfig
        self.providers = {
            name: ProviderConfig(
                base_url=p.base_url,
                api_key=p.api_key,
                timeout_seconds=p.timeout_seconds,
                max_tokens=p.max_tokens,
                temperature=p.temperature
            )
            for name, p in self.config.providers.items()
        }

        self.routes = {
            "reason_primary": {"provider": self.config.reason_primary.provider, "model": self.config.reason_primary.model},
            "reason_backup": {"provider": self.config.reason_backup.provider, "model": self.config.reason_backup.model},
            "vision_primary": {"provider": self.config.vision_primary.provider, "model": self.config.vision_primary.model},
            "asr_primary": {"provider": self.config.asr_primary.provider, "model": self.config.asr_primary.model},
            "tts_primary": {"provider": self.config.tts_primary.provider, "model": self.config.tts_primary.model},
        }

        c = self.config.companion
        self.companion_data = {
            "mic_mode": c.mic_mode,
            "tts_speech_mode": c.tts_speech_mode,
            "voice_thoughts": c.voice_thoughts,
            "interactive_mode": c.interactive_mode,
            "skin": c.skin,
            "alarm_sound": c.alarm_sound,
            "session_id": getattr(c, "session_id", "default"),
            "roast": {
                "interval_minutes": getattr(c.roast, "interval_minutes", 5),
                "style": getattr(c.roast, "style", "sarcastic"),
                "length": getattr(c.roast, "length", "medium")
            }
        }

        # Load models cache
        self.model_cache = self._load_model_cache()

        # Stylesheet matching HSL dark themes
        self.setStyleSheet("""
            QDialog {
                background-color: #1a1a2e;
                color: #ffffff;
                font-family: 'LXGW WenKai', 'Segoe UI', 'PingFang SC', sans-serif;
            }
            QLabel {
                color: #e0e0e0;
                font-family: 'LXGW WenKai', 'Segoe UI', 'PingFang SC', sans-serif;
                font-size: 9.5pt;
            }
            QLineEdit {
                background: rgba(15, 32, 67, 0.6);
                border: 1px solid rgba(255, 255, 255, 0.15);
                border-radius: 6px;
                color: #ffffff;
                padding: 6px;
                font-family: 'LXGW WenKai', 'Segoe UI', 'PingFang SC', sans-serif;
                font-size: 9.5pt;
            }
            QSpinBox, QDoubleSpinBox {
                background: rgba(15, 32, 67, 0.6);
                border: 1px solid rgba(255, 255, 255, 0.15);
                border-radius: 6px;
                color: #ffffff;
                padding: 5px;
                font-family: 'LXGW WenKai', 'Segoe UI', 'PingFang SC', sans-serif;
                font-size: 9.5pt;
            }
            QComboBox {
                background: rgba(15, 32, 67, 0.6);
                border: 1px solid rgba(255, 255, 255, 0.15);
                border-radius: 6px;
                color: #ffffff;
                padding: 5px;
                font-family: 'LXGW WenKai', 'Segoe UI', 'PingFang SC', sans-serif;
                font-size: 9.5pt;
            }
            QComboBox::drop-down {
                border: none;
            }
            QComboBox QAbstractItemView {
                background-color: #1a1a2e;
                color: #ffffff;
                selection-background-color: #e94560;
                selection-color: #ffffff;
                border: 1px solid rgba(255, 255, 255, 0.15);
            }
            QTableWidget {
                background: rgba(15, 32, 67, 0.4);
                border: 1px solid rgba(255, 255, 255, 0.15);
                border-radius: 6px;
                color: #ffffff;
                gridline-color: rgba(255, 255, 255, 0.1);
                font-family: 'LXGW WenKai', 'Segoe UI', 'PingFang SC', sans-serif;
                font-size: 9.5pt;
            }
            QTableWidget::item {
                padding: 6px;
            }
            QHeaderView::section {
                background-color: #0f2043;
                color: #ffffff;
                border: 1px solid rgba(255, 255, 255, 0.1);
                font-weight: bold;
                padding: 4px;
            }
            QPushButton {
                background: #e94560;
                color: #ffffff;
                border: none;
                border-radius: 6px;
                padding: 6px 16px;
                font-weight: bold;
                font-size: 9pt;
            }
            QPushButton:hover {
                background: #ff6b81;
            }
            QPushButton:disabled {
                background: rgba(15, 32, 67, 0.4);
                color: #888888;
            }
            QPushButton#btn_delete {
                background: #9e2a2b;
            }
            QPushButton#btn_delete:hover {
                background: #bd3a42;
            }
            QTabWidget::pane {
                border: 1px solid rgba(255, 255, 255, 0.18);
                border-radius: 6px;
                background: rgba(26, 26, 46, 0.5);
            }
            QTabBar::tab {
                background: rgba(255, 255, 255, 0.06);
                color: #b8c0d8;
                padding: 7px 13px;
                border-top-left-radius: 4px;
                border-top-right-radius: 4px;
            }
            QTabBar::tab:selected {
                background: rgba(255, 255, 255, 0.16);
                color: #ffffff;
                border-bottom: 2px solid #e94560;
            }
            QCheckBox {
                color: #e0e0e0;
                font-family: 'LXGW WenKai', 'Segoe UI', 'PingFang SC', sans-serif;
                font-size: 9.5pt;
            }
            QGroupBox {
                border: 1px solid rgba(255, 255, 255, 0.15);
                border-radius: 6px;
                margin-top: 10px;
                padding-top: 10px;
                font-weight: bold;
                color: #e0e0e0;
            }
            QGroupBox::title {
                subcontrol-origin: margin;
                subcontrol-position: top left;
                left: 10px;
                padding: 0 3px;
            }
        """)

        # Main Layout
        self.main_layout = QVBoxLayout(self)
        self.main_layout.setContentsMargins(15, 15, 15, 15)
        self.main_layout.setSpacing(12)

        # Tab Widget
        self.tabs = QTabWidget()
        self.main_layout.addWidget(self.tabs, stretch=1)

        # Setup Tabs
        self._setup_models_tab()
        self._setup_providers_tab()
        self._setup_preferences_tab()

        # Bottom Buttons
        bottom_layout = QHBoxLayout()
        bottom_layout.addStretch()

        self.save_btn = QPushButton("💾 保存设置 (Save)")
        self.save_btn.clicked.connect(self._save_all)
        bottom_layout.addWidget(self.save_btn)

        self.cancel_btn = QPushButton("❌ 取消 (Cancel)")
        self.cancel_btn.setStyleSheet("background: #0f2043; color: white;")
        self.cancel_btn.clicked.connect(self.reject)
        bottom_layout.addWidget(self.cancel_btn)

        self.main_layout.addLayout(bottom_layout)

        # Connect internal connection testing signal
        self.test_connection_done.connect(self._on_test_connection_done)

    # ---------- TAB 1: MODELS CONFIGURATION ----------
    def _setup_models_tab(self):
        tab = QWidget()
        layout = QVBoxLayout(tab)
        layout.setContentsMargins(15, 15, 15, 15)
        layout.setSpacing(12)

        desc = QLabel("💡 <b>模型联动配置</b>: 配置各模块的服务商及对应模型。当提供商的模型列表被更新时，下拉菜单将联动刷新。双击模型选择框可进行手动输入。")
        desc.setWordWrap(True)
        desc.setStyleSheet("color: #8892b0; font-size: 8.5pt;")
        layout.addWidget(desc)

        grid = QGridLayout()
        grid.setSpacing(10)
        grid.setColumnStretch(0, 3)
        grid.setColumnStretch(1, 4)
        grid.setColumnStretch(2, 5)

        # Headers
        grid.addWidget(QLabel("<b>模块角色 (Role)</b>"), 0, 0)
        grid.addWidget(QLabel("<b>提供商 (Provider)</b>"), 0, 1)
        grid.addWidget(QLabel("<b>模型名称 (Model)</b>"), 0, 2)

        roles = [
            ("reason_primary", "主思考模型 (Reason Primary)"),
            ("reason_backup", "备份思考模型 (Reason Backup)"),
            ("vision_primary", "视觉模型 (Vision Primary)"),
            ("asr_primary", "语音识别 (ASR Primary)"),
            ("tts_primary", "语音合成 (TTS Primary)"),
        ]

        self.prov_combos = {}
        self.model_combos = {}

        tts_display_map = {
            "cosyvoice": "CosyVoice",
            "gpt-sovits": "GPT-SoVITS-V2ProPlus",
            "gpt-sovits-v2proplus": "GPT-SoVITS-V2ProPlus",
            "gpt-sovits-v4": "GPT-SoVITS-V4",
            "style-bert-vits2-extra": "Style-Bert-VITS2-EXTRA",
            "style_bert_vits2": "Style-Bert-VITS2-EXTRA",
            "aliyun": "Aliyun"
        }

        for idx, (role, label_text) in enumerate(roles, start=1):
            lbl = QLabel(label_text)
            
            p_combo = QComboBox()
            if role == "tts_primary":
                p_combo.addItems(["CosyVoice", "GPT-SoVITS-V2ProPlus", "GPT-SoVITS-V4", "Style-Bert-VITS2-EXTRA", "Aliyun"])
            else:
                p_combo.addItems(sorted(self.providers.keys()))
            p_combo.currentTextChanged.connect(lambda txt, r=role: self._on_provider_changed(r, txt))
            self.prov_combos[role] = p_combo
            
            m_combo = QComboBox()
            m_combo.setEditable(True)
            m_combo.currentTextChanged.connect(lambda txt, r=role: self._on_model_changed(r, txt))
            self.model_combos[role] = m_combo
            
            grid.addWidget(lbl, idx, 0)
            grid.addWidget(p_combo, idx, 1)
            grid.addWidget(m_combo, idx, 2)

        layout.addLayout(grid)
        layout.addStretch()

        # Initialize combo box values
        for role, route in self.routes.items():
            p_combo = self.prov_combos[role]
            prov_val = route["provider"]
            if role == "tts_primary":
                display_name = tts_display_map.get(prov_val.lower().strip(), prov_val)
                p_combo.setCurrentText(display_name)
            else:
                if prov_val in self.providers:
                    p_combo.setCurrentText(prov_val)
                else:
                    p_combo.addItem(prov_val)
                    p_combo.setCurrentText(prov_val)
            
            self._update_model_dropdown(role)

        self.tabs.addTab(tab, "🤖 模型与路由配置")

    def _on_provider_changed(self, role: str, text: str):
        self.routes[role]["provider"] = text
        self._update_model_dropdown(role)
        self.routes[role]["model"] = self.model_combos[role].currentText()

    def _on_model_changed(self, role: str, text: str):
        self.routes[role]["model"] = text

    def _update_model_dropdown(self, role: str):
        prov_combo = self.prov_combos[role]
        model_combo = self.model_combos[role]
        provider_name = prov_combo.currentText()

        models = self.model_cache.get(provider_name, [])

        model_combo.blockSignals(True)
        model_combo.clear()
        
        # Add models from cache
        model_combo.addItems(models)

        # Make sure the current model is added if it's missing from the cache
        current_model = self.routes[role]["model"]
        if current_model and current_model not in models:
            model_combo.addItem(current_model)

        model_combo.setCurrentText(current_model)
        model_combo.blockSignals(False)

    # ---------- TAB 2: PROVIDERS MANAGEMENT ----------
    def _setup_providers_tab(self):
        tab = QWidget()
        layout = QVBoxLayout(tab)
        layout.setContentsMargins(15, 15, 15, 15)
        layout.setSpacing(10)

        # Providers Table
        self.provider_table = QTableWidget()
        self.provider_table.setColumnCount(2)
        self.provider_table.setHorizontalHeaderLabels(["服务商名称", "API 接口地址 (Base URL)"])
        self.provider_table.horizontalHeader().setSectionResizeMode(0, QHeaderView.ResizeMode.Interactive)
        self.provider_table.horizontalHeader().setSectionResizeMode(1, QHeaderView.ResizeMode.Stretch)
        self.provider_table.setColumnWidth(0, 160)
        self.provider_table.setSelectionBehavior(QTableWidget.SelectionBehavior.SelectRows)
        self.provider_table.setSelectionMode(QTableWidget.SelectionMode.SingleSelection)
        self.provider_table.itemSelectionChanged.connect(self._on_provider_selection_changed)
        layout.addWidget(self.provider_table, stretch=1)

        # Provider Config Group
        form_group = QGroupBox("提供商配置详情")
        form_layout = QGridLayout(form_group)
        form_layout.setSpacing(8)

        form_layout.addWidget(QLabel("服务商名称:"), 0, 0)
        self.name_input = QLineEdit()
        self.name_input.setPlaceholderText("例如: DeepSeekAPI")
        form_layout.addWidget(self.name_input, 0, 1)

        form_layout.addWidget(QLabel("接口地址 (Base URL):"), 1, 0)
        self.base_url_input = QLineEdit()
        self.base_url_input.setPlaceholderText("https://api.deepseek.com/v1")
        form_layout.addWidget(self.base_url_input, 1, 1)

        form_layout.addWidget(QLabel("API 密钥 (API Key):"), 2, 0)
        self.api_key_input = QLineEdit()
        self.api_key_input.setPlaceholderText("sk-...")
        form_layout.addWidget(self.api_key_input, 2, 1)

        # Number properties row
        nums_layout = QHBoxLayout()
        
        nums_layout.addWidget(QLabel("超时时间 (秒):"))
        self.timeout_spin = QSpinBox()
        self.timeout_spin.setRange(5, 300)
        self.timeout_spin.setValue(60)
        self.timeout_spin.setSuffix(" s")
        nums_layout.addWidget(self.timeout_spin)

        nums_layout.addWidget(QLabel("最大 Token:"))
        self.max_tokens_spin = QSpinBox()
        self.max_tokens_spin.setRange(1, 128000)
        self.max_tokens_spin.setValue(1024)
        nums_layout.addWidget(self.max_tokens_spin)

        nums_layout.addWidget(QLabel("温度 (Temp):"))
        self.temp_spin = QDoubleSpinBox()
        self.temp_spin.setRange(0.0, 2.0)
        self.temp_spin.setSingleStep(0.1)
        self.temp_spin.setValue(0.5)
        nums_layout.addWidget(self.temp_spin)

        form_layout.addLayout(nums_layout, 3, 0, 1, 2)
        layout.addWidget(form_group)

        # Action Buttons
        btn_layout = QHBoxLayout()
        
        self.test_btn = QPushButton("🔌 测试连接并获取模型")
        self.test_btn.clicked.connect(self._test_provider_connection)
        btn_layout.addWidget(self.test_btn)

        self.add_btn = QPushButton("➕ 添加 / 更新")
        self.add_btn.clicked.connect(self._add_or_update_provider)
        btn_layout.addWidget(self.add_btn)

        self.del_btn = QPushButton("❌ 删除")
        self.del_btn.setObjectName("btn_delete")
        self.del_btn.clicked.connect(self._delete_provider)
        btn_layout.addWidget(self.del_btn)

        layout.addLayout(btn_layout)

        # Refresh table
        self._refresh_provider_table()
        
        # Select first row by default if populated
        if self.provider_table.rowCount() > 0:
            self.provider_table.selectRow(0)

        self.tabs.addTab(tab, "🔌 提供商管理")

    def _refresh_provider_table(self):
        self.provider_table.blockSignals(True)
        self.provider_table.setRowCount(0)
        for idx, name in enumerate(sorted(self.providers.keys())):
            self.provider_table.insertRow(idx)
            
            name_item = QTableWidgetItem(name)
            name_item.setFlags(name_item.flags() ^ Qt.ItemFlag.ItemIsEditable)
            self.provider_table.setItem(idx, 0, name_item)
            
            url_item = QTableWidgetItem(self.providers[name].base_url)
            url_item.setFlags(url_item.flags() ^ Qt.ItemFlag.ItemIsEditable)
            self.provider_table.setItem(idx, 1, url_item)
        self.provider_table.blockSignals(False)

    def _on_provider_selection_changed(self):
        selected_items = self.provider_table.selectedItems()
        if not selected_items:
            return
        row = selected_items[0].row()
        name = self.provider_table.item(row, 0).text()
        
        prov = self.providers.get(name)
        if prov:
            self.name_input.setText(name)
            self.base_url_input.setText(prov.base_url)
            self.api_key_input.setText(prov.api_key)
            self.timeout_spin.setValue(prov.timeout_seconds)
            self.max_tokens_spin.setValue(prov.max_tokens)
            self.temp_spin.setValue(prov.temperature)

    def _clear_provider_form(self):
        self.name_input.clear()
        self.base_url_input.clear()
        self.api_key_input.clear()
        self.timeout_spin.setValue(60)
        self.max_tokens_spin.setValue(1024)
        self.temp_spin.setValue(0.5)

    def _add_or_update_provider(self):
        name = self.name_input.text().strip()
        base_url = self.base_url_input.text().strip()
        api_key = self.api_key_input.text().strip()

        if not name:
            QMessageBox.warning(self, "警告", "提供商名称不能为空！")
            return
        if not base_url:
            QMessageBox.warning(self, "警告", "接口地址 (Base URL) 不能为空！")
            return

        from Loader.config_loader import ProviderConfig
        self.providers[name] = ProviderConfig(
            base_url=base_url,
            api_key=api_key,
            timeout_seconds=self.timeout_spin.value(),
            max_tokens=self.max_tokens_spin.value(),
            temperature=self.temp_spin.value()
        )

        self._refresh_provider_table()
        self._refresh_provider_combos()

        # Highlight updated provider
        for r in range(self.provider_table.rowCount()):
            if self.provider_table.item(r, 0).text() == name:
                self.provider_table.selectRow(r)
                break
        
        QMessageBox.information(self, "成功", f"已成功更新/添加提供商: {name}")

    def _delete_provider(self):
        selected_items = self.provider_table.selectedItems()
        if not selected_items:
            QMessageBox.warning(self, "警告", "请先在列表中选择要删除的提供商！")
            return
        row = selected_items[0].row()
        name = self.provider_table.item(row, 0).text()

        # Protect core default providers if needed, or ask for confirmation
        reply = QMessageBox.question(
            self,
            "确认删除",
            f"确定要删除提供商 '{name}' 吗？\n如果该提供商正被模型路由使用，则在保存时需要将其调整为其他提供商。",
            QMessageBox.StandardButton.Yes | QMessageBox.StandardButton.No
        )
        if reply == QMessageBox.StandardButton.Yes:
            if name in self.providers:
                del self.providers[name]
            self._refresh_provider_table()
            self._refresh_provider_combos()
            self._clear_provider_form()
            
            # Select first row if available
            if self.provider_table.rowCount() > 0:
                self.provider_table.selectRow(0)

    def _refresh_provider_combos(self):
        # Refresh the providers lists in Tab 1
        for role, prov_combo in self.prov_combos.items():
            current_provider = prov_combo.currentText()
            prov_combo.blockSignals(True)
            prov_combo.clear()
            prov_combo.addItems(sorted(self.providers.keys()))

            if current_provider in self.providers:
                prov_combo.setCurrentText(current_provider)
            else:
                if self.providers:
                    prov_combo.setCurrentText(sorted(self.providers.keys())[0])
            prov_combo.blockSignals(False)

            self.routes[role]["provider"] = prov_combo.currentText()
            self._update_model_dropdown(role)
            self.routes[role]["model"] = self.model_combos[role].currentText()

    # ---------- TAB 2 CONNECTION TESTING & PULLING ----------
    def _test_provider_connection(self):
        name = self.name_input.text().strip()
        base_url = self.base_url_input.text().strip()
        api_key = self.api_key_input.text().strip()
        timeout = self.timeout_spin.value()

        if not base_url:
            QMessageBox.warning(self, "警告", "测试前请输入接口地址 (Base URL)！")
            return

        self.test_btn.setEnabled(False)
        self.test_btn.setText("⏳ 测试中...")

        # Resolve env var placeholders for test
        def expand(val):
            if val.startswith("${") and val.endswith("}"):
                key = val[2:-1].strip()
                if "://" in key or key.startswith("sk-"):
                    return key
                return os.getenv(key, "")
            return val

        expanded_url = expand(base_url)
        expanded_key = expand(api_key)

        def worker():
            url = expanded_url.rstrip("/")
            if not url.endswith("/models"):
                url += "/models"

            req = urllib.request.Request(url)
            if expanded_key:
                req.add_header("Authorization", f"Bearer {expanded_key}")
            req.add_header("User-Agent", "Mozilla/5.0")
            req.add_header("Accept", "application/json")

            try:
                with urllib.request.urlopen(req, timeout=timeout) as response:
                    status = response.getcode()
                    data = response.read().decode("utf-8")
                    if status == 200:
                        parsed = json.loads(data)
                        model_ids = []
                        if isinstance(parsed, dict) and "data" in parsed:
                            for m in parsed["data"]:
                                if isinstance(m, dict) and "id" in m:
                                    model_ids.append(m["id"])
                                elif isinstance(m, str):
                                    model_ids.append(m)
                        elif isinstance(parsed, list):
                            model_ids = [m if isinstance(m, str) else m.get("id") for m in parsed if isinstance(m, str) or isinstance(m, dict)]
                        
                        # filter out None
                        model_ids = [m for m in model_ids if m]
                        self.test_connection_done.emit(True, f"连接成功！获取到 {len(model_ids)} 个模型。", model_ids)
                    else:
                        self.test_connection_done.emit(False, f"HTTP 状态码: {status}", [])
            except urllib.error.HTTPError as he:
                self.test_connection_done.emit(False, f"HTTP 错误 {he.code}: {he.reason}", [])
            except urllib.error.URLError as ue:
                self.test_connection_done.emit(False, f"无法连接到 API 地址: {ue.reason}", [])
            except Exception as e:
                self.test_connection_done.emit(False, f"连接错误: {str(e)}", [])

        threading.Thread(target=worker, daemon=True).start()

    def _on_test_connection_done(self, success: bool, message: str, models: list):
        self.test_btn.setEnabled(True)
        self.test_btn.setText("🔌 测试连接并获取模型")

        if success:
            provider_name = self.name_input.text().strip()
            if provider_name:
                self.model_cache[provider_name] = models
                self._save_model_cache(self.model_cache)
                self._refresh_provider_combos()
            QMessageBox.information(self, "连接测试成功", message)
        else:
            QMessageBox.critical(self, "连接测试失败", message)

    # ---------- TAB 3: PREFERENCES & COMPANION CONFIG ----------
    def _setup_preferences_tab(self):
        tab = QWidget()
        layout = QVBoxLayout(tab)
        layout.setContentsMargins(15, 15, 15, 15)
        layout.setSpacing(10)

        grid = QGridLayout()
        grid.setSpacing(10)

        # Mic mode
        grid.addWidget(QLabel("麦克风激活模式:"), 0, 0)
        self.mic_combo = QComboBox()
        self.mic_combo.addItems(["quick", "ptt"])
        self.mic_combo.setCurrentText(self.companion_data["mic_mode"])
        grid.addWidget(self.mic_combo, 0, 1)

        # Speech mode
        grid.addWidget(QLabel("TTS 语言模式:"), 1, 0)
        self.speech_combo = QComboBox()
        self.speech_combo.addItems(["ja_only", "bilingual"])
        self.speech_combo.setCurrentText(self.companion_data["tts_speech_mode"])
        grid.addWidget(self.speech_combo, 1, 1)

        # Voice thoughts checkbox
        self.voice_thoughts_check = QCheckBox("伴随脑海碎碎念声音发出 (Voice Thoughts)")
        self.voice_thoughts_check.setChecked(self.companion_data["voice_thoughts"])
        grid.addWidget(self.voice_thoughts_check, 2, 0, 1, 2)

        # Interactive Mode checkbox
        self.interactive_check = QCheckBox("启用桌宠动作与触摸交互模式 (Interactive Mode)")
        self.interactive_check.setChecked(self.companion_data["interactive_mode"])
        grid.addWidget(self.interactive_check, 3, 0, 1, 2)

        # Skin Selector
        grid.addWidget(QLabel("皮肤/Live2D 模型 (Skin):"), 4, 0)
        skin_layout = QHBoxLayout()
        self.skin_input = QLineEdit()
        self.skin_input.setText(self.companion_data["skin"])
        skin_layout.addWidget(self.skin_input)
        self.browse_skin_btn = QPushButton("浏览...")
        self.browse_skin_btn.setStyleSheet("background: #0f2043; color: white;")
        self.browse_skin_btn.clicked.connect(self._browse_skin)
        skin_layout.addWidget(self.browse_skin_btn)
        grid.addLayout(skin_layout, 4, 1)

        # Alarm Sound
        grid.addWidget(QLabel("闹钟铃声 (Alarm Sound):"), 5, 0)
        alarm_layout = QHBoxLayout()
        self.alarm_sound_combo = QComboBox()
        alarm_layout.addWidget(self.alarm_sound_combo, stretch=1)
        self.refresh_alarm_btn = QPushButton("刷新")
        self.refresh_alarm_btn.setStyleSheet("background: #0f2043; color: white;")
        self.refresh_alarm_btn.clicked.connect(self._refresh_alarm_sounds)
        alarm_layout.addWidget(self.refresh_alarm_btn)
        grid.addLayout(alarm_layout, 5, 1)

        # Session ID
        grid.addWidget(QLabel("会话ID (Session ID):"), 6, 0)
        self.session_id_input = QLineEdit()
        self.session_id_input.setText(self.companion_data.get("session_id", "default"))
        grid.addWidget(self.session_id_input, 6, 1)

        # Roast group
        roast_group = QGroupBox("围观吐槽配置 (Roast Settings)")
        roast_grid = QGridLayout(roast_group)
        roast_grid.setSpacing(8)

        roast_grid.addWidget(QLabel("自动围观周期 (分钟):"), 0, 0)
        self.roast_interval_spin = QSpinBox()
        self.roast_interval_spin.setRange(1, 1440)
        self.roast_interval_spin.setValue(self.companion_data["roast"]["interval_minutes"])
        roast_grid.addWidget(self.roast_interval_spin, 0, 1)

        roast_grid.addWidget(QLabel("吐槽风格 (Roast Style):"), 1, 0)
        self.roast_style_combo = QComboBox()
        self.roast_style_combo.addItems(["sarcastic", "gentle", "normal"])
        self.roast_style_combo.setCurrentText(self.companion_data["roast"]["style"])
        roast_grid.addWidget(self.roast_style_combo, 1, 1)

        roast_grid.addWidget(QLabel("吐槽长度 (Roast Length):"), 2, 0)
        self.roast_length_combo = QComboBox()
        self.roast_length_combo.addItems(["short", "medium", "long"])
        self.roast_length_combo.setCurrentText(self.companion_data["roast"]["length"])
        roast_grid.addWidget(self.roast_length_combo, 2, 1)

        grid.addWidget(roast_group, 7, 0, 1, 2)

        layout.addLayout(grid)
        layout.addStretch()

        # Initialize Alarm list
        self._refresh_alarm_sounds()

        self.tabs.addTab(tab, "⚙️ 偏好与外观")

    def _browse_skin(self):
        models_dir = PROJ / "Models"
        start_dir = models_dir / "Elaina"
        if not start_dir.exists():
            start_dir = models_dir

        file_path, _ = QFileDialog.getOpenFileName(
            self,
            "选择皮肤/Live2D模型",
            str(start_dir),
            "Live2D Models (*.model3.json *.psd *.moc3);;All Files (*)"
        )
        if file_path:
            selected_path = Path(file_path)
            elaina_dir = models_dir / "Elaina"

            # Save skin relative path structure
            try:
                rel = selected_path.relative_to(elaina_dir)
                self.skin_input.setText(str(rel).replace("\\", "/"))
            except ValueError:
                try:
                    rel = selected_path.relative_to(models_dir)
                    self.skin_input.setText(str(rel).replace("\\", "/"))
                except ValueError:
                    self.skin_input.setText(str(selected_path).replace("\\", "/"))

    def _refresh_alarm_sounds(self):
        current_sound = self.alarm_sound_combo.currentText() or self.companion_data["alarm_sound"]
        self.alarm_sound_combo.clear()

        alarms_dir = PROJ / "Models" / "Elaina" / "Voice" / "alarm"
        wav_files = []
        if alarms_dir.exists():
            wav_files = [f.name for f in alarms_dir.glob("*.wav")]

        if not wav_files:
            wav_files = ["小自恋的得意之声.wav"]

        self.alarm_sound_combo.addItems(wav_files)
        if current_sound in wav_files:
            self.alarm_sound_combo.setCurrentText(current_sound)
        else:
            self.alarm_sound_combo.setCurrentText("小自恋的得意之声.wav")

    # ---------- MODEL CACHE HELPER METHODS ----------
    def _load_model_cache(self) -> dict:
        cache_path = self.config_dir / "model_cache.json"
        if cache_path.exists():
            try:
                return json.loads(cache_path.read_text(encoding="utf-8"))
            except Exception as e:
                print(f"[SettingsDialog] Error loading model cache: {e}")
        return {}

    def _save_model_cache(self, cache: dict):
        cache_path = self.config_dir / "model_cache.json"
        try:
            cache_path.write_text(json.dumps(cache, indent=2, ensure_ascii=False), encoding="utf-8")
        except Exception as e:
            print(f"[SettingsDialog] Error saving model cache: {e}")

    # ---------- SAVE & APPLY TRANSACTION ----------
    def _save_all(self):
        # 1. Update config.providers
        self.config.providers.clear()
        for name, prov in self.providers.items():
            self.config.providers[name] = prov

        # 2. Update model routes
        from Loader.config_loader import ModelRoute
        self.config.reason_primary = ModelRoute(
            provider=self.routes["reason_primary"]["provider"],
            model=self.routes["reason_primary"]["model"]
        )
        self.config.reason_backup = ModelRoute(
            provider=self.routes["reason_backup"]["provider"],
            model=self.routes["reason_backup"]["model"]
        )
        self.config.vision_primary = ModelRoute(
            provider=self.routes["vision_primary"]["provider"],
            model=self.routes["vision_primary"]["model"]
        )
        self.config.asr_primary = ModelRoute(
            provider=self.routes["asr_primary"]["provider"],
            model=self.routes["asr_primary"]["model"]
        )
        tts_save_map = {
            "CosyVoice": "cosyvoice",
            "GPT-SoVITS-V2ProPlus": "gpt-sovits-v2proplus",
            "GPT-SoVITS-V4": "gpt-sovits-v4",
            "Style-Bert-VITS2-EXTRA": "style-bert-vits2-extra",
            "Aliyun": "aliyun"
        }
        tts_prov = self.routes["tts_primary"]["provider"]
        tts_prov_save = tts_save_map.get(tts_prov, tts_prov)
        self.config.tts_primary = ModelRoute(
            provider=tts_prov_save,
            model=self.routes["tts_primary"]["model"]
        )

        # 3. Update companion config
        comp = self.config.companion
        comp.mic_mode = self.mic_combo.currentText()
        comp.tts_speech_mode = self.speech_combo.currentText()
        comp.voice_thoughts = self.voice_thoughts_check.isChecked()
        comp.interactive_mode = self.interactive_check.isChecked()
        comp.skin = self.skin_input.text().strip()
        comp.alarm_sound = self.alarm_sound_combo.currentText()
        comp.session_id = self.session_id_input.text().strip() or "default"
        comp.roast.interval_minutes = self.roast_interval_spin.value()
        comp.roast.style = self.roast_style_combo.currentText()
        comp.roast.length = self.roast_length_combo.currentText()

        # 4. Save to setting.yaml
        from Loader.config_loader import save_runtime_config
        try:
            save_runtime_config(self.config_dir, self.config)
        except Exception as e:
            QMessageBox.critical(self, "错误", f"保存配置文件失败: {e}")
            return

        # 5. Emit signal and accept
        self.settings_saved_sig.emit()
        self.accept()
