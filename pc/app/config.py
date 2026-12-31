"""瞬语 M0 — Windows 端配置。"""
from __future__ import annotations

import json
import secrets
import socket
from dataclasses import dataclass, field, asdict
from pathlib import Path

PC_DIR = Path(__file__).resolve().parent.parent
CONFIG_PATH = PC_DIR / "config.json"
MODEL_DIR = PC_DIR / "models" / "sherpa-onnx-sense-voice-zh-en-ja-ko-yue-2024-07-17"


def _default_token() -> str:
    return secrets.token_hex(16)  # 32 位 hex


@dataclass
class Config:
    host: str = "0.0.0.0"
    port: int = 17890
    token: str = ""
    pc_name: str = field(default_factory=lambda: socket.gethostname())
    model_dir: str = str(MODEL_DIR)
    num_threads: int = 4
    paste_method: str = "clipboard"  # clipboard | direct
    restore_clipboard: bool = True
    restore_delay_ms: int = 250
    dry_run: bool = False  # 真：不执行实际粘贴（测试用）
    paused: bool = False
    max_audio_seconds: int = 60
    max_audio_bytes: int = 2 * 1024 * 1024
    rules: dict = field(default_factory=dict)

    def to_json(self) -> dict:
        return asdict(self)


def load_config(path: Path = CONFIG_PATH) -> Config:
    """读取 config.json；不存在则生成（含随机 token）并写回。"""
    cfg = Config()
    if path.exists():
        try:
            data = json.loads(path.read_text(encoding="utf-8"))
            for k, v in data.items():
                if hasattr(cfg, k) and v is not None:
                    setattr(cfg, k, v)
        except Exception as exc:  # 损坏配置回退默认值
            print(f"[config] 读取失败，使用默认配置: {exc}")
    if not cfg.token:
        cfg.token = _default_token()
    # 写回（保留/补齐 token）
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(json.dumps(cfg.to_json(), ensure_ascii=False, indent=2), encoding="utf-8")
    return cfg


def get_local_ipv4() -> list[tuple[str, str]]:
    """返回 [(ip, adapter 标题)]，过滤回环与 APIPA；可能包含虚拟网卡。"""
    ips: list[tuple[str, str]] = []
    try:
        import socket as _s
        # 通过 UDP 连接 8.8.8.8 获取默认路由网卡 IP（不真正发包）
        try:
            tmp = _s.socket(_s.AF_INET, _s.SOCK_DGRAM)
            tmp.connect(("8.8.8.8", 80))
            primary = tmp.getsockname()[0]
            tmp.close()
            if primary and not primary.startswith("127."):
                ips.append((primary, "default-route"))
        except Exception:
            pass
        host = _s.gethostname()
        for info in _s.getaddrinfo(host, None, _s.AF_INET):
            ip = info[4][0]
            if ip.startswith("127.") or ip.startswith("169.254."):
                continue
            if all(ip != x[0] for x in ips):
                ips.append((ip, host))
    except Exception:
        pass
    return ips
