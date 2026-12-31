"""瞬语 M0 — Windows 文本注入：剪贴板 + Ctrl+V 为主，SendInput Unicode 逐字为兜底。"""
from __future__ import annotations

import ctypes
import time
from ctypes import wintypes

user32 = ctypes.windll.user32
kernel32 = ctypes.windll.kernel32

CF_UNICODETEXT = 13
GMEM_MOVEABLE = 0x0002
KEYEVENTF_KEYUP = 0x0002
KEYEVENTF_UNICODE = 0x0004
INPUT_KEYBOARD = 1
VK_CONTROL = 0x11
VK_V = 0x56

ULONG_PTR = ctypes.c_size_t


class KEYBDINPUT(ctypes.Structure):
    _fields_ = [
        ("wVk", wintypes.WORD),
        ("wScan", wintypes.WORD),
        ("dwFlags", wintypes.DWORD),
        ("time", wintypes.DWORD),
        ("dwExtraInfo", ULONG_PTR),
    ]


class MOUSEINPUT(ctypes.Structure):
    _fields_ = [
        ("dx", wintypes.LONG),
        ("dy", wintypes.LONG),
        ("mouseData", wintypes.DWORD),
        ("dwFlags", wintypes.DWORD),
        ("time", wintypes.DWORD),
        ("dwExtraInfo", ULONG_PTR),
    ]


class HARDWAREINPUT(ctypes.Structure):
    _fields_ = [
        ("uMsg", wintypes.DWORD),
        ("wParamL", wintypes.WORD),
        ("wParamH", wintypes.WORD),
    ]


class _INPUT_UNION(ctypes.Union):
    _fields_ = [("ki", KEYBDINPUT), ("mi", MOUSEINPUT), ("hi", HARDWAREINPUT)]


class INPUT(ctypes.Structure):
    _anonymous_ = ("u",)
    _fields_ = [("type", wintypes.DWORD), ("u", _INPUT_UNION)]


# ---------- 函数原型（x64 下必须设 argtypes/restype） ----------
user32.OpenClipboard.argtypes = [wintypes.HWND]
user32.OpenClipboard.restype = wintypes.BOOL
user32.CloseClipboard.argtypes = []
user32.CloseClipboard.restype = wintypes.BOOL
user32.EmptyClipboard.argtypes = []
user32.EmptyClipboard.restype = wintypes.BOOL
user32.GetClipboardData.argtypes = [wintypes.UINT]
user32.GetClipboardData.restype = wintypes.HANDLE
user32.SetClipboardData.argtypes = [wintypes.UINT, wintypes.HANDLE]
user32.SetClipboardData.restype = wintypes.HANDLE
user32.SendInput.argtypes = [wintypes.UINT, ctypes.POINTER(INPUT), ctypes.c_int]
user32.SendInput.restype = wintypes.UINT
user32.GetForegroundWindow.argtypes = []
user32.GetForegroundWindow.restype = wintypes.HWND
user32.GetWindowTextW.argtypes = [wintypes.HWND, wintypes.LPWSTR, ctypes.c_int]
user32.GetWindowTextW.restype = ctypes.c_int

kernel32.GlobalAlloc.argtypes = [wintypes.UINT, ctypes.c_size_t]
kernel32.GlobalAlloc.restype = wintypes.HGLOBAL
kernel32.GlobalLock.argtypes = [wintypes.HGLOBAL]
kernel32.GlobalLock.restype = wintypes.LPVOID
kernel32.GlobalUnlock.argtypes = [wintypes.HGLOBAL]
kernel32.GlobalUnlock.restype = wintypes.BOOL
kernel32.GlobalFree.argtypes = [wintypes.HGLOBAL]
kernel32.GlobalFree.restype = wintypes.HGLOBAL
kernel32.GlobalSize.argtypes = [wintypes.HGLOBAL]
kernel32.GlobalSize.restype = ctypes.c_size_t


def get_foreground_title() -> str:
    try:
        hwnd = user32.GetForegroundWindow()
        buf = ctypes.create_unicode_buffer(512)
        user32.GetWindowTextW(hwnd, buf, 512)
        return buf.value
    except Exception:
        return ""


def get_clipboard_text(retries: int = 8, delay: float = 0.025) -> str | None:
    for _ in range(retries):
        if user32.OpenClipboard(None):
            try:
                handle = user32.GetClipboardData(CF_UNICODETEXT)
                if not handle:
                    return None
                ptr = kernel32.GlobalLock(handle)
                if not ptr:
                    return None
                try:
                    size = kernel32.GlobalSize(handle)
                    # 以 0 结尾的 UTF-16；size 是字节数
                    text = ctypes.wstring_at(ptr)
                    return text
                finally:
                    kernel32.GlobalUnlock(handle)
            finally:
                user32.CloseClipboard()
        time.sleep(delay)
    return None


def set_clipboard_text(text: str, retries: int = 8, delay: float = 0.025) -> bool:
    data = (text or "").encode("utf-16-le") + b"\x00\x00"
    for _ in range(retries):
        if user32.OpenClipboard(None):
            try:
                user32.EmptyClipboard()
                hmem = kernel32.GlobalAlloc(GMEM_MOVEABLE, len(data))
                if not hmem:
                    return False
                ptr = kernel32.GlobalLock(hmem)
                if not ptr:
                    kernel32.GlobalFree(hmem)
                    return False
                ctypes.memmove(ptr, data, len(data))
                kernel32.GlobalUnlock(hmem)
                if not user32.SetClipboardData(CF_UNICODETEXT, hmem):
                    kernel32.GlobalFree(hmem)
                    return False
                return True
            finally:
                user32.CloseClipboard()
        time.sleep(delay)
    return False


def _send_inputs(inputs: list[INPUT]) -> int:
    if not inputs:
        return 0
    arr = (INPUT * len(inputs))(*inputs)
    return int(user32.SendInput(len(inputs), arr, ctypes.sizeof(INPUT)))


def _key_event(vk: int = 0, scan: int = 0, flags: int = 0) -> INPUT:
    inp = INPUT()
    inp.type = INPUT_KEYBOARD
    inp.ki = KEYBDINPUT(wVk=vk, wScan=scan, dwFlags=flags, time=0, dwExtraInfo=0)
    return inp


def send_ctrl_v() -> bool:
    events = [
        _key_event(vk=VK_CONTROL),
        _key_event(vk=VK_V),
        _key_event(vk=VK_V, flags=KEYEVENTF_KEYUP),
        _key_event(vk=VK_CONTROL, flags=KEYEVENTF_KEYUP),
    ]
    sent = _send_inputs(events)
    return sent == len(events)


def send_unicode_text(text: str, per_char_delay: float = 0.002) -> bool:
    """SendInput Unicode 逐字注入。中文/英文/emoji 均可；不受输入法状态影响。"""
    if not text:
        return True
    raw = text.encode("utf-16-le")
    ok = True
    i = 0
    n = len(raw) // 2
    while i < n:
        # 一次发一小批（逐 UTF-16 码元），避免超大批量 SendInput 失败
        chunk = min(32, n - i)
        events: list[INPUT] = []
        for j in range(chunk):
            unit = int.from_bytes(raw[(i + j) * 2:(i + j + 1) * 2], "little")
            events.append(_key_event(scan=unit, flags=KEYEVENTF_UNICODE))
            events.append(_key_event(scan=unit, flags=KEYEVENTF_UNICODE | KEYEVENTF_KEYUP))
        sent = _send_inputs(events)
        if sent != len(events):
            ok = False
            break
        i += chunk
        time.sleep(per_char_delay)
    return ok


def inject_text(
    text: str,
    method: str = "clipboard",
    restore_clipboard: bool = True,
    restore_delay_ms: int = 250,
) -> dict:
    """把文本注入当前焦点输入框。返回 {ok, method, error?}。"""
    if not text:
        return {"ok": False, "method": method, "error": "empty_text"}
    actual_method = method

    if method == "clipboard":
        old = get_clipboard_text()
        if not set_clipboard_text(text):
            actual_method = "direct"
        else:
            time.sleep(0.06)  # 等剪贴板生效
            if not send_ctrl_v():
                if old is not None:
                    set_clipboard_text(old)
                actual_method = "direct"
            else:
                # 给目标应用时间读取剪贴板，再恢复
                time.sleep(max(0.05, restore_delay_ms / 1000.0))
                if restore_clipboard and old is not None:
                    set_clipboard_text(old)
                return {"ok": True, "method": "clipboard", "restored_clipboard": bool(restore_clipboard and old is not None)}

    # direct fallback（或 method="direct"）
    ok = send_unicode_text(text)
    return {"ok": bool(ok), "method": "direct", **({"error": "sendinput_failed"} if not ok else {})}


if __name__ == "__main__":
    # 简单自测：在控制台里看剪贴板读写
    set_clipboard_text("剪贴板测试 hello")
    print("clipboard:", get_clipboard_text())
    print("foreground:", get_foreground_title())
