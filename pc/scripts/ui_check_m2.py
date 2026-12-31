"""M2 窗口冒烟：在临时数据目录里打开 设置 / 词典与热词 窗口并截图（不加载模型、不影响正式配置）。

用法： .venv\\Scripts\\python.exe scripts\\ui_check_m2.py
输出： samples\\ui\\m2-settings.png / m2-dictionary.png
"""
from __future__ import annotations

import os
import shutil
import sys
import tempfile
import time
from pathlib import Path

PC_DIR = Path(__file__).resolve().parent.parent
TMP = Path(tempfile.gettempdir()) / "shunyu_ui_check_m2"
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
from app.rules import update_dictionary  # noqa: E402
from app.runtime import Runtime  # noqa: E402
from app.windows import DictionaryWindow, SettingsWindow  # noqa: E402


class FakeASR:
    load_ms = 1.0


def main() -> int:
    if TMP.exists():
        shutil.rmtree(TMP, ignore_errors=True)
    TMP.mkdir(parents=True, exist_ok=True)
    cfg = Config(token="0123456789abcdef0123456789abcdef", pc_name="DESKTOP-57JJIRK")
    save_config(cfg, TMP / "config.json")
    rt = Runtime(cfg, asr=FakeASR(), data_dir=TMP, config_file=TMP / "config.json", load_model=False)
    update_dictionary(rt.rules_file, [
        {"from": "checkGPT", "to": "ChatGPT"},
        {"from": "sidely", "to": "Sideloadly"},
    ])
    rt.reload_rules()
    rt.history.add("u1", "我觉得这个方案可以，明天再确认一下。", "light", sent=True)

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

    def step_settings() -> None:
        try:
            sw = SettingsWindow(root, rt, on_restart_service=None)
            windows.append(sw)
            root.after(900, lambda: (shot(sw.win, "m2-settings.png"), root.after(150, step_dict)))
        except Exception as exc:  # noqa: BLE001
            failed.append(f"settings: {exc!r}")
            root.after(50, step_dict)

    def step_dict() -> None:
        try:
            dw = DictionaryWindow(root, rt)
            windows.append(dw)
            root.after(800, lambda: (shot(dw.win, "m2-dictionary.png"), root.after(150, finish)))
        except Exception as exc:  # noqa: BLE001
            failed.append(f"dictionary: {exc!r}")
            root.after(50, finish)

    def finish() -> None:
        for w in windows:
            try:
                w.close()
            except Exception:  # noqa: BLE001
                pass
        root.after(200, root.destroy)

    root.after(300, step_settings)
    root.mainloop()
    if failed:
        print("FAILED:", failed)
        return 1
    print("OK")
    return 0


if __name__ == "__main__":
    sys.exit(main())
