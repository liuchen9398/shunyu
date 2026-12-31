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
user32.GetWindowThreadProcessId.argtypes = [wintypes.HWND, ctypes.POINTER(wintypes.DWORD)]
user32.GetWindowThreadProcessId.restype = wintypes.DWORD

kernel32.OpenProcess.argtypes = [wintypes.DWORD, wintypes.BOOL, wintypes.DWORD]
kernel32.OpenProcess.restype = wintypes.HANDLE
kernel32.CloseHandle.argtypes = [wintypes.HANDLE]
kernel32.CloseHandle.restype = wintypes.BOOL
advapi32 = ctypes.windll.advapi32
advapi32.OpenProcessToken.argtypes = [wintypes.HANDLE, wintypes.DWORD, ctypes.POINTER(wintypes.HANDLE)]
advapi32.OpenProcessToken.restype = wintypes.BOOL
advapi32.GetTokenInformation.argtypes = [
    wintypes.HANDLE, ctypes.c_int, ctypes.c_void_p, wintypes.DWORD, ctypes.POINTER(wintypes.DWORD),
]
advapi32.GetTokenInformation.restype = wintypes.BOOL
shell32 = ctypes.windll.shell32
shell32.IsUserAnAdmin.restype = wintypes.BOOL

PROCESS_QUERY_LIMITED_INFORMATION = 0x1000
TOKEN_QUERY = 0x0008
TOKEN_ELEVATION = 20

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


def _process_name(pid: int) -> str:
    if not pid:
        return ""
    try:
        import psutil

        return psutil.Process(int(pid)).name()
    except Exception:
        return ""


def get_foreground_info() -> dict:
    """当前前台窗口（标题/进程名/pid），用于粘贴失败诊断（不记录正文）。"""
    try:
        hwnd = user32.GetForegroundWindow()
        if not hwnd:
            return {"title": "", "process": "", "pid": 0}
        buf = ctypes.create_unicode_buffer(512)
        user32.GetWindowTextW(hwnd, buf, 512)
        pid = wintypes.DWORD(0)
        user32.GetWindowThreadProcessId(hwnd, ctypes.byref(pid))
        pid_val = int(pid.value)
        return {"title": buf.value[:160], "process": _process_name(pid_val), "pid": pid_val}
    except Exception:
        return {"title": "", "process": "", "pid": 0}


def is_self_elevated() -> bool:
    try:
        return bool(shell32.IsUserAnAdmin())
    except Exception:
        return False


def is_process_elevated(pid: int) -> bool | None:
    """判断目标进程是否以管理员权限运行；无法判断时返回 None。"""
    if not pid:
        return None
    handle = None
    token = None
    try:
        handle = kernel32.OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, False, int(pid))
        if not handle:
            return None
        token = wintypes.HANDLE()
        if not advapi32.OpenProcessToken(handle, TOKEN_QUERY, ctypes.byref(token)):
            return None
        elevation = wintypes.DWORD(0)
        ret_len = wintypes.DWORD(0)
        if not advapi32.GetTokenInformation(
            token, TOKEN_ELEVATION, ctypes.byref(elevation), ctypes.sizeof(elevation), ctypes.byref(ret_len)
        ):
            return None
        return bool(elevation.value)
    except Exception:
        return None
    finally:
        try:
            if token:
                kernel32.CloseHandle(token)
        except Exception:
            pass
        try:
            if handle:
                kernel32.CloseHandle(handle)
        except Exception:
            pass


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
    smart_restore: bool = False,
) -> dict:
    """把文本注入当前焦点输入框。返回 {ok, method, error?, detail?, ...}。

    - clipboard：剪贴板 + Ctrl+V；失败回退 SendInput Unicode 逐字。
    - smart_restore：仅当剪贴板仍是本次写入的文本时才恢复原内容，避免覆盖用户期间新复制的内容。
    - 失败时尽量把文本保留在剪贴板，并返回原因（含目标窗口是否管理员权限）便于诊断。
    """
    if not text:
        return {"ok": False, "method": method, "error": "empty_text", "detail": "没有可粘贴的文本", "message": "没有可粘贴的文本"}
    notes: list[str] = []
    old: str | None = None
    wrote_clipboard = False

    if method == "clipboard":
        old = get_clipboard_text()
        wrote_clipboard = set_clipboard_text(text)
        if not wrote_clipboard:
            notes.append("无法写入剪贴板（可能被其他程序占用）")
        else:
            time.sleep(0.06)  # 等剪贴板生效
            if not send_ctrl_v():
                notes.append("发送 Ctrl+V 失败")
            else:
                # 给目标应用时间读取剪贴板，再恢复
                time.sleep(max(0.05, restore_delay_ms / 1000.0))
                restored = False
                skipped = False
                if restore_clipboard and old is not None:
                    if smart_restore:
                        current = get_clipboard_text()
                        if current == text:
                            restored = bool(set_clipboard_text(old))
                        else:
                            skipped = True  # 剪贴板已被其他程序改动，不覆盖
                    else:
                        restored = bool(set_clipboard_text(old))
                elif restore_clipboard and old is None:
                    skipped = True
                return {
                    "ok": True,
                    "method": "clipboard",
                    "restored_clipboard": restored,
                    "clipboard_restore_skipped": skipped,
                }

    # direct fallback（或 method="direct"）
    ok = send_unicode_text(text)
    if ok:
        if wrote_clipboard and restore_clipboard and old is not None:
            set_clipboard_text(old)
        res: dict = {"ok": True, "method": "direct"}
        if notes:
            res["fallback_reason"] = "；".join(notes)
        return res

    fg = get_foreground_info()
    elevated_target = is_process_elevated(fg.get("pid", 0)) if fg.get("pid") else None
    if elevated_target and not is_self_elevated():
        error = "elevated_target"
        detail = (
            f"目标窗口（{fg.get('process') or fg.get('title') or '管理员程序'}）以管理员身份运行，"
            "普通权限的瞬语无法向它粘贴。请以管理员身份运行瞬语，或改用普通窗口。"
        )
    else:
        error = "sendinput_failed"
        detail = "粘贴失败：无法发送按键（目标窗口可能未聚焦、被系统拦截，或剪贴板被占用）。"

    kept = set_clipboard_text(text)
    if kept:
        detail += "文本已保留在电脑剪贴板，可手动 Ctrl+V。"
    res = {
        "ok": False,
        "method": "direct",
        "error": error,
        "detail": detail,
        "message": detail,
        "foreground": fg,
        "clipboard_fallback": kept,
    }
    if elevated_target is not None:
        res["foreground_elevated"] = bool(elevated_target)
    if notes:
        res["fallback_reason"] = "；".join(notes)
    return res


if __name__ == "__main__":
    # 简单自测：在控制台里看剪贴板读写
    set_clipboard_text("剪贴板测试 hello")
    print("clipboard:", get_clipboard_text())
    print("foreground:", get_foreground_title())
