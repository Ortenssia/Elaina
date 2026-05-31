# =============================================================================
# ⚠️  DEPRECATED — elaina-py (Python/PySide6 版本)
# 本文件所属的 Python 版本已停止维护，不再接受新功能或 Bug 修复。
# 请迁移至 Rust 重构版本：../elaina-rs
# This Python version is NO LONGER MAINTAINED. Use elaina-rs instead.
# Archived: 2026-05-31
# =============================================================================
from Loader.bootstrap import build_runtime


def main() -> None:
    runtime = build_runtime()
    runtime.start()


if __name__ == "__main__":
    main()
