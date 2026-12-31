"""瞬语 — 最近历史（最多 20 条，本地 JSON；可关闭保存）。"""
from __future__ import annotations

import json
import os
import threading
import time
from pathlib import Path

MAX_ITEMS = 20


def _atomic_write(path: Path, data) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    tmp = path.with_suffix(path.suffix + ".tmp")
    tmp.write_text(json.dumps(data, ensure_ascii=False, indent=2), encoding="utf-8")
    os.replace(tmp, path)


class HistoryStore:
    def __init__(self, path: Path, keep: bool = True):
        self.path = Path(path)
        self.keep = bool(keep)
        self._lock = threading.RLock()
        self._items: list[dict] = []
        if self.keep:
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
        items = []
        for it in data:
            if not isinstance(it, dict) or not it.get("text"):
                continue
            items.append({
                "id": str(it.get("id") or ""),
                "text": str(it.get("text") or ""),
                "mode": it.get("mode") if it.get("mode") in ("light", "raw") else "light",
                "sent": bool(it.get("sent")),
                "ts": float(it.get("ts") or 0),
            })
        self._items = items[:MAX_ITEMS]

    def _save(self) -> None:
        if not self.keep:
            try:
                self.path.unlink(missing_ok=True)
            except OSError:
                pass
            return
        try:
            _atomic_write(self.path, self._items)
        except OSError:
            pass

    def set_keep(self, keep: bool) -> None:
        with self._lock:
            self.keep = bool(keep)
            if not self.keep:
                self._items = []
                self._save()
            else:
                self._save()

    def add(self, uid: str, text: str, mode: str = "light", sent: bool = False) -> None:
        if not self.keep or not text:
            return
        with self._lock:
            self._items = [it for it in self._items if it.get("id") != uid]
            self._items.insert(0, {
                "id": uid,
                "text": text,
                "mode": mode if mode in ("light", "raw") else "light",
                "sent": bool(sent),
                "ts": time.time(),
            })
            self._items = self._items[:MAX_ITEMS]
            self._save()

    def mark_sent(self, uid: str, sent: bool = True) -> None:
        with self._lock:
            changed = False
            for it in self._items:
                if it.get("id") == uid:
                    it["sent"] = bool(sent)
                    changed = True
                    break
            if changed:
                self._save()

    def remove(self, uid: str) -> None:
        with self._lock:
            before = len(self._items)
            self._items = [it for it in self._items if it.get("id") != uid]
            if len(self._items) != before:
                self._save()

    def list(self) -> list[dict]:
        with self._lock:
            return [dict(it) for it in self._items]

    def clear(self) -> None:
        with self._lock:
            self._items = []
            self._save()
