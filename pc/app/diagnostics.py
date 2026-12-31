"""瞬语 — 诊断日志导出（打包日志 + 脱敏环境摘要为 zip，便于排查问题）。"""
from __future__ import annotations

import logging
import os
import platform
import sys
import time
import zipfile
from pathlib import Path

from . import firewall
from .config import APP_NAME, VERSION, list_local_ips, log_path

logger = logging.getLogger("shunyu")


def desktop_dir() -> Path:
    """尽量找到用户桌面目录（支持 OneDrive/重定向）；失败时回退到用户主目录。"""
    try:
        if sys.platform == "win32":
            import winreg

            with winreg.OpenKey(
                winreg.HKEY_CURRENT_USER,
                r"Software\Microsoft\Windows\CurrentVersion\Explorer\User Shell Folders",
            ) as key:
                raw, _ = winreg.QueryValueEx(key, "Desktop")
                if raw:
                    p = Path(os.path.expandvars(str(raw)))
                    if p.is_dir():
                        return p
    except Exception:  # noqa: BLE001
        pass
    for candidate in (Path.home() / "Desktop", Path.home() / "OneDrive" / "Desktop"):
        if candidate.is_dir():
            return candidate
    return Path.home()


def _log_file_for(runtime) -> Path:
    data_dir = getattr(runtime, "data_dir", None)
    if data_dir:
        return Path(data_dir) / "logs" / "shunyu.log"
    return log_path()


def _collect_summary(runtime, config, lp: Path) -> str:
    lines: list[str] = []
    add = lines.append
    add("瞬语 诊断摘要（自动生成；不含配对 Token、历史文本原文、设备 ID 与音频）")
    add("=" * 62)
    add(f"生成时间    : {time.strftime('%Y-%m-%d %H:%M:%S')}")
    add(f"客户端版本  : {VERSION}")
    add(f"系统        : {platform.platform()}")
    add(f"Python      : {sys.version.split()[0]}  ({sys.executable})")
    add(f"主机名      : {platform.node()}")
    add("")
    add("[服务]")
    add(f"监听        : {config.host}:{config.port}")
    add(f"运行状态    : paused={getattr(runtime, 'paused', None)}  dry_run={config.dry_run}")
    add(f"配对 Token  : 已隐藏（长度 {len(config.token or '')}）")
    add(f"开机自启    : 见托盘菜单 / 注册表 HKCU Run")
    add(f"全局热键    : {'开启' if config.hotkey_enabled else '关闭'}（Ctrl+Alt+Space）")
    add("")
    add("[模型]")
    add(f"模型目录    : {config.model_dir}")
    add(f"目录存在    : {Path(config.model_dir).is_dir()}")
    add(f"线程数      : {config.num_threads}")
    add(f"加载耗时    : {getattr(runtime, 'load_ms', 0.0):.1f} ms")
    add(f"预热耗时    : {getattr(runtime, 'warmup_ms', 0.0):.1f} ms  (warmup={config.warmup})")
    add("")
    add("[粘贴]")
    add(f"方式        : {config.paste_method}")
    add(f"恢复剪贴板  : restore={config.restore_clipboard}  smart={config.clipboard_smart_restore}  delay={config.restore_delay_ms}ms")
    add(f"当前用户管理员: {_is_admin()}")
    add("")
    add("[规则与数据]")
    rules_file = getattr(runtime, "rules_file", None)
    if rules_file is not None:
        add(f"规则文件    : {rules_file}  (存在={Path(rules_file).exists()})")
    try:
        rules = runtime.effective_rules()
        templates = [str(t.get("id")) for t in (rules.get("templates") or []) if isinstance(t, dict)]
        add(f"规则键数量  : {len(rules)}  dictionary={len(rules.get('dictionary') or [])}  templates={templates}")
    except Exception as exc:  # noqa: BLE001
        add(f"规则读取失败: {exc}")
    try:
        add(f"历史条数    : {len(runtime.history.list())}  (keep_history={config.keep_history})")
    except Exception as exc:  # noqa: BLE001
        add(f"历史读取失败: {exc}")
    try:
        add(f"已配对设备数: {len(runtime.devices.list())}")
    except Exception as exc:  # noqa: BLE001
        add(f"设备读取失败: {exc}")
    add("")
    add("[网络与防火墙]")
    try:
        for it in list_local_ips():
            tag = " 当前上网" if it.get("is_default_route") else ""
            add(f"本机 IP     : {it.get('ip')}  ({it.get('adapter')}{tag})")
    except Exception as exc:  # noqa: BLE001
        add(f"IP 枚举失败 : {exc}")
    try:
        add(f"防火墙规则  : exists={firewall.firewall_rule_exists(config.port)}  (TCP {config.port})")
    except Exception as exc:  # noqa: BLE001
        add(f"防火墙检测失败: {exc}")
    add("")
    add("[日志文件]")
    add(f"日志路径    : {lp}")
    if lp.exists():
        try:
            add(f"日志大小    : {lp.stat().st_size} bytes")
        except OSError:
            pass
    return "\n".join(lines) + "\n"


def _is_admin() -> bool:
    try:
        from .injector import is_self_elevated

        return bool(is_self_elevated())
    except Exception:  # noqa: BLE001
        return False


def export_diagnostics(runtime, config, dest_dir: Path | str | None = None) -> Path:
    """生成诊断 zip 并返回路径。包含 summary.txt 与 logs/ 下的日志文件。"""
    dest = Path(dest_dir) if dest_dir else desktop_dir()
    dest.mkdir(parents=True, exist_ok=True)
    stamp = time.strftime("%Y%m%d-%H%M%S")
    zip_path = dest / f"{APP_NAME}-diag-{stamp}.zip"
    lp = _log_file_for(runtime)
    summary = _collect_summary(runtime, config, lp)

    log_files: list[tuple[str, Path]] = []
    if lp.exists():
        log_files.append((f"logs/{lp.name}", lp))
        for i in range(1, 4):
            rotated = lp.with_name(lp.name + f".{i}")
            if rotated.exists():
                log_files.append((f"logs/{rotated.name}", rotated))

    with zipfile.ZipFile(zip_path, "w", compression=zipfile.ZIP_DEFLATED) as zf:
        zf.writestr("summary.txt", summary)
        for arcname, src in log_files:
            try:
                zf.write(src, arcname=arcname)
            except OSError:
                logger.debug("诊断包跳过日志文件 %s", src, exc_info=True)
    logger.info("[diag] 诊断包已导出：%s（%d 个日志文件）", zip_path, len(log_files))
    return zip_path
