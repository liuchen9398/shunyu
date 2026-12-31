"""瞬语 — Windows 端配置（M1）。

配置目录默认 `%APPDATA%\\shunyu`（可用环境变量 `SHUNYU_APP_DIR` 覆盖，便于测试）：
    config.json   运行配置
    rules.yaml    规则整理配置（可编辑）
    history.json  最近历史（最多 20 条）
    devices.json  已配对设备
    logs\\shunyu.log  轮转日志

M0 的旧配置 `pc/config.json` 会在首次启动时自动迁移（保留 token）。
"""
from __future__ import annotations

import ipaddress
import json
import os
import secrets
import socket
from dataclasses import asdict, dataclass, field, fields
from pathlib import Path

PC_DIR = Path(__file__).resolve().parent.parent
LEGACY_CONFIG_PATH = PC_DIR / "config.json"
MODEL_DIR = PC_DIR / "models" / "sherpa-onnx-sense-voice-zh-en-ja-ko-yue-2024-07-17"

APP_NAME = "shunyu"
VERSION = "0.3.0-m2"

PASTE_METHODS = ("auto", "clipboard", "direct")
MODES = ("light", "raw")


# ---------------------------------------------------------------- 路径

def app_data_dir() -> Path:
    override = os.environ.get("SHUNYU_APP_DIR")
    if override:
        return Path(override)
    appdata = os.environ.get("APPDATA")
    if appdata:
        return Path(appdata) / APP_NAME
    return Path.home() / ".shunyu"


def config_path() -> Path:
    return app_data_dir() / "config.json"


def rules_path() -> Path:
    return app_data_dir() / "rules.yaml"


def history_path() -> Path:
    return app_data_dir() / "history.json"


def devices_path() -> Path:
    return app_data_dir() / "devices.json"


def log_dir() -> Path:
    return app_data_dir() / "logs"


def log_path() -> Path:
    return log_dir() / "shunyu.log"


# ---------------------------------------------------------------- 配置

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
    paste_method: str = "auto"  # auto（剪贴板优先，失败回退）| clipboard | direct
    restore_clipboard: bool = True
    clipboard_smart_restore: bool = True  # 只有剪贴板仍是本次写入的文本时才恢复原内容
    restore_delay_ms: int = 250
    default_mode: str = "light"  # light | raw
    keep_history: bool = True
    warmup: bool = True  # 模型加载后用静音样本预热一次
    hotkey_enabled: bool = True  # 全局快捷键 Ctrl+Alt+Space 暂停/恢复
    max_audio_seconds: int = 60
    max_audio_bytes: int = 2 * 1024 * 1024
    rules: dict = field(default_factory=dict)  # 兼容 M0 的内联规则覆盖（额外合并到 rules.yaml 之上）
    # 以下为运行时字段（不写入配置文件）
    paused: bool = field(default=False, compare=False)
    dry_run: bool = field(default=False, compare=False)

    def to_json(self) -> dict:
        data = asdict(self)
        data.pop("dry_run", None)
        data.pop("paused", None)
        return data


def _sanitize(cfg: Config) -> None:
    """校验配置，非法值回退默认。"""
    defaults = Config()

    if not isinstance(cfg.host, str) or not cfg.host.strip():
        cfg.host = defaults.host
    try:
        cfg.port = int(cfg.port)
        if not (1 <= cfg.port <= 65535):
            raise ValueError
    except Exception:
        cfg.port = defaults.port
    if not isinstance(cfg.token, str) or not cfg.token.strip():
        cfg.token = _default_token()
    cfg.token = cfg.token.strip()
    if not isinstance(cfg.pc_name, str) or not cfg.pc_name.strip():
        cfg.pc_name = defaults.pc_name
    if cfg.paste_method not in PASTE_METHODS:
        # M0 的旧值 "clipboard" 仍然有效；其余非法值回退 auto
        cfg.paste_method = "auto"
    if cfg.default_mode not in MODES:
        cfg.default_mode = "light"
    try:
        cfg.num_threads = max(1, min(16, int(cfg.num_threads)))
    except Exception:
        cfg.num_threads = defaults.num_threads
    try:
        cfg.restore_delay_ms = max(0, min(5000, int(cfg.restore_delay_ms)))
    except Exception:
        cfg.restore_delay_ms = defaults.restore_delay_ms
    try:
        cfg.max_audio_seconds = max(1, min(60, int(cfg.max_audio_seconds)))
    except Exception:
        cfg.max_audio_seconds = defaults.max_audio_seconds
    try:
        cfg.max_audio_bytes = max(1024, int(cfg.max_audio_bytes))
    except Exception:
        cfg.max_audio_bytes = defaults.max_audio_bytes
    cfg.restore_clipboard = bool(cfg.restore_clipboard)
    cfg.clipboard_smart_restore = bool(cfg.clipboard_smart_restore)
    cfg.keep_history = bool(cfg.keep_history)
    cfg.warmup = bool(cfg.warmup)
    cfg.hotkey_enabled = bool(cfg.hotkey_enabled)
    if not isinstance(cfg.rules, dict):
        cfg.rules = {}


def save_config(cfg: Config, path: Path | None = None) -> Path:
    path = Path(path) if path else config_path()
    path.parent.mkdir(parents=True, exist_ok=True)
    tmp = path.with_suffix(path.suffix + ".tmp")
    tmp.write_text(json.dumps(cfg.to_json(), ensure_ascii=False, indent=2), encoding="utf-8")
    os.replace(tmp, path)
    return path


def load_config(
    path: Path | None = None,
    legacy_path: Path | None = None,
    *,
    migrate_legacy: bool = True,
) -> Config:
    """读取 config.json；不存在则生成（含随机 token）并写回。

    新路径不存在但旧 `pc/config.json` 存在时自动迁移（保留 token 等，忽略 M0 的 dry_run）。
    损坏的配置回退默认值。
    """
    if path is None:
        path = config_path()
        if legacy_path is None:
            legacy_path = LEGACY_CONFIG_PATH  # 默认配置位置：首次启动自动迁移 M0 旧配置
    else:
        path = Path(path)
    cfg = Config()
    data: dict = {}

    legacy_exists = (
        migrate_legacy
        and legacy_path is not None
        and Path(legacy_path).exists()
        and Path(legacy_path).resolve() != path.resolve()
    )
    if path.exists():
        try:
            loaded = json.loads(path.read_text(encoding="utf-8"))
            if isinstance(loaded, dict):
                data = loaded
        except Exception as exc:  # 损坏配置回退默认值
            print(f"[config] 读取失败，使用默认配置: {exc}")
    elif legacy_exists:
        try:
            loaded = json.loads(Path(legacy_path).read_text(encoding="utf-8"))
            if isinstance(loaded, dict):
                data = loaded
                print(f"[config] 已从旧配置迁移: {legacy_path} -> {path}")
        except Exception as exc:
            print(f"[config] 旧配置读取失败，使用默认配置: {exc}")

    valid_keys = {f.name for f in fields(Config)}
    for k, v in data.items():
        if k in ("dry_run", "paused"):
            continue
        if k in valid_keys and v is not None:
            setattr(cfg, k, v)

    # 旧版 M0 配置里没有 default_mode / keep_history：使用默认值即可
    _sanitize(cfg)
    save_config(cfg, path)
    return cfg


def reset_token(cfg: Config, path: Path | None = None) -> str:
    cfg.token = _default_token()
    save_config(cfg, path)
    return cfg.token


# ---------------------------------------------------------------- 本机 IP

_VIRTUAL_HINTS = (
    "vmware", "virtualbox", "vbox", "hyper-v", "vethernet", "wsl", "docker", "loopback",
    "tailscale", "zerotier", "wireguard", "wintun", "tap-", "tun", "utun", "npcap",
    "bluetooth", "clash", "mihomo", "meta", "nodebabylink", "wghub", "vpn", "teredo",
    "isatap", "pseudo", "wan miniport", "sangfor", "easyconnect", "bluetooth",
)
_WIFI_HINTS = ("wlan", "wi-fi", "wifi", "wireless", "无线")
_WIRED_HINTS = ("以太网", "ethernet", "eth", "lan", "本地连接")


def _is_virtual_adapter(adapter: str) -> bool:
    low = adapter.lower()
    return any(h in low for h in _VIRTUAL_HINTS)


def _is_private_ipv4(ip: str) -> bool:
    try:
        addr = ipaddress.ip_address(ip)
    except ValueError:
        return False
    if not isinstance(addr, ipaddress.IPv4Address):
        return False
    if ip.startswith("127.") or ip.startswith("169.254.") or ip == "0.0.0.0":
        return False
    # 100.64.0.0/10（CGNAT）不算局域网
    if addr in ipaddress.ip_network("100.64.0.0/10"):
        return False
    return addr.is_private


def _bucket(adapter: str) -> int:
    low = adapter.lower()
    if any(h in low for h in _WIFI_HINTS):
        return 10
    if any(h in low for h in _WIRED_HINTS):
        return 20
    return 30


def _default_route_ip() -> str | None:
    try:
        tmp = socket.socket(socket.AF_INET, socket.SOCK_DGRAM)
        try:
            tmp.connect(("8.8.8.8", 80))  # 不真正发包
            ip = tmp.getsockname()[0]
        finally:
            tmp.close()
        if ip and not ip.startswith("127."):
            return ip
    except Exception:
        pass
    return None


def list_local_ips() -> list[dict]:
    """列出本机候选 IPv4（给配对窗口用）。

    返回按推荐顺序排序的列表：[{ip, adapter, bucket, is_default_route}]。
    优先 Wi‑Fi / 有线真实网卡，过滤 VMware/Hyper-V/Loopback/VPN 等虚拟网卡；
    若过滤后为空则回退为全部候选。
    """
    default_ip = _default_route_ip()
    candidates: list[dict] = []
    try:
        import psutil  # 延迟导入

        stats = psutil.net_if_stats()
        for adapter, addrs in psutil.net_if_addrs().items():
            st = stats.get(adapter)
            if st is not None and not st.isup:
                continue
            for a in addrs:
                if a.family != socket.AF_INET:
                    continue
                ip = a.address
                if not _is_private_ipv4(ip):
                    continue
                candidates.append({
                    "ip": ip,
                    "adapter": adapter,
                    "bucket": _bucket(adapter),
                    "is_default_route": ip == default_ip,
                    "_virtual": _is_virtual_adapter(adapter),
                })
    except Exception:
        candidates = []

    if not candidates:
        # 回退：socket 主机名解析（可能只有默认路由 IP）
        try:
            seen: set[str] = set()
            for info in socket.getaddrinfo(socket.gethostname(), None, socket.AF_INET):
                ip = info[4][0]
                if _is_private_ipv4(ip) and ip not in seen:
                    seen.add(ip)
                    candidates.append({
                        "ip": ip,
                        "adapter": socket.gethostname(),
                        "bucket": 30,
                        "is_default_route": ip == default_ip,
                        "_virtual": False,
                    })
        except Exception:
            pass

    real = [c for c in candidates if not c["_virtual"]]
    chosen = real if real else candidates
    # 去重
    uniq: dict[str, dict] = {}
    for c in chosen:
        uniq.setdefault(c["ip"], c)
    result = [
        {"ip": c["ip"], "adapter": c["adapter"], "bucket": c["bucket"], "is_default_route": c["is_default_route"]}
        for c in sorted(uniq.values(), key=lambda x: (x["bucket"], not x["is_default_route"], x["ip"]))
    ]
    return result


def get_local_ipv4() -> list[tuple[str, str]]:
    """兼容 M0：返回 [(ip, adapter)]，按推荐顺序。"""
    return [(x["ip"], x["adapter"]) for x in list_local_ips()]
