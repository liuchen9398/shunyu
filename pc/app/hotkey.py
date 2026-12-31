"""瞬语 — 全局快捷键（Win32 RegisterHotKey）：Ctrl+Alt+Space 暂停/恢复接收。

RegisterHotKey 绑定到调用线程的消息队列，因此用一个专用后台线程注册并跑 GetMessage 循环；
收到 WM_HOTKEY 后调用回调（回调里应只做线程安全投递，例如 queue.put）。
"""
from __future__ import annotations

import ctypes
import logging
import sys
import threading
from ctypes import wintypes
from typing import Callable

logger = logging.getLogger("shunyu")

WM_HOTKEY = 0x0312
WM_QUIT = 0x0012
MOD_ALT = 0x0001
MOD_CONTROL = 0x0002
MOD_NOREPEAT = 0x4000
VK_SPACE = 0x20
HOTKEY_ID = 0x5348  # "SH"
HOTKEY_LABEL = "Ctrl+Alt+Space"
PM_REMOVE = 0x0001

if sys.platform == "win32":
    _user32 = ctypes.windll.user32
    _kernel32 = ctypes.windll.kernel32
    _user32.RegisterHotKey.argtypes = [wintypes.HWND, ctypes.c_int, wintypes.UINT, wintypes.UINT]
    _user32.RegisterHotKey.restype = wintypes.BOOL
    _user32.UnregisterHotKey.argtypes = [wintypes.HWND, ctypes.c_int]
    _user32.UnregisterHotKey.restype = wintypes.BOOL
    _user32.PeekMessageW.argtypes = [
        ctypes.POINTER(wintypes.MSG), wintypes.HWND, wintypes.UINT, wintypes.UINT, wintypes.UINT,
    ]
    _user32.PeekMessageW.restype = wintypes.BOOL
    _user32.GetMessageW.argtypes = [ctypes.POINTER(wintypes.MSG), wintypes.HWND, wintypes.UINT, wintypes.UINT]
    _user32.GetMessageW.restype = ctypes.c_int
    _user32.PostThreadMessageW.argtypes = [wintypes.DWORD, wintypes.UINT, wintypes.WPARAM, wintypes.LPARAM]
    _user32.PostThreadMessageW.restype = wintypes.BOOL
    _kernel32.GetCurrentThreadId.argtypes = []
    _kernel32.GetCurrentThreadId.restype = wintypes.DWORD
else:  # pragma: no cover - 非 Windows 环境下为空实现
    _user32 = None
    _kernel32 = None


class GlobalHotkey:
    """全局热键的注册/注销与消息循环（独立线程）。"""

    def __init__(self, callback: Callable[[], None] | None = None):
        self.callback = callback
        self._thread: threading.Thread | None = None
        self._thread_id = 0
        self._ready = threading.Event()
        self._registered = False
        self._want_running = False

    @property
    def running(self) -> bool:
        return bool(self._thread is not None and self._thread.is_alive() and self._want_running)

    @property
    def registered(self) -> bool:
        return self._registered

    def start(self) -> bool:
        if _user32 is None:
            return False
        if self.running and self._registered:
            return True
        self.stop()
        self._want_running = True
        self._ready.clear()
        self._registered = False
        self._thread = threading.Thread(target=self._run, name="shunyu-hotkey", daemon=True)
        self._thread.start()
        self._ready.wait(timeout=1.2)
        return self._registered

    def stop(self) -> None:
        thread = self._thread
        self._want_running = False
        if thread is not None and thread.is_alive():
            try:
                if _user32 is not None and self._thread_id:
                    _user32.PostThreadMessageW(self._thread_id, WM_QUIT, 0, 0)
            except Exception:  # noqa: BLE001
                pass
            thread.join(timeout=1.0)
        self._thread = None
        self._thread_id = 0
        self._registered = False

    def _run(self) -> None:
        if _user32 is None or _kernel32 is None:  # pragma: no cover
            self._ready.set()
            return
        self._thread_id = int(_kernel32.GetCurrentThreadId())
        msg = wintypes.MSG()
        # 先取一次消息以强制创建线程消息队列，再注册热键
        _user32.PeekMessageW(ctypes.byref(msg), None, 0, 0, PM_REMOVE)
        ok = bool(_user32.RegisterHotKey(None, HOTKEY_ID, MOD_CONTROL | MOD_ALT | MOD_NOREPEAT, VK_SPACE))
        self._registered = ok
        self._ready.set()
        if not ok:
            logger.warning("[hotkey] 全局快捷键 %s 注册失败（可能被其他程序占用）", HOTKEY_LABEL)
            return
        logger.info("[hotkey] 全局快捷键已注册：%s", HOTKEY_LABEL)
        try:
            while True:
                r = int(_user32.GetMessageW(ctypes.byref(msg), None, 0, 0))
                if r == 0 or r == -1:
                    break
                if msg.message == WM_HOTKEY and int(msg.wParam) == HOTKEY_ID:
                    cb = self.callback
                    if cb is not None:
                        try:
                            cb()
                        except Exception:  # noqa: BLE001
                            logger.exception("[hotkey] 处理热键回调失败")
        finally:
            try:
                _user32.UnregisterHotKey(None, HOTKEY_ID)
            except Exception:  # noqa: BLE001
                pass
            self._registered = False
            logger.info("[hotkey] 全局快捷键已注销")
