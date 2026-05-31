# -*- coding: utf-8 -*-
import time
import threading
from PySide6.QtCore import Qt, QTimer, QPoint, QPropertyAnimation, QEasingCurve, Signal, QParallelAnimationGroup
from PySide6.QtWidgets import (
    QWidget, QFrame, QVBoxLayout, QHBoxLayout, QPushButton, QLineEdit, QLabel,
    QGraphicsOpacityEffect, QStyle, QDialog, QTabWidget, QTableWidget,
    QTableWidgetItem, QTextEdit, QHeaderView, QMessageBox, QCheckBox
)
from PySide6.QtGui import QFont, QColor, QIcon, QCursor
from Main.utils import PROJ


class LorebookManagerDialog(QDialog):
    """Sleek interactive World Book Lorebook manager dialog."""
    ai_generation_done = Signal(str, str)
    ai_extraction_done = Signal(str, str)
    ai_error = Signal(str)

    def __init__(self, repo, parent=None):
        super().__init__(parent)
        self.repo = repo
        self.parent_win = parent
        self.setWindowTitle("世界书设定编辑器 (World Book Lorebook)")
        self.resize(560, 480)
        self.setWindowFlags(Qt.WindowType.Dialog | Qt.WindowType.WindowCloseButtonHint)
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
            QLineEdit, QTextEdit {
                background: rgba(15, 32, 67, 0.6);
                border: 1px solid rgba(255, 255, 255, 0.15);
                border-radius: 6px;
                color: #ffffff;
                padding: 6px;
                font-family: 'LXGW WenKai', 'Segoe UI', 'PingFang SC', sans-serif;
                font-size: 9.5pt;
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
            QPushButton#btn_delete {
                background: #9e2a2b;
            }
            QPushButton#btn_delete:hover {
                background: #bd3a42;
            }
        """)

        layout = QVBoxLayout(self)
        layout.setContentsMargins(15, 15, 15, 15)
        layout.setSpacing(10)

        # Header Label
        header = QLabel("📖 世界书设定管理器 (World Book)")
        header.setStyleSheet("font-size: 13pt; font-weight: bold; color: #ffffff;")
        layout.addWidget(header)

        desc = QLabel("当您输入的对话触发以下任何关键字（英文或中文逗号分隔）时，\n对应的背景设定会自动唤醒并注入大模型的记忆背景中。")
        desc.setStyleSheet("color: #8892b0; font-size: 8.5pt;")
        layout.addWidget(desc)

        # Table Widget
        self.table = QTableWidget()
        self.table.setColumnCount(2)
        self.table.setHorizontalHeaderLabels(["触发关键字", "背景设定内容"])
        self.table.horizontalHeader().setSectionResizeMode(0, QHeaderView.ResizeMode.Interactive)
        self.table.horizontalHeader().setSectionResizeMode(1, QHeaderView.ResizeMode.Stretch)
        self.table.setColumnWidth(0, 150)
        self.table.setSelectionBehavior(QTableWidget.SelectionBehavior.SelectRows)
        self.table.setSelectionMode(QTableWidget.SelectionMode.SingleSelection)
        layout.addWidget(self.table)

        # Fields Form
        form_layout = QVBoxLayout()
        form_layout.setSpacing(6)

        # Key Label + Seed Button Row
        key_header_layout = QHBoxLayout()
        key_label = QLabel("关键字 (触发词，多词用逗号分隔，如 '魔女,魔法师')")
        self.ai_seed_btn = QPushButton("✨ AI 灵感膨胀")
        self.ai_seed_btn.setToolTip("输入一个种子词，自动膨胀生成背景设定 and 触发关键字")
        self.ai_seed_btn.setFixedSize(110, 24)
        self.ai_seed_btn.setStyleSheet("""
            QPushButton {
                background: rgba(233, 69, 96, 0.85);
                color: #ffffff;
                border: none;
                border-radius: 4px;
                font-size: 8.5pt;
                font-weight: bold;
            }
            QPushButton:hover {
                background: #ff6b81;
            }
            QPushButton:disabled {
                background: rgba(15, 32, 67, 0.4);
                color: #888888;
            }
        """)
        key_header_layout.addWidget(key_label)
        key_header_layout.addStretch()
        key_header_layout.addWidget(self.ai_seed_btn)
        form_layout.addLayout(key_header_layout)

        self.key_input = QLineEdit()
        self.key_input.setPlaceholderText("例如: 灰之魔女,伊蕾娜")
        form_layout.addWidget(self.key_input)

        # Val Label + Extract Button Row
        val_header_layout = QHBoxLayout()
        val_label = QLabel("设定详情 (唤醒后的记忆背景内容)")
        self.ai_extract_btn = QPushButton("📑 AI 设定提取")
        self.ai_extract_btn.setToolTip("在设定详情中输入/粘贴长文本，点击自动提取精炼的设定与关键字")
        self.ai_extract_btn.setFixedSize(110, 24)
        self.ai_extract_btn.setStyleSheet(self.ai_seed_btn.styleSheet())
        val_header_layout.addWidget(val_label)
        val_header_layout.addStretch()
        val_header_layout.addWidget(self.ai_extract_btn)
        form_layout.addLayout(val_header_layout)

        self.val_input = QTextEdit()
        self.val_input.setFixedHeight(75)
        self.val_input.setPlaceholderText("写下相关的世界观、人物背景或专业名词的解释内容...")
        form_layout.addWidget(self.val_input)

        layout.addLayout(form_layout)

        # Action Buttons Layout
        btn_layout = QHBoxLayout()
        self.save_btn = QPushButton("添加 / 更新设定")
        self.save_btn.clicked.connect(self._save_entry)
        btn_layout.addWidget(self.save_btn)

        self.delete_btn = QPushButton("删除选中项")
        self.delete_btn.setObjectName("btn_delete")
        self.delete_btn.clicked.connect(self._delete_entry)
        btn_layout.addWidget(self.delete_btn)

        self.close_btn = QPushButton("关闭")
        self.close_btn.setStyleSheet("background: #0f2043; color: white;")
        self.close_btn.clicked.connect(self.close)
        btn_layout.addWidget(self.close_btn)

        layout.addLayout(btn_layout)

        # Connect select row event
        self.table.itemSelectionChanged.connect(self._on_selection_changed)

        # Connect AI action buttons
        self.ai_seed_btn.clicked.connect(self._run_ai_seed_expansion)
        self.ai_extract_btn.clicked.connect(self._run_ai_wiki_extraction)

        # Connect AI signals
        self.ai_generation_done.connect(self._on_ai_generation_done)
        self.ai_extraction_done.connect(self._on_ai_extraction_done)
        self.ai_error.connect(self._on_ai_error)

        self._refresh_table()

    def _refresh_table(self):
        self.table.setRowCount(0)
        self.entries = self.repo.get_all_lore_entries()
        for idx, entry in enumerate(self.entries):
            self.table.insertRow(idx)
            
            # Key item
            key_item = QTableWidgetItem(entry.key)
            key_item.setFlags(key_item.flags() ^ Qt.ItemFlag.ItemIsEditable)
            self.table.setItem(idx, 0, key_item)
            
            # Value item
            val_item = QTableWidgetItem(entry.value)
            val_item.setFlags(val_item.flags() ^ Qt.ItemFlag.ItemIsEditable)
            self.table.setItem(idx, 1, val_item)

    def _on_selection_changed(self):
        selected_rows = self.table.selectedItems()
        if not selected_rows:
            return
        row = selected_rows[0].row()
        key = self.table.item(row, 0).text()
        value = self.table.item(row, 1).text()
        self.key_input.setText(key)
        self.val_input.setText(value)

    def _save_entry(self):
        key = self.key_input.text().strip()
        val = self.val_input.toPlainText().strip()
        if not key or not val:
            QMessageBox.warning(self, "警告", "关键字和设定详情不能为空！")
            return
        self.repo.add_lore_entry(key, val, True)
        self.key_input.clear()
        self.val_input.clear()
        self._refresh_table()

    def _delete_entry(self):
        selected_rows = self.table.selectedItems()
        if not selected_rows:
            QMessageBox.warning(self, "警告", "请先在列表中选中要删除的设定项！")
            return
        row = selected_rows[0].row()
        key = self.table.item(row, 0).text()
        
        reply = QMessageBox.question(
            self, "确认删除", f"您确定要删除关键字为 '{key}' 的设定项吗？",
            QMessageBox.StandardButton.Yes | QMessageBox.StandardButton.No
        )
        if reply == QMessageBox.StandardButton.Yes:
            self.repo.delete_lore_entry(key)
            self.key_input.clear()
            self.val_input.clear()
            self._refresh_table()

    def _run_ai_seed_expansion(self):
        seed = self.key_input.text().strip()
        if not seed:
            QMessageBox.warning(self, "警告", "请先在关键字中输入种子词（如 '贤者之石'）！")
            return
        
        # Disable buttons and inputs
        self.ai_seed_btn.setEnabled(False)
        self.ai_extract_btn.setEnabled(False)
        self.key_input.setEnabled(False)
        self.val_input.setEnabled(False)
        
        # Visual loading feedback
        self.ai_seed_btn.setText("⏳ 膨胀中...")
        self.val_input.setPlaceholderText("🔮 灰之魔女正在翻阅世界书，请稍候...")
        
        def worker():
            try:
                # Access memory service via parent companion window
                if not self.parent_win or not self.parent_win.runtime:
                    self.ai_error.emit("运行时未就绪")
                    return
                memory_service = self.parent_win.runtime.task_router.reasoner.memory_service
                res = memory_service.generate_lore_from_seed(seed)
                if res and isinstance(res, dict):
                    keywords = res.get("keywords", seed)
                    lore = res.get("lore", "")
                    if keywords and lore:
                        self.ai_generation_done.emit(keywords, lore)
                        return
                self.ai_error.emit("生成失败或格式错误")
            except Exception as e:
                self.ai_error.emit(str(e))
                
        threading.Thread(target=worker, daemon=True).start()

    def _run_ai_wiki_extraction(self):
        raw_text = self.val_input.toPlainText().strip()
        if not raw_text:
            QMessageBox.warning(self, "警告", "请先在设定详情中粘贴长文本！")
            return
            
        # Disable buttons and inputs
        self.ai_seed_btn.setEnabled(False)
        self.ai_extract_btn.setEnabled(False)
        self.key_input.setEnabled(False)
        self.val_input.setEnabled(False)
        
        # Visual loading feedback
        self.ai_extract_btn.setText("⏳ 提炼中...")
        self.key_input.setPlaceholderText("🔮 正在分析长文本...")
        
        def worker():
            try:
                if not self.parent_win or not self.parent_win.runtime:
                    self.ai_error.emit("运行时未就绪")
                    return
                memory_service = self.parent_win.runtime.task_router.reasoner.memory_service
                res = memory_service.extract_lore_from_text(raw_text)
                if res and isinstance(res, dict):
                    keywords = res.get("keywords", "")
                    lore = res.get("lore", "")
                    if keywords and lore:
                        self.ai_extraction_done.emit(keywords, lore)
                        return
                self.ai_error.emit("提炼失败或格式错误")
            except Exception as e:
                self.ai_error.emit(str(e))
                
        threading.Thread(target=worker, daemon=True).start()

    def _on_ai_generation_done(self, keywords: str, lore: str):
        # Restore state
        self.ai_seed_btn.setEnabled(True)
        self.ai_extract_btn.setEnabled(True)
        self.key_input.setEnabled(True)
        self.val_input.setEnabled(True)
        self.ai_seed_btn.setText("✨ AI 灵感膨胀")
        self.val_input.setPlaceholderText("写下相关的世界观、人物背景或专业名词的解释内容...")
        
        # Fill fields
        self.key_input.setText(keywords)
        self.val_input.setText(lore)
        
        if self.parent_win:
            self.parent_win._add_system(f"AI 灵感膨胀成功！")

    def _on_ai_extraction_done(self, keywords: str, lore: str):
        # Restore state
        self.ai_seed_btn.setEnabled(True)
        self.ai_extract_btn.setEnabled(True)
        self.key_input.setEnabled(True)
        self.val_input.setEnabled(True)
        self.ai_extract_btn.setText("📑 AI 设定提取")
        self.key_input.setPlaceholderText("例如: 灰之魔女,伊蕾娜")
        
        # Fill fields
        self.key_input.setText(keywords)
        self.val_input.setText(lore)
        
        if self.parent_win:
            self.parent_win._add_system(f"AI 长文本设定提炼成功！")

    def _on_ai_error(self, err_msg: str):
        # Restore state
        self.ai_seed_btn.setEnabled(True)
        self.ai_extract_btn.setEnabled(True)
        self.key_input.setEnabled(True)
        self.val_input.setEnabled(True)
        self.ai_seed_btn.setText("✨ AI 灵感膨胀")
        self.ai_extract_btn.setText("📑 AI 设定提取")
        self.val_input.setPlaceholderText("写下相关的世界观、人物背景或专业名词的解释内容...")
        self.key_input.setPlaceholderText("例如: 灰之魔女,伊蕾娜")
        
        QMessageBox.critical(self, "错误", f"AI 处理失败: {err_msg}")
