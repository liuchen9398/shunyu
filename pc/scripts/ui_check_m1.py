"""M1 窗口冒烟：在临时数据目录里打开 配对/设置/历史 窗口并截图（不加载模型、不影响正式配置）。

用法： .venv\\Scripts\\python.exe scripts\\ui_check_m1.py
输出： samples\\ui\\m1-pair.png / m1-settings.png / m1-history.png
"""
from __future__ import annotations

import os
import shutil
import sys
import tempfile
import time
from pathlib import Path

PC_DIR = Path(__file__).resolve().parent.parent
TMP = Path(tempfile.gettempdir()) / "shunyu_ui_check"
os.environ["SHUNYU_APP_DIR"] = str(TMP)
sys.path.insert(0, str(PC_DIR))

import ctypes  # noqa: E402

try:
    ctypes.windll.shcore.SetProcessDpiAwareness(1)
except Exception:  # noqa: BLE001
    try:
        ctypes.windll.user32.SetProcessDPIAware()
    except Exception:  # noqa: BLE001
        pass

import tkinter as tk  # noqa: E402
from PIL import ImageGrab  # noqa: E402

from app.config import Config, save_config  # noqa: E402
from app.runtime import Runtime  # noqa: E402
from app.windows import HistoryWindow, PairWindow, SettingsWindow  # noqa: E402


class FakeASR:
    load_ms = 1.0


def main() -> int:
    if TMP.exists():
        shutil.rmtree(TMP, ignore_errors=True)
    TMP.mkdir(parents=True, exist_ok=True)
    cfg = Config(token="0123456789abcdef0123456789abcdef", pc_name="DESKTOP-57JJIRK")
    save_config(cfg, TMP / "config.json")
    rt = Runtime(cfg, asr=FakeASR(), data_dir=TMP, config_file=TMP / "config.json", load_model=False)
    rt.devices.touch("11111111-2222-3333-4444-555555555555", "Mario 的 iPhone")
    rt.devices.touch("aaaaaaaa-bbbb-cccc-dddd-eeeeeeeeeeee", "测试 iPad")
    rt.history.add("u1", "我觉得这个方案可以，明天再确认一下。", "light", sent=True)
    rt.history.add("u2", "第一行\n第二行\n\n第三段。", "light", sent=False)
    rt.history.add("u3", "帮我打开 checkGPT 搜索最新的 react 文档。", "raw", sent=True)

    out_dir = PC_DIR / "samples" / "ui"
    out_dir.mkdir(parents=True, exist_ok=True)
    root = tk.Tk()
    root.withdraw()
    windows: list = []
    failed: list[str] = []

    def shot(win, name: str) -> None:
        win.update()
        time.sleep(0.35)
        win.update()
        x, y = win.winfo_rootx(), win.winfo_rooty()
        w, h = win.winfo_width(), win.winfo_height()
        img = ImageGrab.grab(bbox=(x, y, x + w, y + h), all_screens=True)
        path = out_dir / name
        img.save(path)
        print(f"saved {path} ({w}x{h})", flush=True)

    def step_pair() -> None:
        try:
            pw = PairWindow(root, rt)
            windows.append(pw)
            root.after(1000, lambda: (shot(pw.win, "m1-pair.png"), root.after(150, step_settings)))
        except Exception as exc:  # noqa: BLE001
            failed.append(f"pair: {exc!r}")
            root.after(50, step_settings)

    def step_settings() -> None:
        try:
            sw = SettingsWindow(root, rt, on_restart_service=None)
            windows.append(sw)
            root.after(800, lambda: (shot(sw.win, "m1-settings.png"), root.after(150, step_history)))
        except Exception as exc:  # noqa: BLE001
            failed.append(f"settings: {exc!r}")
            root.after(50, step_history)

    def step_history() -> None:
        try:
            hw = HistoryWindow(root, rt)
            windows.append(hw)
            root.after(800, lambda: (shot(hw.win, "m1-history.png"), root.after(150, finish)))
        except Exception as exc:  # noqa: BLE001
            failed.append(f"history: {exc!r}")
            root.after(50, finish)

    def finish() -> None:
        for w in windows:
            try:
                w.close()
            except Exception:  # noqa: BLE001
                pass
        root.after(200, root.destroy)

    root.after(300, step_pair)
    root.mainloop()
    if failed:
        print("FAILED:", failed)
        return 1
    print("OK")
    return 0


if __name__ == "__main__":
    sys.exit(main())
