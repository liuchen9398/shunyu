"""瞬语 — M1 托盘配套窗口（Tkinter）：配对二维码 / 设置 / 历史。

窗口只在 Tk 主线程运行；托盘线程通过队列调度这里的窗口。
"""
from __future__ import annotations

import logging
import os
import threading
from datetime import datetime
from pathlib import Path
from typing import Callable

import tkinter as tk
from tkinter import messagebox, ttk

from PIL import Image, ImageTk

from . import autostart, firewall
from .config import VERSION, list_local_ips
from .injector import set_clipboard_text
from .pairing import build_pair_uri
from .rules import ensure_rules_file
from .runtime import Runtime

logger = logging.getLogger("shunyu")

COLORS = {
    "bg": "#0f1512",
    "panel": "#19231d",
    "panel2": "#1f2c24",
    "panel3": "#26342b",
    "line": "#31443a",
    "ivory": "#f0e8d4",
    "muted": "#a9a18d",
    "brass": "#c69a5d",
    "brass_hi": "#f1d5a2",
    "amber": "#ff9b3d",
    "amber_hi": "#ffc073",
    "ink": "#2c2113",
    "green": "#63d59a",
    "red": "#ff5d50",
    "qr_bg": "#fbf7ea",
}
FONT_CN = ("Microsoft YaHei UI", 10)
FONT_CN_SM = ("Microsoft YaHei UI", 9)
FONT_CN_B = ("Microsoft YaHei UI", 11, "bold")
FONT_TITLE = ("Microsoft YaHei UI", 15, "bold")
FONT_TECH = ("Bahnschrift", 10)
FONT_TECH_B = ("Bahnschrift", 12, "bold")

_style_ready = False


def _setup_style(root: tk.Misc) -> None:
    global _style_ready
    if _style_ready:
        return
    style = ttk.Style(root)
    try:
        style.theme_use("clam")
    except tk.TclError:
        pass
    style.configure(
        "Shunyu.TCombobox",
        fieldbackground=COLORS["panel2"],
        background=COLORS["panel2"],
        foreground=COLORS["ivory"],
        arrowcolor=COLORS["ivory"],
        bordercolor=COLORS["line"],
        lightcolor=COLORS["line"],
        darkcolor=COLORS["line"],
        selectbackground=COLORS["panel2"],
        selectforeground=COLORS["ivory"],
        padding=4,
    )
    style.map(
        "Shunyu.TCombobox",
        fieldbackground=[("readonly", COLORS["panel2"])],
        foreground=[("readonly", COLORS["ivory"])],
    )
    style.configure(
        "Treeview",
        background=COLORS["panel2"],
        fieldbackground=COLORS["panel2"],
        foreground=COLORS["ivory"],
        bordercolor=COLORS["line"],
        rowheight=26,
        font=FONT_CN_SM,
    )
    style.configure(
        "Treeview.Heading",
        background=COLORS["panel"],
        foreground=COLORS["brass_hi"],
        relief="flat",
        font=FONT_TECH,
    )
    style.map("Treeview", background=[("selected", "#3a4c40")], foreground=[("selected", COLORS["ivory"])])
    try:
        root.option_add("*TCombobox*Listbox.background", COLORS["panel2"])
        root.option_add("*TCombobox*Listbox.foreground", COLORS["ivory"])
        root.option_add("*TCombobox*Listbox.selectBackground", "#3a4c40")
        root.option_add("*TCombobox*Listbox.selectForeground", COLORS["ivory"])
    except tk.TclError:
        pass
    _style_ready = True


def _btn(parent: tk.Misc, text: str, command: Callable, kind: str = "ghost", **kw) -> tk.Button:
    palette = {
        "primary": (COLORS["amber"], COLORS["ink"], COLORS["amber_hi"]),
        "ghost": (COLORS["panel2"], COLORS["ivory"], COLORS["panel3"]),
        "danger": ("#3b2622", "#ffd9d4", "#4a2f2a"),
    }
    bg, fg, active = palette.get(kind, palette["ghost"])
    return tk.Button(
        parent, text=text, command=command, bg=bg, fg=fg,
        activebackground=active, activeforeground=fg,
        relief="flat", bd=0, padx=12, pady=5, font=FONT_CN_SM,
        cursor="hand2", highlightthickness=0, **kw,
    )


def _center(win: tk.Misc, width: int, height: int) -> None:
    win.update_idletasks()
    sw = win.winfo_screenwidth()
    sh = win.winfo_screenheight()
    x = max(0, (sw - width) // 2)
    y = max(0, (sh - height) // 2 - 30)
    win.geometry(f"{width}x{height}+{x}+{y}")


def _fmt_ts(ts: float) -> str:
    if not ts:
        return "—"
    try:
        return datetime.fromtimestamp(ts).strftime("%m-%d %H:%M:%S")
    except (OverflowError, OSError, ValueError):
        return "—"


def _make_qr(data: str, px: int = 300) -> Image.Image:
    import qrcode

    qr = qrcode.QRCode(error_correction=qrcode.constants.ERROR_CORRECT_M, border=2, box_size=10)
    qr.add_data(data)
    qr.make(fit=True)
    pil = qr.make_image(fill_color=COLORS["ink"], back_color=COLORS["qr_bg"]).get_image()
    return pil.convert("RGB").resize((px, px), Image.Resampling.NEAREST)


def _section(parent: tk.Misc, title: str) -> tk.Frame:
    tk.Label(parent, text=title, bg=COLORS["bg"], fg=COLORS["brass_hi"], font=FONT_TECH, anchor="w").pack(fill="x", pady=(12, 4))
    frame = tk.Frame(parent, bg=COLORS["panel"], padx=14, pady=12, highlightthickness=1, highlightbackground=COLORS["line"])
    frame.pack(fill="x")
    return frame


def _label(parent: tk.Misc, text: str, fg: str | None = None, font=FONT_CN, bg: str | None = None, **kw) -> tk.Label:
    return tk.Label(parent, text=text, bg=bg or COLORS["panel"], fg=fg or COLORS["ivory"], font=font, **kw)


# ====================================================================== 配对窗口

class PairWindow:
    def __init__(self, root: tk.Tk, runtime: Runtime):
        self.root = root
        self.runtime = runtime
        self.win = tk.Toplevel(root)
        self.win.title("瞬语 — 配对新设备")
        self.win.configure(bg=COLORS["bg"])
        self.win.resizable(False, False)
        _setup_style(root)

        self._ips: list[dict] = []
        self._display_to_ip: dict[str, str] = {}
        self._qr_photo = None
        self._uri = ""
        self._device_map: dict[str, str] = {}
        self._dev_sig = None
        self._fw_busy = False
        self._fw_result: bool | None = None
        self._after_id = None
        self._tick_count = 0
        self._flash_after = None

        self._build()
        self._refresh_ips()
        _center(self.win, 600, 900)
        self.win.protocol("WM_DELETE_WINDOW", self.close)
        self._check_firewall()
        self._refresh_devices(force=True)
        self._tick()
        self.win.lift()
        self.win.focus_force()

    # ---------- 布局
    def _build(self) -> None:
        outer = tk.Frame(self.win, bg=COLORS["bg"], padx=22, pady=12)
        outer.pack(fill="both", expand=True)
        _label(outer, "配对新设备", COLORS["ivory"], FONT_TITLE, COLORS["bg"]).pack(anchor="w")
        _label(
            outer,
            "在 iPhone「瞬语」里点「扫描电脑二维码」；也可以按下面的 IP / 端口 / Token 手动填写。",
            COLORS["muted"], FONT_CN_SM, COLORS["bg"], wraplength=550, justify="left",
        ).pack(anchor="w", pady=(2, 8))

        iprow = tk.Frame(outer, bg=COLORS["bg"])
        iprow.pack(fill="x")
        _label(iprow, "电脑 IP", COLORS["brass_hi"], FONT_CN_SM, COLORS["bg"]).pack(side="left")
        self.ip_var = tk.StringVar()
        self.ip_box = ttk.Combobox(iprow, textvariable=self.ip_var, state="readonly", width=42, style="Shunyu.TCombobox", font=FONT_CN)
        self.ip_box.pack(side="left", padx=(10, 6))
        self.ip_box.bind("<<ComboboxSelected>>", lambda e: self._regen())
        _btn(iprow, "刷新", self._refresh_ips).pack(side="left")
        self.ip_hint = _label(outer, "", COLORS["muted"], FONT_CN_SM, COLORS["bg"], wraplength=550, justify="left", anchor="w")
        self.ip_hint.pack(fill="x", pady=(3, 6))

        qr_card = tk.Frame(outer, bg=COLORS["qr_bg"], padx=8, pady=8, highlightthickness=1, highlightbackground=COLORS["brass"])
        qr_card.pack(pady=(0, 8))
        self.qr_label = tk.Label(qr_card, bg=COLORS["qr_bg"], bd=0)
        self.qr_label.pack()

        info = tk.Frame(outer, bg=COLORS["panel"], padx=14, pady=10, highlightthickness=1, highlightbackground=COLORS["line"])
        info.pack(fill="x")

        row1 = tk.Frame(info, bg=COLORS["panel"])
        row1.pack(fill="x")
        _label(row1, "地址", COLORS["muted"], FONT_CN_SM, COLORS["panel"], width=6, anchor="w").pack(side="left")
        self.addr_label = _label(row1, "—", COLORS["ivory"], FONT_TECH_B, COLORS["panel"])
        self.addr_label.pack(side="left")
        _btn(row1, "复制配对链接", self._copy_uri).pack(side="right")

        row2 = tk.Frame(info, bg=COLORS["panel"])
        row2.pack(fill="x", pady=(8, 0))
        _label(row2, "Token", COLORS["muted"], FONT_CN_SM, COLORS["panel"], width=6, anchor="w").pack(side="left")
        self.token_var = tk.StringVar()
        self.token_entry = tk.Entry(
            row2, textvariable=self.token_var, state="readonly", readonlybackground=COLORS["panel2"],
            fg=COLORS["ivory"], relief="flat", font=FONT_TECH, width=38, bd=0, highlightthickness=0,
        )
        self.token_entry.pack(side="left", ipady=4, padx=(0, 8))
        _btn(row2, "复制 Token", self._copy_token).pack(side="right")

        row3 = tk.Frame(info, bg=COLORS["panel"])
        row3.pack(fill="x", pady=(8, 0))
        _btn(row3, "重置 Token（旧手机会失效）", self._reset_token, kind="danger").pack(side="left")
        self.flash_label = _label(row3, "", COLORS["green"], FONT_CN_SM, COLORS["panel"])
        self.flash_label.pack(side="right")

        fwrow = tk.Frame(outer, bg=COLORS["bg"])
        fwrow.pack(fill="x", pady=(10, 0))
        self.fw_label = _label(fwrow, "", COLORS["muted"], FONT_CN_SM, COLORS["bg"], wraplength=430, justify="left", anchor="w")
        self.fw_label.pack(side="left")
        self.fw_btn = _btn(fwrow, "添加防火墙规则…", self._add_firewall)

        dev_head = tk.Frame(outer, bg=COLORS["bg"])
        dev_head.pack(fill="x", pady=(10, 4))
        _label(dev_head, "已配对设备", COLORS["ivory"], FONT_CN_B, COLORS["bg"]).pack(side="left")
        _label(dev_head, "（手机第一次连接后自动出现）", COLORS["muted"], FONT_CN_SM, COLORS["bg"]).pack(side="left", padx=(8, 0))
        self.dev_tree = ttk.Treeview(outer, columns=("name", "last"), show="headings", height=3, selectmode="browse")
        self.dev_tree.heading("name", text="设备")
        self.dev_tree.heading("last", text="最后连接")
        self.dev_tree.column("name", width=310, anchor="w")
        self.dev_tree.column("last", width=200, anchor="w")
        self.dev_tree.pack(fill="x")

        dev_btns = tk.Frame(outer, bg=COLORS["bg"])
        dev_btns.pack(fill="x", pady=(6, 0))
        _btn(dev_btns, "移除选中设备", self._remove_device).pack(side="left")
        _btn(dev_btns, "关闭", self.close).pack(side="right")

    # ---------- IP / 二维码
    def _refresh_ips(self) -> None:
        current_ip = self._display_to_ip.get(self.ip_var.get()) if hasattr(self, "ip_var") else None
        ips = list_local_ips()
        self._ips = ips
        self._display_to_ip = {}
        displays: list[str] = []
        for i, it in enumerate(ips):
            parts = [f"({it['adapter']}"]
            if it.get("is_default_route"):
                parts.append(" · 当前上网")
            parts.append(")")
            tag = "  ★ 推荐" if i == 0 else ""
            disp = f"{it['ip']}  {''.join(parts)}{tag}"
            self._display_to_ip[disp] = it["ip"]
            displays.append(disp)
        self.ip_box["values"] = displays
        if displays:
            pick = next((d for d, ip in self._display_to_ip.items() if ip == current_ip), displays[0])
            self.ip_var.set(pick)
            self.ip_hint.config(text="手机和电脑同一 Wi‑Fi：选有线 / Wi‑Fi 网卡的 IP；手机用 USB 共享网络给电脑：选 iPhone 网卡（如 172.20.10.x）的 IP。")
        else:
            self.ip_var.set("")
            self.ip_hint.config(text="未检测到可用的局域网 IP：请检查网络连接后点“刷新”。")
        self._regen()

    def _regen(self) -> None:
        ip = self._display_to_ip.get(self.ip_var.get(), "")
        cfg = self.runtime.config
        self.token_var.set(cfg.token)
        if not ip:
            self.qr_label.config(image="")
            self._qr_photo = None
            self.addr_label.config(text="—")
            self._uri = ""
            return
        uri = build_pair_uri(ip, cfg.port, cfg.token, cfg.pc_name)
        self._uri = uri
        try:
            img = _make_qr(uri, 270)
            self._qr_photo = ImageTk.PhotoImage(img)
            self.qr_label.config(image=self._qr_photo)
        except Exception as exc:  # noqa: BLE001
            logger.exception("生成二维码失败")
            self._flash(f"生成二维码失败：{exc}")
        self.addr_label.config(text=f"{ip} : {cfg.port}")

    # ---------- 复制 / 重置
    def _flash(self, text: str, color: str | None = None) -> None:
        try:
            self.flash_label.config(text=text, fg=color or COLORS["green"])
            if self._flash_after:
                self.win.after_cancel(self._flash_after)
            self._flash_after = self.win.after(2400, self._clear_flash)
        except tk.TclError:
            pass

    def _clear_flash(self) -> None:
        try:
            self.flash_label.config(text="")
        except tk.TclError:
            pass
        self._flash_after = None

    def _copy_token(self) -> None:
        ok = set_clipboard_text(self.runtime.config.token)
        self._flash("已复制 Token" if ok else "复制失败", COLORS["green"] if ok else COLORS["red"])

    def _copy_uri(self) -> None:
        if not self._uri:
            self._flash("暂无可用 IP", COLORS["red"])
            return
        ok = set_clipboard_text(self._uri)
        self._flash("已复制配对链接" if ok else "复制失败", COLORS["green"] if ok else COLORS["red"])

    def _reset_token(self) -> None:
        if not messagebox.askyesno(
            "重置配对 Token",
            "重置后所有已配对的手机会立即失效，需要重新扫描新的二维码。\n继续吗？",
            parent=self.win,
        ):
            return
        self.runtime.reset_token(clear_devices=True)
        self._regen()
        self._refresh_devices(force=True)
        self._flash("Token 已重置，请让手机重新扫码")

    # ---------- 防火墙
    def _check_firewall(self) -> None:
        port = self.runtime.config.port
        ok = firewall.firewall_rule_exists(port)
        if ok:
            self.fw_label.config(text=f"✓ 已放行入站端口 {port}（Windows 防火墙）", fg=COLORS["green"])
            self.fw_btn.pack_forget()
        else:
            self.fw_label.config(text=f"⚠ 未检测到 Windows 防火墙入站规则（TCP {port}），手机可能连不上", fg=COLORS["amber"])
            self.fw_btn.config(state="normal", text="添加防火墙规则…")
            self.fw_btn.pack(side="right")

    def _add_firewall(self) -> None:
        if self._fw_busy:
            return
        self._fw_busy = True
        self._fw_result = None
        self.fw_btn.config(state="disabled", text="等待管理员确认…")
        port = self.runtime.config.port

        def run() -> None:
            self._fw_result = firewall.add_firewall_rule(port)

        threading.Thread(target=run, daemon=True, name="shunyu-fw").start()

    def _poll_firewall(self) -> None:
        if self._fw_busy and self._fw_result is not None:
            ok = self._fw_result
            self._fw_busy = False
            self._fw_result = None
            self.fw_btn.config(state="normal", text="添加防火墙规则…")
            self._check_firewall()
            self._flash("防火墙规则已就绪" if ok else "未添加成功（可能取消了管理员确认）", COLORS["green"] if ok else COLORS["red"])

    # ---------- 设备列表
    def _refresh_devices(self, force: bool = False) -> None:
        try:
            devs = self.runtime.devices.list()
            sig = tuple((d["id"], d.get("name"), d.get("last_seen")) for d in devs)
            if not force and sig == self._dev_sig:
                return
            self._dev_sig = sig
            for iid in self.dev_tree.get_children():
                self.dev_tree.delete(iid)
            self._device_map = {}
            if not devs:
                self.dev_tree.insert("", "end", iid="__empty__", values=("暂无设备", "—"))
                return
            for i, d in enumerate(devs):
                iid = f"d{i}"
                self._device_map[iid] = d["id"]
                self.dev_tree.insert("", "end", iid=iid, values=(d.get("name") or "未知设备", _fmt_ts(d.get("last_seen", 0))))
        except tk.TclError:
            pass

    def _remove_device(self) -> None:
        sel = self.dev_tree.selection()
        if not sel or sel[0] not in self._device_map:
            self._flash("请先在列表里选择一台设备", COLORS["amber"])
            return
        device_id = self._device_map[sel[0]]
        name = next((d.get("name") for d in self.runtime.devices.list() if d["id"] == device_id), device_id)
        if messagebox.askyesno(
            "移除设备",
            f"移除「{name}」？\n只删除记录，不会重置 Token（它仍可凭当前 Token 连接）。",
            parent=self.win,
        ):
            self.runtime.devices.remove(device_id)
            self._refresh_devices(force=True)
            self._flash("已移除设备")

    # ---------- 定时轮询
    def _tick(self) -> None:
        try:
            if not self.win.winfo_exists():
                return
            self._poll_firewall()
            self._tick_count += 1
            if self._tick_count % 3 == 0:
                self._refresh_devices()
            self._after_id = self.win.after(600, self._tick)
        except tk.TclError:
            pass

    def close(self) -> None:
        try:
            if self._after_id:
                self.win.after_cancel(self._after_id)
            if self._flash_after:
                self.win.after_cancel(self._flash_after)
        except tk.TclError:
            pass
        self._after_id = None
        try:
            self.win.destroy()
        except tk.TclError:
            pass


# ====================================================================== 设置窗口

PASTE_OPTIONS = [
    ("auto", "自动（剪贴板优先，失败回退 SendInput）"),
    ("clipboard", "剪贴板 + Ctrl+V"),
    ("direct", "SendInput Unicode 逐字"),
]
MODE_OPTIONS = [
    ("light", "轻整理（默认）"),
    ("raw", "原样直发（只清洗标记/表情）"),
]
HOST_ALL = "0.0.0.0"


class SettingsWindow:
    def __init__(self, root: tk.Tk, runtime: Runtime, on_restart_service: Callable[[], None] | None = None):
        self.root = root
        self.runtime = runtime
        self.on_restart_service = on_restart_service
        self.win = tk.Toplevel(root)
        self.win.title("瞬语 — 设置")
        self.win.configure(bg=COLORS["bg"])
        self.win.resizable(False, False)
        _setup_style(root)

        self._host_by_display: dict[str, str] = {}
        self._paste_by_display = {label: value for value, label in PASTE_OPTIONS}
        self._mode_by_display = {label: value for value, label in MODE_OPTIONS}
        self._fw_busy = False
        self._fw_result: bool | None = None
        self._after_id = None
        self._flash_after = None

        cfg = runtime.config
        self.port_var = tk.StringVar(value=str(cfg.port))
        self.host_var = tk.StringVar()
        self.paste_var = tk.StringVar(value=dict(PASTE_OPTIONS).get(cfg.paste_method, PASTE_OPTIONS[0][1]))
        self.restore_var = tk.BooleanVar(value=bool(cfg.restore_clipboard))
        self.delay_var = tk.StringVar(value=str(cfg.restore_delay_ms))
        self.mode_var = tk.StringVar(value=dict(MODE_OPTIONS).get(cfg.default_mode, MODE_OPTIONS[0][1]))
        self.keep_var = tk.BooleanVar(value=bool(cfg.keep_history))
        self.autostart_var = tk.BooleanVar(value=autostart.is_enabled())

        self._build()
        _center(self.win, 580, 800)
        self.win.protocol("WM_DELETE_WINDOW", self.close)
        self._check_firewall()
        self._tick()
        self.win.lift()
        self.win.focus_force()

    # ---------- 布局
    def _build(self) -> None:
        outer = tk.Frame(self.win, bg=COLORS["bg"], padx=22, pady=16)
        outer.pack(fill="both", expand=True)
        _label(outer, "设置", COLORS["ivory"], FONT_TITLE, COLORS["bg"]).pack(anchor="w", pady=(0, 4))

        # --- 服务
        sec = _section(outer, "服 务")
        r = tk.Frame(sec, bg=COLORS["panel"]); r.pack(fill="x")
        _label(r, "监听地址", COLORS["muted"], FONT_CN_SM, COLORS["panel"], width=14, anchor="w").pack(side="left")
        host_disp: list[str] = []
        self._host_by_display = {"0.0.0.0（全部网卡，推荐）": HOST_ALL}
        host_disp.append("0.0.0.0（全部网卡，推荐）")
        for it in list_local_ips():
            d = f"{it['ip']}（{it['adapter']}）"
            self._host_by_display[d] = it["ip"]
            host_disp.append(d)
        if cfg_host := self.runtime.config.host:
            if cfg_host not in self._host_by_display.values():
                d = f"{cfg_host}（当前）"
                self._host_by_display[d] = cfg_host
                host_disp.append(d)
        cur_host = next((d for d, ip in self._host_by_display.items() if ip == self.runtime.config.host), host_disp[0])
        self.host_var.set(cur_host)
        ttk.Combobox(r, textvariable=self.host_var, values=host_disp, state="readonly", style="Shunyu.TCombobox", width=38, font=FONT_CN).pack(side="left", padx=(0, 8))
        _label(r, "端口", COLORS["muted"], FONT_CN_SM, COLORS["panel"]).pack(side="left", padx=(8, 6))
        tk.Entry(r, textvariable=self.port_var, bg=COLORS["panel2"], fg=COLORS["ivory"], insertbackground=COLORS["ivory"], relief="flat", font=FONT_TECH, width=8).pack(side="left", ipady=3)
        _label(sec, "修改监听地址或端口后，需要重启本地服务（保存时会询问）。", COLORS["muted"], FONT_CN_SM, COLORS["panel"], anchor="w").pack(fill="x", pady=(8, 0))

        # --- 粘贴
        sec = _section(outer, "粘 贴")
        r = tk.Frame(sec, bg=COLORS["panel"]); r.pack(fill="x")
        _label(r, "粘贴方式", COLORS["muted"], FONT_CN_SM, COLORS["panel"], width=14, anchor="w").pack(side="left")
        ttk.Combobox(r, textvariable=self.paste_var, values=[label for _, label in PASTE_OPTIONS], state="readonly", style="Shunyu.TCombobox", width=40, font=FONT_CN).pack(side="left")
        r = tk.Frame(sec, bg=COLORS["panel"]); r.pack(fill="x", pady=(8, 0))
        tk.Checkbutton(r, text="粘贴后恢复原剪贴板", variable=self.restore_var, bg=COLORS["panel"], fg=COLORS["ivory"], selectcolor=COLORS["panel2"], activebackground=COLORS["panel"], activeforeground=COLORS["ivory"], font=FONT_CN, highlightthickness=0, bd=0).pack(side="left")
        _label(r, "恢复延迟", COLORS["muted"], FONT_CN_SM, COLORS["panel"]).pack(side="left", padx=(20, 6))
        tk.Entry(r, textvariable=self.delay_var, bg=COLORS["panel2"], fg=COLORS["ivory"], insertbackground=COLORS["ivory"], relief="flat", font=FONT_TECH, width=6).pack(side="left", ipady=3)
        _label(r, "毫秒", COLORS["muted"], FONT_CN_SM, COLORS["panel"]).pack(side="left", padx=(4, 0))

        # --- 整理与历史
        sec = _section(outer, "整理与历史")
        r = tk.Frame(sec, bg=COLORS["panel"]); r.pack(fill="x")
        _label(r, "整理强度", COLORS["muted"], FONT_CN_SM, COLORS["panel"], width=14, anchor="w").pack(side="left")
        ttk.Combobox(r, textvariable=self.mode_var, values=[label for _, label in MODE_OPTIONS], state="readonly", style="Shunyu.TCombobox", width=34, font=FONT_CN).pack(side="left")
        r = tk.Frame(sec, bg=COLORS["panel"]); r.pack(fill="x", pady=(8, 0))
        tk.Checkbutton(r, text="保留最近 20 条历史（关闭后清空并不再记录）", variable=self.keep_var, bg=COLORS["panel"], fg=COLORS["ivory"], selectcolor=COLORS["panel2"], activebackground=COLORS["panel"], activeforeground=COLORS["ivory"], font=FONT_CN, highlightthickness=0, bd=0).pack(side="left")
        _label(sec, "规则文件（YAML，可编辑）", COLORS["muted"], FONT_CN_SM, COLORS["panel"], anchor="w").pack(fill="x", pady=(8, 2))
        _label(sec, str(self.runtime.rules_file), COLORS["ivory"], FONT_CN_SM, COLORS["panel"], anchor="w", wraplength=510, justify="left").pack(fill="x")
        r = tk.Frame(sec, bg=COLORS["panel"]); r.pack(fill="x", pady=(6, 0))
        _btn(r, "打开规则文件", self._open_rules).pack(side="left")
        _btn(r, "重新加载规则", self._reload_rules).pack(side="left", padx=(8, 0))

        # --- 启动与网络
        sec = _section(outer, "启动与网络")
        r = tk.Frame(sec, bg=COLORS["panel"]); r.pack(fill="x")
        tk.Checkbutton(r, text="开机自动启动（最小化到托盘）", variable=self.autostart_var, bg=COLORS["panel"], fg=COLORS["ivory"], selectcolor=COLORS["panel2"], activebackground=COLORS["panel"], activeforeground=COLORS["ivory"], font=FONT_CN, highlightthickness=0, bd=0).pack(side="left")
        r = tk.Frame(sec, bg=COLORS["panel"]); r.pack(fill="x", pady=(8, 0))
        self.fw_label = _label(r, "", COLORS["muted"], FONT_CN_SM, COLORS["panel"], wraplength=390, justify="left", anchor="w")
        self.fw_label.pack(side="left")
        self.fw_btn = _btn(r, "添加防火墙规则…", self._add_firewall)
        self.fw_btn.pack(side="right")

        bottom = tk.Frame(outer, bg=COLORS["bg"])
        bottom.pack(fill="x", side="bottom", pady=(14, 0))
        _btn(bottom, "保存", self._save, kind="primary").pack(side="left")
        self.flash_label = _label(bottom, "", COLORS["green"], FONT_CN_SM, COLORS["bg"], anchor="w", justify="left")
        self.flash_label.pack(side="left", padx=(12, 0))
        _btn(bottom, "关闭", self.close).pack(side="right")

    # ---------- 操作
    def _flash(self, text: str, color: str | None = None) -> None:
        try:
            self.flash_label.config(text=text, fg=color or COLORS["green"])
            if self._flash_after:
                self.win.after_cancel(self._flash_after)
            self._flash_after = self.win.after(3500, self._clear_flash)
        except tk.TclError:
            pass

    def _clear_flash(self) -> None:
        try:
            self.flash_label.config(text="")
        except tk.TclError:
            pass
        self._flash_after = None

    def _open_rules(self) -> None:
        try:
            ensure_rules_file(self.runtime.rules_file)
            os.startfile(str(self.runtime.rules_file))  # type: ignore[attr-defined]
        except Exception as exc:  # noqa: BLE001
            messagebox.showerror("打开失败", f"无法打开规则文件：{exc}", parent=self.win)

    def _reload_rules(self) -> None:
        try:
            rules = self.runtime.reload_rules()
            self._flash(f"规则已重新加载（{len(rules)} 项）")
        except Exception as exc:  # noqa: BLE001
            self._flash(f"重新加载失败：{exc}", COLORS["red"])

    def _save(self) -> None:
        cfg = self.runtime.config
        try:
            port = int(self.port_var.get().strip())
            if not (1 <= port <= 65535):
                raise ValueError
        except ValueError:
            messagebox.showerror("端口无效", "端口需为 1–65535 的整数。", parent=self.win)
            return
        try:
            delay = int(self.delay_var.get().strip())
            if not (0 <= delay <= 5000):
                raise ValueError
        except ValueError:
            messagebox.showerror("延迟无效", "恢复延迟需为 0–5000 的整数（毫秒）。", parent=self.win)
            return

        host = self._host_by_display.get(self.host_var.get(), HOST_ALL)
        old_host, old_port = cfg.host, cfg.port
        cfg.port = port
        cfg.host = host
        cfg.paste_method = self._paste_by_display.get(self.paste_var.get(), "auto")
        cfg.restore_clipboard = bool(self.restore_var.get())
        cfg.restore_delay_ms = delay
        cfg.default_mode = self._mode_by_display.get(self.mode_var.get(), "light")
        cfg.keep_history = bool(self.keep_var.get())
        self.runtime.history.set_keep(cfg.keep_history)
        autostart.set_enabled(bool(self.autostart_var.get()))
        self.runtime.save_config()
        self.runtime._notify()

        if host != old_host or port != old_port:
            self._check_firewall()
            if self.on_restart_service and messagebox.askyesno(
                "需要重启服务", "监听地址或端口已修改，立即重启本地服务使其生效吗？", parent=self.win,
            ):
                self.on_restart_service()
                self._flash("已保存并重启服务")
            else:
                self._flash("已保存（重启客户端后生效）", COLORS["amber"])
        else:
            self._flash("设置已保存")

    # ---------- 防火墙
    def _check_firewall(self) -> None:
        port = self.runtime.config.port
        if firewall.firewall_rule_exists(port):
            self.fw_label.config(text=f"✓ 已放行入站端口 {port}（Windows 防火墙）", fg=COLORS["green"])
            self.fw_btn.pack_forget()
        else:
            self.fw_label.config(text=f"⚠ 未检测到入站规则（TCP {port}），手机可能连不上", fg=COLORS["amber"])
            self.fw_btn.config(state="normal", text="添加防火墙规则…")
            self.fw_btn.pack(side="right")

    def _add_firewall(self) -> None:
        if self._fw_busy:
            return
        self._fw_busy = True
        self._fw_result = None
        self.fw_btn.config(state="disabled", text="等待管理员确认…")
        port = self.runtime.config.port

        def run() -> None:
            self._fw_result = firewall.add_firewall_rule(port)

        threading.Thread(target=run, daemon=True, name="shunyu-fw").start()

    def _tick(self) -> None:
        try:
            if not self.win.winfo_exists():
                return
            if self._fw_busy and self._fw_result is not None:
                ok = self._fw_result
                self._fw_busy = False
                self._fw_result = None
                self.fw_btn.config(state="normal", text="添加防火墙规则…")
                self._check_firewall()
                self._flash("防火墙规则已就绪" if ok else "未添加成功（可能取消了管理员确认）", COLORS["green"] if ok else COLORS["red"])
            self._after_id = self.win.after(500, self._tick)
        except tk.TclError:
            pass

    def close(self) -> None:
        try:
            if self._after_id:
                self.win.after_cancel(self._after_id)
            if self._flash_after:
                self.win.after_cancel(self._flash_after)
        except tk.TclError:
            pass
        self._after_id = None
        try:
            self.win.destroy()
        except tk.TclError:
            pass


# ====================================================================== 历史窗口

class HistoryWindow:
    def __init__(self, root: tk.Tk, runtime: Runtime):
        self.root = root
        self.runtime = runtime
        self.win = tk.Toplevel(root)
        self.win.title("瞬语 — 最近历史")
        self.win.configure(bg=COLORS["bg"])
        self.win.resizable(False, False)
        _setup_style(root)
        self._items: list[dict] = []
        self._build()
        self.refresh()
        _center(self.win, 680, 480)
        self.win.protocol("WM_DELETE_WINDOW", self.close)
        self.win.lift()
        self.win.focus_force()

    def _build(self) -> None:
        outer = tk.Frame(self.win, bg=COLORS["bg"], padx=22, pady=16)
        outer.pack(fill="both", expand=True)
        _label(outer, "最近历史", COLORS["ivory"], FONT_TITLE, COLORS["bg"]).pack(anchor="w")
        _label(outer, "最多 20 条（不含音频与原文）。双击复制；关闭“保留历史”后不再记录。", COLORS["muted"], FONT_CN_SM, COLORS["bg"], wraplength=620, justify="left").pack(anchor="w", pady=(4, 10))
        self.tree = ttk.Treeview(outer, columns=("sent", "time", "text"), show="headings", height=11, selectmode="browse")
        self.tree.heading("sent", text="状态")
        self.tree.heading("time", text="时间")
        self.tree.heading("text", text="文本")
        self.tree.column("sent", width=64, anchor="center", stretch=False)
        self.tree.column("time", width=130, anchor="center", stretch=False)
        self.tree.column("text", width=430, anchor="w")
        self.tree.pack(fill="both", expand=True)
        self.tree.bind("<Double-1>", lambda e: self._copy_selected())
        bottom = tk.Frame(outer, bg=COLORS["bg"])
        bottom.pack(fill="x", pady=(10, 0))
        _btn(bottom, "复制选中", self._copy_selected).pack(side="left")
        _btn(bottom, "清空", self._clear, kind="danger").pack(side="left", padx=(8, 0))
        self.status_label = _label(bottom, "", COLORS["green"], FONT_CN_SM, COLORS["bg"])
        self.status_label.pack(side="left", padx=(12, 0))
        _btn(bottom, "关闭", self.close).pack(side="right")

    def refresh(self) -> None:
        for iid in self.tree.get_children():
            self.tree.delete(iid)
        self._items = self.runtime.history.list()
        if not self._items:
            self.tree.insert("", "end", iid="__empty__", values=("—", "—", "暂无历史"))
            return
        for i, it in enumerate(self._items):
            text = (it.get("text") or "").replace("\n", " ⏎ ")
            self.tree.insert("", "end", iid=f"h{i}", values=("✓ 已发送" if it.get("sent") else "… 预览", _fmt_ts(it.get("ts", 0)), text))

    def _selected_text(self) -> str | None:
        sel = self.tree.selection()
        if not sel or not sel[0].startswith("h") or sel[0] == "__empty__":
            return None
        try:
            idx = int(sel[0][1:])
            return self._items[idx].get("text")
        except (ValueError, IndexError):
            return None

    def _copy_selected(self) -> None:
        text = self._selected_text()
        if not text:
            self.status_label.config(text="请先选择一条", fg=COLORS["amber"])
            return
        ok = set_clipboard_text(text)
        self.status_label.config(text="已复制到剪贴板" if ok else "复制失败", fg=COLORS["green"] if ok else COLORS["red"])

    def _clear(self) -> None:
        if not self._items:
            return
        if messagebox.askyesno("清空历史", "清空全部最近历史？此操作不可撤销。", parent=self.win):
            self.runtime.history.clear()
            self.refresh()
            self.status_label.config(text="已清空", fg=COLORS["muted"])

    def close(self) -> None:
        try:
            self.win.destroy()
        except tk.TclError:
            pass
