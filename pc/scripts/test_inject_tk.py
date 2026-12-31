"""瞬语 M0 — 粘贴注入自测（Tk 窗口 + injector）。

弹出一个小窗口并把焦点给它，用后台线程执行注入（让 Tk 事件循环实时处理 Ctrl+V），
分别验证剪贴板注入 / SendInput Unicode 直接注入。
注意：运行时会短暂抢占前台焦点。
"""
from __future__ import annotations

import ctypes
import json
import pathlib
import sys
import threading
import tkinter as tk

PC_DIR = pathlib.Path(__file__).resolve().parent.parent
sys.path.insert(0, str(PC_DIR))

from app.injector import inject_text, get_clipboard_text, get_foreground_title, set_clipboard_text  # noqa: E402

STATE: dict = {"ok": False}


def main() -> int:
    root = tk.Tk()
    root.title("瞬语 M0 · 注入测试窗口")
    root.geometry("560x180+180+160")
    root.attributes("-topmost", True)
    label = tk.Label(root, text="请勿动鼠标键盘 · 自动测试中", font=("Microsoft YaHei UI", 10))
    label.pack(pady=(10, 4))
    box = tk.Text(root, font=("Microsoft YaHei UI", 15), height=3, wrap="word")
    box.pack(fill="both", expand=True, padx=12, pady=(0, 12))
    results: dict = {"clipboard": {}, "direct": {}}

    sentinel = "原剪贴板哨兵-keep-me-123"
    target1 = "测试剪贴板注入：方案可以，明天确认。Hello 123"
    target2 = "直接注入：中文、English、数字 3.14，符号「」——完成。"

    def force_foreground():
        try:
            hwnd = int(root.wm_frame(), 16)
            ctypes.windll.user32.ShowWindow(hwnd, 9)  # SW_RESTORE
            ctypes.windll.user32.SetForegroundWindow(hwnd)
        except Exception:
            pass
        root.lift()
        root.attributes("-topmost", True)
        root.focus_force()
        box.focus_force()
        root.update()

    def worker_clipboard():
        results["_r1"] = inject_text(target1, method="clipboard", restore_clipboard=True, restore_delay_ms=300)
        root.after(0, check_clipboard)

    def check_clipboard():
        results["_got1"] = box.get("1.0", "end-1c")
        root.update()
        root.after(700, after_restore)

    def after_restore():
        clip_after = get_clipboard_text()
        got1 = results.get("_got1")
        results["clipboard"] = {
            "inject": results.get("_r1"),
            "expected": target1,
            "got": got1,
            "match": got1.strip() == target1,
            "clipboard_restored": clip_after == sentinel,
            "clipboard_after": clip_after,
        }
        # 第二阶段：SendInput Unicode 直接注入
        box.delete("1.0", "end")
        force_foreground()
        root.after(500, lambda: (force_foreground(), root.after(200, lambda: threading.Thread(target=worker_direct, daemon=True).start())))

    def worker_direct():
        results["_r2"] = inject_text(target2, method="direct")
        root.after(0, check_direct)

    def check_direct():
        got2 = box.get("1.0", "end-1c")
        results["direct"] = {
            "inject": results.get("_r2"),
            "expected": target2,
            "got": got2,
            "match": got2.strip() == target2,
            "foreground": get_foreground_title(),
        }
        STATE["ok"] = bool(results["clipboard"]["match"]) and bool(results["direct"]["match"])
        print(json.dumps({k: results[k] for k in ("clipboard", "direct")}, ensure_ascii=False, indent=2), flush=True)
        root.destroy()

    set_clipboard_text(sentinel)
    force_foreground()
    root.after(900, lambda: (force_foreground(), root.after(200, lambda: threading.Thread(target=worker_clipboard, daemon=True).start())))

    # 超时保护（20 秒）
    root.after(20000, lambda: (print("TIMEOUT", flush=True), root.destroy()))
    root.mainloop()
    return 0 if STATE["ok"] else 2


if __name__ == "__main__":
    sys.exit(main())
