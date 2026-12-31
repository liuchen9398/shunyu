"""瞬语 — 已配对设备列表（按请求头 X-Device-Id / X-Device-Name 自动登记）。"""
from __future__ import annotations

import json
import os
import threading
import time
from pathlib import Path


def _atomic_write(path: Path, data) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    tmp = path.with_suffix(path.suffix + ".tmp")
    tmp.write_text(json.dumps(data, ensure_ascii=False, indent=2), encoding="utf-8")
    os.replace(tmp, path)


class DeviceStore:
    def __init__(self, path: Path):
        self.path = Path(path)
        self._lock = threading.RLock()
        self._devices: list[dict] = []
        self._load()

    def _load(self) -> None:
        if not self.path.exists():
            return
        try:
            data = json.loads(self.path.read_text(encoding="utf-8"))
        except Exception:
            return
        if not isinstance(data, list):
            return
        devices = []
        for d in data:
            if isinstance(d, dict) and d.get("id"):
                devices.append({
                    "id": str(d.get("id")),
                    "name": str(d.get("name") or "未知设备"),
                    "first_seen": float(d.get("first_seen") or 0),
                    "last_seen": float(d.get("last_seen") or 0),
                })
        self._devices = devices

    def _save(self) -> None:
        try:
            _atomic_write(self.path, self._devices)
        except OSError:
            pass

    def touch(self, device_id: str | None, name: str | None = None) -> None:
        """登记一次成功请求；没有 device_id（M0 客户端）时忽略。"""
        if not device_id:
            return
        device_id = str(device_id).strip()[:128]
        if not device_id:
            return
        now = time.time()
        name = (str(name).strip()[:80] if name else "")
        with self._lock:
            existing = next((d for d in self._devices if d["id"] == device_id), None)
            if existing:
                if name:
                    existing["name"] = name
                existing["last_seen"] = now
            else:
                self._devices.append({
                    "id": device_id,
                    "name": name or "iPhone",
                    "first_seen": now,
                    "last_seen": now,
                })
            self._save()

    def remove(self, device_id: str) -> bool:
        with self._lock:
            before = len(self._devices)
            self._devices = [d for d in self._devices if d["id"] != device_id]
            if len(self._devices) != before:
                self._save()
                return True
            return False

    def clear(self) -> None:
        with self._lock:
            self._devices = []
            self._save()

    def list(self) -> list[dict]:
        with self._lock:
            return [dict(d) for d in sorted(self._devices, key=lambda x: x.get("last_seen", 0), reverse=True)]
