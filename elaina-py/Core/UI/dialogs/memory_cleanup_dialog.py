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


class MemoryCleanupDialog(QDialog):
    """Maintenance dialog for clearing and auditing the memory database."""
    ai_maintenance_done = Signal(dict)

    def __init__(self, repo, parent=None):
        super().__init__(parent)
        self.repo = repo
        self.parent_win = parent
        self.setWindowTitle("记忆库维护")
        self.resize(560, 460)
        self.setWindowFlags(Qt.WindowType.Dialog | Qt.WindowType.WindowCloseButtonHint)
        self.setStyleSheet("""
            QDialog {
                background-color: #1a1a2e;
                color: #ffffff;
                font-family: 'LXGW WenKai', 'Segoe UI', 'PingFang SC', sans-serif;
            }
            QLabel, QCheckBox {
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
            }
            QPushButton {
                background: #0f2043;
                color: #ffffff;
                border: none;
                border-radius: 6px;
                padding: 7px 14px;
                font-weight: bold;
            }
            QPushButton:hover { background: #244a7c; }
            QPushButton#danger { background: #9e2a2b; }
            QPushButton#danger:hover { background: #bd3a42; }
            QTabWidget::pane { border: 1px solid rgba(255, 255, 255, 0.18); border-radius: 6px; }
            QTabBar::tab {
                background: rgba(255, 255, 255, 0.06);
                color: #b8c0d8;
                padding: 7px 13px;
            }
            QTabBar::tab:selected { background: rgba(255, 255, 255, 0.16); color: #ffffff; }
        """)

        layout = QVBoxLayout(self)
        layout.setContentsMargins(16, 16, 16, 16)
        layout.setSpacing(10)

        header = QLabel("记忆库维护")
        header.setStyleSheet("font-size: 13pt; font-weight: bold; color: #ffffff;")
        layout.addWidget(header)

        self.counts_label = QLabel()
        self.counts_label.setStyleSheet("color: #aeb7d1;")
        layout.addWidget(self.counts_label)

        self.tabs = QTabWidget()
        layout.addWidget(self.tabs, stretch=1)
        self._setup_full_clear_tab()
        self._setup_conditional_tab()
        self._setup_ai_tab()

        close_row = QHBoxLayout()
        close_row.addStretch()
        close_btn = QPushButton("关闭")
        close_btn.clicked.connect(self.close)
        close_row.addWidget(close_btn)
        layout.addLayout(close_row)

        self.ai_maintenance_done.connect(self._on_ai_maintenance_done)
        self._refresh_counts()

    def _add_scope_checks(self, layout: QVBoxLayout, prefix: str, include_state: bool = False) -> dict[str, QCheckBox]:
        checks = {
            "dialogue_history": QCheckBox("对话历史与全文索引"),
            "user_facts": QCheckBox("关于您的事实记忆"),
            "episodic_milestones": QCheckBox("关系里程碑"),
            "custom_lore": QCheckBox("AI 自动捕获的世界书条目"),
        }
        if include_state:
            checks["reset_character_state"] = QCheckBox("重置亲密度与当前心情")
        for chk in checks.values():
            chk.setChecked(True)
            layout.addWidget(chk)
        setattr(self, f"{prefix}_checks", checks)
        return checks

    def _setup_full_clear_tab(self):
        tab = QWidget()
        tab_layout = QVBoxLayout(tab)
        tab_layout.addWidget(QLabel("一键清除会删除选中的整类记忆，适合重新开始。"))
        self.full_checks = self._add_scope_checks(tab_layout, "full", include_state=True)
        tab_layout.addStretch()
        run_btn = QPushButton("一键清除选中项")
        run_btn.setObjectName("danger")
        run_btn.clicked.connect(self._run_full_cleanup)
        tab_layout.addWidget(run_btn)
        self.tabs.addTab(tab, "一键清除")

    def _setup_conditional_tab(self):
        tab = QWidget()
        tab_layout = QVBoxLayout(tab)

        tab_layout.addWidget(QLabel("按时间段清除"))
        self.start_time_input = QLineEdit()
        self.start_time_input.setPlaceholderText("开始时间，例如 2026-05-20 09:00:00")
        self.end_time_input = QLineEdit()
        self.end_time_input.setPlaceholderText("结束时间，例如 2026-05-20 23:59:59")
        tab_layout.addWidget(self.start_time_input)
        tab_layout.addWidget(self.end_time_input)
        self.time_checks = self._add_scope_checks(tab_layout, "time", include_state=False)
        time_btn = QPushButton("按时间段清除")
        time_btn.setObjectName("danger")
        time_btn.clicked.connect(self._run_time_cleanup)
        tab_layout.addWidget(time_btn)

        tab_layout.addWidget(QLabel("按关键词清除"))
        self.keyword_input = QLineEdit()
        self.keyword_input.setPlaceholderText("关键词，例如 项目名、人物名、事实 key 或一段文本")
        tab_layout.addWidget(self.keyword_input)
        self.keyword_checks = self._add_scope_checks(tab_layout, "keyword", include_state=False)
        keyword_btn = QPushButton("按关键词清除")
        keyword_btn.setObjectName("danger")
        keyword_btn.clicked.connect(self._run_keyword_cleanup)
        tab_layout.addWidget(keyword_btn)

        self.tabs.addTab(tab, "条件清除")

    def _setup_ai_tab(self):
        tab = QWidget()
        tab_layout = QVBoxLayout(tab)
        tab_layout.addWidget(QLabel("AI 会审查记忆库，自动应用安全的新增/修正项；删除类动作只生成建议。"))
        self.ai_report = QTextEdit()
        self.ai_report.setReadOnly(True)
        self.ai_report.setPlaceholderText("AI 维护报告会显示在这里。")
        tab_layout.addWidget(self.ai_report, stretch=1)
        run_btn = QPushButton("运行 AI 维护")
        run_btn.clicked.connect(self._run_ai_maintenance)
        tab_layout.addWidget(run_btn)
        self.ai_run_btn = run_btn
        self.tabs.addTab(tab, "AI 维护")

    def _refresh_counts(self):
        counts = self.repo.get_memory_counts()
        self.counts_label.setText(
            "当前数量："
            f"对话 {counts['dialogue_history']} 条；"
            f"事实 {counts['user_facts']} 条；"
            f"里程碑 {counts['episodic_milestones']} 条；"
            f"AI 世界书 {counts['world_book_custom']} 条。"
        )

    def _confirm(self, message: str) -> bool:
        reply = QMessageBox.question(
            self,
            "确认清理",
            message,
            QMessageBox.StandardButton.Yes | QMessageBox.StandardButton.No
        )
        return reply == QMessageBox.StandardButton.Yes

    def _selected_scopes(self, checks: dict[str, QCheckBox]) -> dict[str, bool]:
        return {key: chk.isChecked() for key, chk in checks.items()}

    def _finish_cleanup(self, affected: dict[str, int], reset_state: bool = False):
        if reset_state and self.parent_win:
            self.parent_win.mood_updated_sig.emit("Normal", 20.0)
        total = sum(affected.values())
        self._refresh_counts()
        if self.parent_win:
            self.parent_win._add_system(f"[记忆库] 清理完成，共处理 {total} 项")
        QMessageBox.information(self, "完成", f"记忆库清理完成，共处理 {total} 项。")

    def _run_full_cleanup(self):
        scopes = self._selected_scopes(self.full_checks)
        if not any(scopes.values()):
            QMessageBox.information(self, "提示", "请至少选择一个要清理的记忆区域。")
            return
        if not self._confirm("这会删除所选整类记忆，操作无法撤销。确定继续吗？"):
            return
        affected = self.repo.clear_memory(**scopes)
        self._finish_cleanup(affected, reset_state=scopes.get("reset_character_state", False))

    def _parse_time(self, value: str):
        from datetime import datetime
        value = value.strip()
        for fmt in ("%Y-%m-%d %H:%M:%S", "%Y-%m-%d %H:%M", "%m-%d %H:%M:%S", "%m-%d %H:%M"):
            try:
                dt = datetime.strptime(value, fmt)
                if "%Y" not in fmt:
                    now = datetime.now()
                    dt = dt.replace(year=now.year)
                return dt
            except ValueError:
                continue
        raise ValueError("时间格式应为 YYYY-MM-DD HH:MM[:SS]")

    def _to_sqlite_utc(self, dt):
        from datetime import datetime, timezone
        if dt.tzinfo is None:
            local_tz = datetime.now().astimezone().tzinfo
            dt = dt.replace(tzinfo=local_tz)
        return dt.astimezone(timezone.utc).replace(tzinfo=None)

    def _run_time_cleanup(self):
        scopes = self._selected_scopes(self.time_checks)
        if not any(scopes.values()):
            QMessageBox.information(self, "提示", "请至少选择一个要清理的记忆区域。")
            return
        try:
            start_at = self._parse_time(self.start_time_input.text())
            end_at = self._parse_time(self.end_time_input.text())
        except ValueError as e:
            QMessageBox.warning(self, "时间格式错误", str(e))
            return
        if start_at > end_at:
            QMessageBox.warning(self, "时间范围错误", "开始时间不能晚于结束时间。")
            return
        if not self._confirm(f"将清除 {start_at} 到 {end_at} 内的选中记忆，确定继续吗？"):
            return
        affected = self.repo.clear_memory_by_time_range(
            self._to_sqlite_utc(start_at),
            self._to_sqlite_utc(end_at),
            **scopes
        )
        self._finish_cleanup(affected)

    def _run_keyword_cleanup(self):
        keyword = self.keyword_input.text().strip()
        if not keyword:
            QMessageBox.warning(self, "缺少关键词", "请输入要搜索并清理的关键词。")
            return
        scopes = self._selected_scopes(self.keyword_checks)
        if not any(scopes.values()):
            QMessageBox.information(self, "提示", "请至少选择一个要清理的记忆区域。")
            return
        if not self._confirm(f"将清除包含关键词“{keyword}”的选中记忆，确定继续吗？"):
            return
        affected = self.repo.clear_memory_by_keyword(keyword, **scopes)
        self._finish_cleanup(affected)

    def _run_ai_maintenance(self):
        if not self.parent_win or not self.parent_win.runtime:
            QMessageBox.warning(self, "运行时未就绪", "运行时未就绪，无法执行 AI 维护。")
            return
        self.ai_run_btn.setEnabled(False)
        self.ai_report.setText("AI 正在审查记忆库，请稍候...")

        def worker():
            memory_service = self.parent_win.runtime.task_router.reasoner.memory_service
            result = memory_service.run_ai_maintenance(apply_safe_updates=True)
            self.ai_maintenance_done.emit(result)

        threading.Thread(target=worker, daemon=True).start()

    def _on_ai_maintenance_done(self, result: dict):
        self.ai_run_btn.setEnabled(True)
        self._refresh_counts()
        summary = result.get("summary", "")
        applied = result.get("applied", {})
        cleanup = result.get("suggested_cleanup", [])
        report = [
            f"维护摘要：{summary}",
            f"已安全应用：事实 {applied.get('facts', 0)} 项，里程碑 {applied.get('milestones', 0)} 项。",
            "",
            "建议人工清理：",
        ]
        if cleanup:
            for item in cleanup:
                report.append(
                    f"- [{item.get('area', 'unknown')}] {item.get('keyword', '')}: {item.get('reason', '')}"
                )
        else:
            report.append("- 暂无。")
        self.ai_report.setText("\n".join(report))
        if self.parent_win:
            self.parent_win._add_system("[记忆库] AI 维护完成")
