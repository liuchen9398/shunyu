"""瞬语 — 运行时状态：模型、规则、历史、设备、暂停、注入（供 HTTP 服务与托盘共用）。"""
from __future__ import annotations

import logging
import secrets
import threading
import time
from pathlib import Path
from typing import Any, Callable

from .asr import SenseVoiceASR
from .config import Config, app_data_dir, config_path, reset_token, save_config
from .devices import DeviceStore
from .history import HistoryStore
from .injector import inject_text
from .rules import ensure_rules_file, load_rules_file

logger = logging.getLogger("shunyu")

PENDING_TTL = 120.0


class Runtime:
    def __init__(
        self,
        config: Config,
        *,
        asr: Any = None,
        data_dir: Path | str | None = None,
        config_file: Path | str | None = None,
        load_model: bool = True,
    ):
        self.config = config
        self.config_file = Path(config_file) if config_file else config_path()
        self.data_dir = Path(data_dir) if data_dir else app_data_dir()
        self.data_dir.mkdir(parents=True, exist_ok=True)
        self.rules_file = self.data_dir / "rules.yaml"

        self.history = HistoryStore(self.data_dir / "history.json", keep=config.keep_history)
        self.devices = DeviceStore(self.data_dir / "devices.json")

        self.paused = bool(config.paused)
        self.pending: dict[str, dict] = {}
        self.lock = threading.Lock()  # 串行处理 + 注入锁；非阻塞抢锁用于 409 busy
        self.state_lock = threading.RLock()
        self.on_change: Callable[[], None] | None = None  # 状态变化回调（托盘刷新图标）

        self.warmup_ms = 0.0
        if asr is not None:
            self.asr = asr
        elif load_model:
            logger.info("加载 SenseVoiceSmall 模型 ...")
            self.asr = SenseVoiceASR(config.model_dir, config.num_threads)
            logger.info("模型加载完成（%.0f ms）", getattr(self.asr, "load_ms", 0.0))
            if config.warmup:
                try:
                    self.warmup_ms = float(self.asr.warmup())
                    logger.info("模型预热完成（%.0f ms）", self.warmup_ms)
                except Exception:  # noqa: BLE001
                    logger.exception("模型预热失败（不影响正常使用）")
        else:
            self.asr = None

        ensure_rules_file(self.rules_file)
        self._rules: dict[str, Any] = {}
        self.reload_rules(initial=True)

    # ------------------------------------------------------------ 基本信息

    @property
    def load_ms(self) -> float:
        return float(getattr(self.asr, "load_ms", 0.0))

    def check_token(self, token: str) -> bool:
        return bool(token) and secrets.compare_digest(str(token), str(self.config.token))

    def touch_device(self, device_id: str | None, name: str | None) -> None:
        self.devices.touch(device_id, name)

    # ------------------------------------------------------------ 规则

    def reload_rules(self, initial: bool = False) -> dict[str, Any]:
        engine = load_rules_file(self.rules_file, ensure=True)
        inline = self.config.rules if isinstance(self.config.rules, dict) else {}
        if inline:
            protected = list(engine.get("protect_words", [])) + list(inline.get("protect_words", []))
            engine.update({k: v for k, v in inline.items() if k != "protect_words"})
            engine["protect_words"] = protected
        self._rules = engine
        if not initial:
            logger.info("[rules] 已重新加载 %s", self.rules_file)
        return dict(engine)

    def effective_rules(self) -> dict[str, Any]:
        return dict(self._rules)

    def templates_public(self) -> list[dict[str, str]]:
        """返回给手机端 /api/health 的模板列表（只含 id 与名称）。"""
        out: list[dict[str, str]] = []
        for tpl in self._rules.get("templates") or []:
            if isinstance(tpl, dict) and tpl.get("id"):
                out.append({"id": str(tpl["id"]), "name": str(tpl.get("name") or tpl["id"])})
        return out

    # ------------------------------------------------------------ 状态

    def set_paused(self, paused: bool) -> None:
        self.paused = bool(paused)
        self.config.paused = self.paused  # 运行态，不持久化
        logger.info("[state] paused=%s", self.paused)
        self._notify()

    def toggle_paused(self) -> bool:
        self.set_paused(not self.paused)
        return self.paused

    def _notify(self) -> None:
        cb = self.on_change
        if cb:
            try:
                cb()
            except Exception:  # noqa: BLE001
                logger.exception("on_change 回调失败")

    # ------------------------------------------------------------ 配对 / 配置

    def reset_token(self, clear_devices: bool = True) -> str:
        token = reset_token(self.config, self.config_file)
        if clear_devices:
            self.devices.clear()
        logger.info("[pair] token reset")
        return token

    def save_config(self) -> None:
        save_config(self.config, self.config_file)

    # ------------------------------------------------------------ 待发送 / 注入

    def add_pending(self, uid: str, text: str) -> None:
        with self.state_lock:
            self.pending[uid] = {"text": text, "ts": time.time()}

    def pop_pending(self, uid: str) -> dict | None:
        with self.state_lock:
            return self.pending.pop(uid, None)

    def gc_pending(self) -> None:
        now = time.time()
        with self.state_lock:
            for key in [k for k, v in self.pending.items() if now - v["ts"] > PENDING_TTL]:
                self.pending.pop(key, None)

    def do_inject(self, text: str) -> dict:
        if self.config.dry_run:
            return {"ok": True, "method": "dry_run"}
        method = self.config.paste_method
        if method not in ("auto", "clipboard", "direct"):
            method = "auto"
        if method == "auto":
            method = "clipboard"  # inject_text 的 clipboard 已含 SendInput 失败回退
        info = inject_text(
            text,
            method=method,
            restore_clipboard=self.config.restore_clipboard,
            restore_delay_ms=self.config.restore_delay_ms,
            smart_restore=self.config.clipboard_smart_restore,
        )
        if not info.get("ok"):
            logger.warning(
                "[inject] 失败 method=%s error=%s detail=%s fg=%s",
                info.get("method"), info.get("error"), info.get("detail"), info.get("foreground"),
            )
        return info
