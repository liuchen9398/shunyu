"""瞬语 — M1 托盘客户端入口（pystray + Tk 窗口 + uvicorn 后台服务）。

启动：python run_tray.py（推荐 pythonw.exe 无控制台窗口）或 python -m app.tray
"""
from __future__ import annotations

import ctypes
import logging
import logging.handlers
import os
import queue
import subprocess
import sys
import threading
import time
from pathlib import Path

from . import autostart, firewall
from .config import VERSION, config_path, load_config, log_dir, log_path
from .diagnostics import export_diagnostics
from .hotkey import HOTKEY_LABEL, GlobalHotkey
from .injector import set_clipboard_text
from .runtime import Runtime
from .server import create_app
from .windows import DictionaryWindow, HistoryWindow, PairWindow, SettingsWindow

logger = logging.getLogger("shunyu")
PC_DIR = Path(__file__).resolve().parent.parent
ICON_CANDIDATES = [
    PC_DIR.parent / "design" / "assets" / "app-icon.png",
    PC_DIR / "assets" / "app-icon.png",
]


# ---------------------------------------------------------------- 日志

def setup_logging() -> None:
    """日志轮转：单文件 2 MB × 3（不记录用户的完整文本）。"""
    log_dir().mkdir(parents=True, exist_ok=True)
    root = logging.getLogger()
    if any(isinstance(h, logging.handlers.RotatingFileHandler) for h in root.handlers):
        return
    root.setLevel(logging.INFO)
    fmt = logging.Formatter("%(asctime)s  %(levelname)-7s %(name)s: %(message)s")
    fh = logging.handlers.RotatingFileHandler(log_path(), maxBytes=2 * 1024 * 1024, backupCount=3, encoding="utf-8")
    fh.setFormatter(fmt)
    root.addHandler(fh)
    if sys.stderr is not None:  # pythonw 下没有控制台
        sh = logging.StreamHandler()
        sh.setFormatter(fmt)
        root.addHandler(sh)
    for name in ("uvicorn", "uvicorn.error", "uvicorn.access", "fastapi"):
        logging.getLogger(name).setLevel(logging.WARNING)


# ---------------------------------------------------------------- 托盘图标

def _fallback_icon(size: int = 64):
    from PIL import Image, ImageDraw

    img = Image.new("RGBA", (size, size), (0, 0, 0, 0))
    d = ImageDraw.Draw(img)
    d.rounded_rectangle((2, 2, size - 3, size - 3), radius=13, fill=(29, 41, 34, 255), outline=(198, 154, 93, 255), width=2)
    d.ellipse((14, 14, size - 14, size - 14), fill=(240, 232, 212, 255))
    d.rectangle((size // 2 - 4, size // 2 - 12, size // 2 + 4, size // 2 + 6), fill=(44, 33, 19, 255))
    d.ellipse((size // 2 - 8, size // 2 - 4, size // 2 + 8, size // 2 + 12), fill=(255, 155, 61, 255))
    return img


def make_icon_image(paused: bool = False, error: bool = False):
    """托盘图标：App 图标 + 右下角状态点（绿=服务中 / 灰=已暂停 / 红=异常）。"""
    from PIL import Image, ImageDraw

    size = 64
    base = None
    for p in ICON_CANDIDATES:
        if p.exists():
            try:
                base = Image.open(p).convert("RGBA").resize((size, size), Image.Resampling.LANCZOS)
                break
            except Exception:  # noqa: BLE001
                base = None
    if base is None:
        base = _fallback_icon(size)
    draw = ImageDraw.Draw(base)
    if error:
        color = (255, 93, 80, 255)
    elif paused:
        color = (150, 150, 150, 255)
    else:
        color = (99, 213, 154, 255)
    cx, cy, r = size - 12, size - 12, 9
    draw.ellipse((cx - r - 2, cy - r - 2, cx + r + 2, cy + r + 2), fill=(15, 21, 18, 255))
    draw.ellipse((cx - r, cy - r, cx + r, cy + r), fill=color)
    return base


def _short(text: str, limit: int = 18) -> str:
    flat = " ".join((text or "").split())
    return flat if len(flat) <= limit else flat[: limit - 1] + "…"


# ---------------------------------------------------------------- 单实例

def _acquire_single_instance() -> tuple[bool, object]:
    """Windows 命名互斥量。返回 (是否可继续, 互斥量句柄)。"""
    if sys.platform != "win32":
        return True, None
    try:
        k32 = ctypes.WinDLL("kernel32", use_last_error=True)
        k32.CreateMutexW.restype = ctypes.c_void_p
        k32.CreateMutexW.argtypes = [ctypes.c_void_p, ctypes.c_bool, ctypes.c_wchar_p]
        handle = k32.CreateMutexW(None, False, "Local\\ShunyuTrayMutex")
        err = ctypes.get_last_error()
        if not handle:
            return True, None
        if err == 183:  # ERROR_ALREADY_EXISTS
            try:
                k32.CloseHandle(ctypes.c_void_p(handle))
            except Exception:  # noqa: BLE001
                pass
            return False, None
        return True, handle
    except Exception:  # noqa: BLE001
        return True, None


# ---------------------------------------------------------------- 托盘应用

class TrayApp:
    def __init__(self, config, runtime: Runtime):
        import tkinter as tk

        self.tk = tk
        self.config = config
        self.runtime = runtime
        self._queue: "queue.Queue" = queue.Queue()
        self._windows: dict[str, object] = {}
        self._server = None
        self._server_thread: threading.Thread | None = None
        self._server_error = False
        self._icon = None
        self._exiting = False
        self._hotkey: GlobalHotkey | None = None
        self._history_seen_ts = time.time()

        self.root = tk.Tk()
        self.root.withdraw()
        self.root.title("瞬语")
        runtime.on_change = self._on_runtime_change

        self._start_server()
        self._build_icon()
        self._hotkey = GlobalHotkey(self._on_hotkey_fired)
        self._sync_hotkey()
        self.root.after(80, self._poll)
        self.root.after(1200, self._check_server_started)
        self.root.after(1800, self._startup_firewall_check)

    # ------------------------------------------------------------ 服务生命周期
    def _start_server(self) -> None:
        import uvicorn

        app = create_app(self.config, self.runtime)
        uv_config = uvicorn.Config(
            app,
            host=self.config.host,
            port=self.config.port,
            log_level="warning",
            access_log=False,
            log_config=None,
        )
        server = uvicorn.Server(uv_config)
        try:
            server.install_signal_handlers = lambda: None  # 子线程里不安装信号处理
        except Exception:  # noqa: BLE001
            pass
        self._server = server
        self._server_error = False
        self._server_thread = threading.Thread(target=server.run, name="shunyu-http", daemon=True)
        self._server_thread.start()
        logger.info("[tray] HTTP 服务启动中 %s:%s", self.config.host, self.config.port)

    def _stop_server(self, timeout: float = 3.0) -> None:
        server = self._server
        thread = self._server_thread
        self._server = None
        self._server_thread = None
        if server is not None:
            server.should_exit = True
        if thread is not None and thread.is_alive():
            thread.join(timeout=timeout)

    def restart_service(self) -> bool:
        logger.info("[tray] 重启 HTTP 服务 ...")
        self._stop_server()
        self._start_server()
        self.root.after(900, self._check_server_started)
        return True

    def _check_server_started(self) -> None:
        if self._exiting:
            return
        server = self._server
        if server is None:
            return
        if getattr(server, "started", False):
            if self._server_error:
                self._server_error = False
                self._refresh_icon()
            return
        thread = self._server_thread
        if thread is not None and not thread.is_alive():
            self._server_error = True
            logger.error("[tray] HTTP 服务启动失败（端口 %s 可能被占用）", self.config.port)
            self._refresh_icon()
            self._notify(f"本地服务启动失败：端口 {self.config.port} 可能被占用。打开日志查看详情。", "瞬语")
        else:
            self.root.after(600, self._check_server_started)

    # ------------------------------------------------------------ 托盘
    def _title_text(self) -> str:
        if self._server_error:
            return f"瞬语 — 服务启动失败 :{self.config.port}"
        state = "已暂停" if self.runtime.paused else "服务中"
        return f"瞬语 — {state} :{self.config.port}"

    def _build_icon(self) -> None:
        import pystray
        from pystray import Menu, MenuItem

        menu = Menu(
            MenuItem(lambda item: self._title_text(), None, enabled=False),
            Menu.SEPARATOR,
            MenuItem(f"暂停接收（{HOTKEY_LABEL}）", self._action_toggle_pause, checked=lambda item: self.runtime.paused),
            MenuItem("配对新设备…", self._action_open_pair),
            MenuItem(lambda item: self._history_menu_label(), Menu(self._history_items)),
            MenuItem("词典与热词…", self._action_open_dictionary),
            MenuItem("设置…", self._action_open_settings),
            MenuItem("导出诊断日志…", self._action_export_diagnostics),
            MenuItem("打开日志目录", self._action_open_logs),
            Menu.SEPARATOR,
            MenuItem("开机自启", self._action_toggle_autostart, checked=lambda item: autostart.is_enabled()),
            MenuItem("退出", self._action_quit),
        )
        self._icon = pystray.Icon(
            "shunyu",
            make_icon_image(self.runtime.paused, self._server_error),
            self._title_text(),
            menu,
        )
        self._icon.run_detached(setup=self._icon_setup)

    def _icon_setup(self, icon) -> None:
        """pystray 的后台初始化线程：显式显示图标并记录异常（pythonw 下没有 stderr）。"""
        try:
            icon.visible = True
            logger.info("[tray] 托盘图标已添加 visible=%s", icon.visible)
        except Exception:  # noqa: BLE001
            logger.exception("[tray] 添加托盘图标失败")

    def _refresh_icon(self) -> None:
        if self._icon is None:
            return
        try:
            self._icon.icon = make_icon_image(self.runtime.paused, self._server_error)
            self._icon.title = self._title_text()
            self._icon.update_menu()
        except Exception:  # noqa: BLE001
            logger.exception("刷新托盘图标失败")
        self._sync_hotkey()

    def _sync_hotkey(self) -> None:
        """让全局快捷键的注册状态跟随设置开关。"""
        hotkey = self._hotkey
        if hotkey is None:
            return
        want = bool(getattr(self.config, "hotkey_enabled", True)) and not self._exiting
        try:
            if want and not hotkey.running:
                hotkey.start()
            elif not want and hotkey.running:
                hotkey.stop()
        except Exception:  # noqa: BLE001
            logger.exception("同步全局快捷键失败")

    def _on_hotkey_fired(self) -> None:
        # 热键线程回调：投递到 Tk 主线程执行
        self._post(lambda: self._toggle_pause(notify=True))

    # ------------------------------------------------------------ 历史未读
    def _unseen_count(self) -> int:
        try:
            return sum(1 for it in self.runtime.history.list() if float(it.get("ts") or 0) > self._history_seen_ts)
        except Exception:  # noqa: BLE001
            return 0

    def _history_menu_label(self) -> str:
        unseen = self._unseen_count()
        return f"最近历史（{unseen} 条新）" if unseen > 0 else "最近历史"

    def _notify(self, message: str, title: str = "瞬语") -> None:
        try:
            if self._icon is not None:
                self._icon.notify(message, title)
        except Exception:  # noqa: BLE001
            logger.debug("托盘通知失败", exc_info=True)

    def _on_runtime_change(self) -> None:
        # 可能来自请求线程或 UI 线程：一律投递到 Tk 主线程
        self._queue.put(self._refresh_icon)

    def _post(self, fn) -> None:
        self._queue.put(fn)

    def _poll(self) -> None:
        try:
            while True:
                fn = self._queue.get_nowait()
                try:
                    fn()
                except Exception:  # noqa: BLE001
                    logger.exception("UI 队列任务失败")
        except queue.Empty:
            pass
        if not self._exiting:
            try:
                self.root.after(80, self._poll)
            except Exception:  # noqa: BLE001
                pass

    # ------------------------------------------------------------ 菜单动作（托盘线程 → UI 队列）
    def _action_toggle_pause(self, icon=None, item=None) -> None:
        self._post(self._toggle_pause)

    def _toggle_pause(self, notify: bool = False) -> None:
        self.runtime.toggle_paused()
        self._refresh_icon()
        if notify:
            if self.runtime.paused:
                self._notify(f"已暂停接收（{HOTKEY_LABEL} 恢复）", "瞬语")
            else:
                self._notify("已恢复接收", "瞬语")

    def _action_open_pair(self, icon=None, item=None) -> None:
        self._post(lambda: self._open_window("pair", lambda: PairWindow(self.root, self.runtime)))

    def _action_open_dictionary(self, icon=None, item=None) -> None:
        self._post(self._open_dictionary)

    def _open_dictionary(self) -> None:
        self._open_window("dictionary", lambda: DictionaryWindow(self.root, self.runtime))

    def _action_open_settings(self, icon=None, item=None) -> None:
        self._post(
            lambda: self._open_window(
                "settings",
                lambda: SettingsWindow(
                    self.root,
                    self.runtime,
                    on_restart_service=self.restart_service,
                    on_open_dictionary=self._open_dictionary,
                    on_export_diagnostics=self._export_diagnostics_action,
                ),
            )
        )

    def _action_open_history(self, icon=None, item=None) -> None:
        self._post(self._open_history)

    def _open_history(self) -> None:
        self._history_seen_ts = time.time()
        self._open_window("history", lambda: HistoryWindow(self.root, self.runtime))
        self._refresh_icon()

    def _action_export_diagnostics(self, icon=None, item=None) -> None:
        self._post(self._export_diagnostics_action)

    def _export_diagnostics_action(self) -> None:
        try:
            path = export_diagnostics(self.runtime, self.config)
        except Exception as exc:  # noqa: BLE001
            logger.exception("导出诊断日志失败")
            self._notify(f"导出诊断日志失败：{exc}", "瞬语")
            return
        self._notify(f"诊断日志已导出：{path.name}", "瞬语")
        try:
            subprocess.Popen(f'explorer /select,"{path}"')
        except Exception:  # noqa: BLE001
            logger.debug("打开诊断日志目录失败", exc_info=True)

    def _action_open_logs(self, icon=None, item=None) -> None:
        self._post(self._open_logs)

    def _action_toggle_autostart(self, icon=None, item=None) -> None:
        self._post(self._toggle_autostart)

    def _toggle_autostart(self) -> None:
        autostart.set_enabled(not autostart.is_enabled())
        self._refresh_icon()

    def _action_quit(self, icon=None, item=None) -> None:
        self._post(self.quit_app)

    def _open_window(self, key: str, factory) -> None:
        win = self._windows.get(key)
        if win is not None:
            try:
                if win.winfo_exists():  # type: ignore[attr-defined]
                    win.deiconify()  # type: ignore[attr-defined]
                    win.lift()  # type: ignore[attr-defined]
                    win.focus_force()  # type: ignore[attr-defined]
                    return
            except Exception:  # noqa: BLE001
                pass
            self._windows.pop(key, None)
        try:
            self._windows[key] = factory()
        except Exception:  # noqa: BLE001
            logger.exception("打开窗口失败: %s", key)

    def _open_logs(self) -> None:
        try:
            log_dir().mkdir(parents=True, exist_ok=True)
            os.startfile(str(log_dir()))  # type: ignore[attr-defined]
        except Exception:  # noqa: BLE001
            logger.exception("打开日志目录失败")

    def _history_items(self):
        from pystray import MenuItem

        try:
            items = self.runtime.history.list()[:8]
        except Exception:  # noqa: BLE001
            items = []
        if not items:
            return [MenuItem("（暂无历史）", None, enabled=False)]
        out = []
        for it in items:
            mark = "✓ " if it.get("sent") else "… "
            label = mark + _short(it.get("text", ""), 18)
            text = it.get("text", "")
            out.append(MenuItem(label, self._make_copy_action(text)))
        out.append(MenuItem("查看全部历史…", self._action_open_history))
        return out

    def _make_copy_action(self, text: str):
        def action(icon=None, item=None) -> None:
            self._post(lambda: self._copy_text(text))

        return action

    def _copy_text(self, text: str) -> None:
        if set_clipboard_text(text):
            self._notify(f"已复制：{_short(text, 24)}", "瞬语")

    # ------------------------------------------------------------ 启动检查 / 退出
    def _startup_firewall_check(self) -> None:
        if self._exiting:
            return
        try:
            port = self.config.port
            if not firewall.firewall_rule_exists(port):
                self._notify(
                    f"未检测到 Windows 防火墙入站规则（TCP {port}），手机可能连不上电脑。打开“配对新设备…”点“添加防火墙规则…”。",
                    "瞬语",
                )
        except Exception:  # noqa: BLE001
            logger.debug("防火墙检查失败", exc_info=True)

    def quit_app(self) -> None:
        if self._exiting:
            return
        self._exiting = True
        logger.info("[tray] 退出")
        try:
            if self._hotkey is not None:
                self._hotkey.stop()
        except Exception:  # noqa: BLE001
            logger.debug("注销全局快捷键失败", exc_info=True)
        for win in list(self._windows.values()):
            try:
                win.win.destroy()  # type: ignore[attr-defined]
            except Exception:  # noqa: BLE001
                pass
        self._windows.clear()
        try:
            if self._icon is not None:
                self._icon.stop()
        except Exception:  # noqa: BLE001
            logger.debug("停止托盘图标失败", exc_info=True)
        self._stop_server()
        try:
            self.root.quit()
            self.root.destroy()
        except Exception:  # noqa: BLE001
            pass

    def run(self) -> None:
        try:
            self.root.mainloop()
        finally:
            if not self._exiting:
                self._exiting = True
                try:
                    if self._icon is not None:
                        self._icon.stop()
                except Exception:  # noqa: BLE001
                    pass
                self._stop_server()


# ---------------------------------------------------------------- 入口

def _thread_excepthook(args) -> None:
    logger.error(
        "线程 %s 未捕获异常",
        getattr(getattr(args, "thread", None), "name", "?"),
        exc_info=(args.exc_type, args.exc_value, args.exc_traceback),
    )


def main() -> int:
    setup_logging()
    threading.excepthook = _thread_excepthook
    if sys.platform == "win32":
        try:
            ctypes.windll.shcore.SetProcessDpiAwareness(1)
        except Exception:  # noqa: BLE001
            try:
                ctypes.windll.user32.SetProcessDPIAware()
            except Exception:  # noqa: BLE001
                pass
    ok, mutex = _acquire_single_instance()
    if not ok:
        try:
            ctypes.windll.user32.MessageBoxW(None, "瞬语已在运行（请看系统托盘）。", "瞬语", 0x40)
        except Exception:  # noqa: BLE001
            pass
        return 0
    try:
        config = load_config()
        logger.info("========== 瞬语 %s 启动（配置 %s） ==========", VERSION, config_path())
        runtime = Runtime(config, config_file=config_path())
        app = TrayApp(config, runtime)
        app.run()
        logger.info("========== 瞬语 退出 ==========")
        return 0
    except Exception:  # noqa: BLE001
        logger.exception("托盘客户端异常退出")
        try:
            ctypes.windll.user32.MessageBoxW(None, f"瞬语启动失败，详见日志：\n{log_dir()}", "瞬语", 0x10)
        except Exception:  # noqa: BLE001
            pass
        return 1
    finally:
        if mutex:
            try:
                ctypes.windll.kernel32.CloseHandle(ctypes.c_void_p(mutex))
            except Exception:  # noqa: BLE001
                pass


if __name__ == "__main__":
    sys.exit(main())
