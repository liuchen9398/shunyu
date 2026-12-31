"""诊断脚本：验证 pystray 图标是否真正被系统托盘接受、位置在哪里。"""
from __future__ import annotations

import ctypes
import ctypes.wintypes as wt
import sys
import tkinter as tk
from pathlib import Path

PC_DIR = Path(__file__).resolve().parent.parent
sys.path.insert(0, str(PC_DIR))

import pystray  # noqa: E402
import pystray._win32 as p32  # noqa: E402

from app.tray import make_icon_image  # noqa: E402

win32 = p32.win32


class GUID(ctypes.Structure):
    _fields_ = [
        ("Data1", wt.DWORD), ("Data2", wt.WORD), ("Data3", wt.WORD),
        ("Data4", ctypes.c_ubyte * 8),
    ]


class NOTIFYICONIDENTIFIER(ctypes.Structure):
    _fields_ = [
        ("cbSize", wt.DWORD), ("hWnd", wt.HWND), ("uID", wt.UINT), ("guidItem", GUID),
    ]


class RECT(ctypes.Structure):
    _fields_ = [("left", wt.LONG), ("top", wt.LONG), ("right", wt.LONG), ("bottom", wt.LONG)]


shell32 = ctypes.WinDLL("shell32", use_last_error=True)
shell32.Shell_NotifyIconGetRect.argtypes = [ctypes.POINTER(NOTIFYICONIDENTIFIER), ctypes.POINTER(RECT)]
shell32.Shell_NotifyIconGetRect.restype = ctypes.c_long


def setup(icon):
    try:
        icon._assert_icon_handle()
        hicon = icon._icon_handle
        print("hwnd:", icon._hwnd, "hIcon:", hicon, "id:", id(icon), flush=True)
        nid = win32.NOTIFYICONDATAW()
        nid.cbSize = ctypes.sizeof(win32.NOTIFYICONDATAW)
        nid.hWnd = icon._hwnd
        nid.uID = id(icon) & 0xFFFFFFFF
        nid.uFlags = win32.NIF_MESSAGE | win32.NIF_ICON | win32.NIF_TIP
        nid.uCallbackMessage = win32.WM_NOTIFY
        nid.hIcon = hicon
        nid.szTip = "瞬语 probe"
        ctypes.set_last_error(0)
        ret = win32.Shell_NotifyIcon(win32.NIM_ADD, ctypes.byref(nid))
        print("manual NIM_ADD ret:", ret, "err:", ctypes.get_last_error(), flush=True)
        ident = NOTIFYICONIDENTIFIER()
        ident.cbSize = ctypes.sizeof(NOTIFYICONIDENTIFIER)
        ident.hWnd = icon._hwnd
        ident.uID = id(icon) & 0xFFFFFFFF
        rect = RECT()
        hr = shell32.Shell_NotifyIconGetRect(ctypes.byref(ident), ctypes.byref(rect))
        print("GetRect hr:", hex(hr & 0xFFFFFFFF), "rect:", rect.left, rect.top, rect.right, rect.bottom, flush=True)
        # 额外验证：用 pystray 自己的 _show 路径重新添加一次
        ctypes.set_last_error(0)
        icon.visible = True
        print("pystray visible:", icon.visible, "err:", ctypes.get_last_error(), flush=True)
    except Exception as exc:  # noqa: BLE001
        import traceback

        traceback.print_exc()
        print("SETUP ERR:", repr(exc), flush=True)


def main() -> int:
    win32.NOTIFYICONDATAW(hID=1) if False else None
    try:
        win32.NOTIFYICONDATAW(hID=1)
        print("hID kwarg accepted", flush=True)
    except Exception as exc:  # noqa: BLE001
        print("hID kwarg rejected:", repr(exc), flush=True)
    root = tk.Tk()
    root.withdraw()
    icon = pystray.Icon("shunyu-probe", make_icon_image(), "瞬语 — probe", pystray.Menu(pystray.MenuItem("退出", lambda: None)))
    icon.run_detached(setup=setup)
    root.after(5000, root.destroy)
    root.mainloop()
    try:
        icon.stop()
    except Exception:  # noqa: BLE001
        pass
    print("done", flush=True)
    return 0


if __name__ == "__main__":
    sys.exit(main())
