"""瞬语 M0 — 记事本（经典 Win32 版）真实应用注入兼容性测试。

启动一个独立记事本进程（使用临时文件名，不触碰用户已有记事本），
分别用剪贴板粘贴和 SendInput Unicode 两种方式注入，读回 Edit 控件文本比对。
"""
from __future__ import annotations

import ctypes
import ctypes.wintypes as wt
import json
import pathlib
import subprocess
import sys
import tempfile
import time

PC_DIR = pathlib.Path(__file__).resolve().parent.parent
sys.path.insert(0, str(PC_DIR))

from app.injector import get_clipboard_text, inject_text, set_clipboard_text  # noqa: E402

user32 = ctypes.windll.user32
kernel32 = ctypes.windll.kernel32
user32.SendMessageW.argtypes = [wt.HWND, wt.UINT, wt.WPARAM, wt.LPARAM]
user32.SendMessageW.restype = ctypes.c_ssize_t
user32.GetWindowThreadProcessId.argtypes = [wt.HWND, ctypes.POINTER(wt.DWORD)]
user32.IsWindowVisible.argtypes = [wt.HWND]
user32.GetWindowTextW.argtypes = [wt.HWND, wt.LPWSTR, ctypes.c_int]
user32.GetClassNameW.argtypes = [wt.HWND, wt.LPWSTR, ctypes.c_int]
user32.ShowWindow.argtypes = [wt.HWND, ctypes.c_int]
user32.SetForegroundWindow.argtypes = [wt.HWND]
user32.BringWindowToTop.argtypes = [wt.HWND]

ENUMPROC = ctypes.WINFUNCTYPE(ctypes.c_bool, wt.HWND, wt.LPARAM)


def find_window_for_pid(pid: int) -> int | None:
    found: list[int] = []

    def cb(hwnd, _lparam):
        p = wt.DWORD(0)
        user32.GetWindowThreadProcessId(hwnd, ctypes.byref(p))
        if p.value == pid and user32.IsWindowVisible(hwnd):
            buf = ctypes.create_unicode_buffer(256)
            user32.GetWindowTextW(hwnd, buf, 256)
            if buf.value:
                found.append(hwnd)
        return True

    user32.EnumWindows(ENUMPROC(cb), 0)
    return found[0] if found else None


def find_edit_control(hwnd: int) -> int | None:
    found: list[int] = []

    def cb(h, _lparam):
        cls = ctypes.create_unicode_buffer(128)
        user32.GetClassNameW(h, cls, 128)
        if cls.value.lower() in ("edit", "richedit20w", "richedit50w", "richeditd2dpt"):
            found.append(h)
        return True

    user32.EnumChildWindows(hwnd, ENUMPROC(cb), 0)
    return found[0] if found else None


def get_edit_text(edit: int, size: int = 4096) -> str:
    buf = ctypes.create_unicode_buffer(size)
    user32.SendMessageW(edit, 0x000D, size, ctypes.addressof(buf))  # WM_GETTEXT
    return buf.value


def set_edit_text(edit: int, text: str) -> None:
    buf = ctypes.create_unicode_buffer(text)
    user32.SendMessageW(edit, 0x000C, 0, ctypes.addressof(buf))  # WM_SETTEXT


def focus_window(hwnd: int) -> None:
    user32.ShowWindow(hwnd, 9)  # SW_RESTORE
    user32.BringWindowToTop(hwnd)
    user32.SetForegroundWindow(hwnd)
    time.sleep(0.3)


def main() -> int:
    notepad = pathlib.Path(r"C:\Windows\System32\notepad.exe")
    if not notepad.exists():
        print(json.dumps({"ok": False, "error": "notepad.exe not found"}))
        return 1

    tmp_file = pathlib.Path(tempfile.gettempdir()) / f"shunyu_m0_test_{int(time.time())}.txt"
    tmp_file.write_text("", encoding="utf-8")
    proc = subprocess.Popen([str(notepad), str(tmp_file)])
    results = {"ok": False, "notepad_pid": proc.pid, "cases": {}}
    try:
        hwnd = None
        for _ in range(40):
            time.sleep(0.25)
            hwnd = find_window_for_pid(proc.pid)
            if hwnd:
                break
        if not hwnd:
            results["error"] = "notepad window not found"
            print(json.dumps(results, ensure_ascii=False, indent=2))
            return 2
        edit = find_edit_control(hwnd)
        if not edit:
            results["error"] = "edit control not found (可能不是经典记事本)"
            print(json.dumps(results, ensure_ascii=False, indent=2))
            return 2

        sentinel = "记事本测试-剪贴板原内容"
        set_clipboard_text(sentinel)
        text_clip = "记事本剪贴板注入：方案可以，明天确认。Hello 2026！"
        target1 = text_clip
        focus_window(hwnd)
        set_edit_text(edit, "")
        time.sleep(0.2)
        r1 = inject_text(target1, method="clipboard", restore_clipboard=True, restore_delay_ms=350)
        time.sleep(0.7)
        got1 = get_edit_text(edit)
        results["cases"]["clipboard"] = {
            "inject": r1,
            "expected": target1,
            "got": got1,
            "match": got1.strip() == target1,
            "clipboard_restored": get_clipboard_text() == sentinel,
        }

        target2 = "记事本直接注入：中文、English、数字 3.14、符号「」——done."
        focus_window(hwnd)
        set_edit_text(edit, "")
        time.sleep(0.2)
        r2 = inject_text(target2, method="direct")
        time.sleep(0.6)
        got2 = get_edit_text(edit)
        results["cases"]["direct"] = {
            "inject": r2,
            "expected": target2,
            "got": got2,
            "match": got2.strip() == target2,
        }

        results["ok"] = all(c["match"] for c in results["cases"].values())
    finally:
        try:
            proc.kill()
            proc.wait(timeout=5)
        except Exception:
            pass
        try:
            tmp_file.unlink(missing_ok=True)
        except Exception:
            pass

    print(json.dumps(results, ensure_ascii=False, indent=2), flush=True)
    return 0 if results.get("ok") else 2


if __name__ == "__main__":
    sys.exit(main())
