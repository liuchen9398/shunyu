"""瞬语 — Windows 防火墙规则检测与引导添加（UIPI/管理员提示）。"""
from __future__ import annotations

import logging
import subprocess
import tempfile
from pathlib import Path

logger = logging.getLogger("shunyu")

RULE_NAME = "Shunyu PC"
LEGACY_RULE_NAME = "Shunyu PC M0 (TCP 17890)"


def _netsh_show(name: str) -> subprocess.CompletedProcess:
    return subprocess.run(
        ["netsh", "advfirewall", "firewall", "show", "rule", f"name={name}"],
        capture_output=True,
        timeout=10,
    )


def parse_rule_output(output: bytes, port: int) -> bool:
    """判断 netsh 输出是否对应指定允许端口的规则。

    netsh 输出是本地化文本（中文系统为 GBK），只做 ASCII 端口数字匹配。
    """
    if not output:
        return False
    port_bytes = str(int(port)).encode("ascii")
    return port_bytes in output


def firewall_rule_exists(port: int = 17890) -> bool:
    """检测是否已有本产品的入站放行规则（兼容 M0 的旧规则名）。"""
    port = int(port)
    names = [RULE_NAME]
    if port == 17890:
        names.append(LEGACY_RULE_NAME)
    for name in names:
        try:
            r = _netsh_show(name)
        except Exception as exc:  # noqa: BLE001
            logger.debug("[firewall] netsh failed: %s", exc)
            continue
        if r.returncode == 0 and parse_rule_output(r.stdout or b"", port):
            return True
    return False


def _rule_script(port: int) -> str:
    return (
        '$ErrorActionPreference = "Stop"\n'
        f'Remove-NetFirewallRule -DisplayName "{RULE_NAME}" -ErrorAction SilentlyContinue\n'
        'New-NetFirewallRule -DisplayName "' + RULE_NAME + '" '
        '-Description "Shunyu: allow iPhone to reach the local ASR server (same subnet only)" '
        f"-Direction Inbound -Action Allow -Protocol TCP -LocalPort {int(port)} "
        "-Profile Private,Public -RemoteAddress LocalSubnet | Out-Null\n"
    )


def build_launch_script(port: int, add_script_path: Path) -> str:
    """生成用于提权（UAC）执行添加规则脚本的启动脚本。"""
    p = str(add_script_path).replace("'", "''")
    return (
        "Start-Process powershell.exe -Verb RunAs -WindowStyle Hidden -Wait "
        f"-ArgumentList '-NoProfile','-ExecutionPolicy','Bypass','-File','{p}'\n"
    )


def add_firewall_rule(port: int = 17890, timeout: int = 180) -> bool:
    """弹 UAC 提权添加/更新防火墙规则（阻塞直到用户响应）。返回规则是否就绪。"""
    port = int(port)
    tmp = Path(tempfile.gettempdir())
    add_ps1 = tmp / "shunyu_fw_add.ps1"
    launch_ps1 = tmp / "shunyu_fw_launch.ps1"
    add_ps1.write_text(_rule_script(port), encoding="utf-8-sig")
    launch_ps1.write_text(build_launch_script(port, add_ps1), encoding="utf-8-sig")
    try:
        subprocess.run(
            ["powershell.exe", "-NoProfile", "-ExecutionPolicy", "Bypass", "-WindowStyle", "Hidden", "-File", str(launch_ps1)],
            capture_output=True,
            timeout=timeout,
        )
    except Exception as exc:  # noqa: BLE001
        logger.warning("[firewall] 添加规则失败: %s", exc)
        return False
    ok = firewall_rule_exists(port)
    logger.info("[firewall] 添加规则 port=%s ok=%s", port, ok)
    return ok
