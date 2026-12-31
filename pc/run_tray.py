"""瞬语 — M1 托盘客户端入口。

用法：
    cd pc
    .\\.venv\\Scripts\\pythonw.exe run_tray.py
或（无控制台窗口）：
    .\\run_tray.ps1
"""
from __future__ import annotations

import sys

from app.tray import main

if __name__ == "__main__":
    sys.exit(main())
