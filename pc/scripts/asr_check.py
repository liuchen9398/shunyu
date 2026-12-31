r"""瞬语 M0 — 不启动 HTTP，直接用样例 WAV 验证 ASR + 规则整理，并输出 UTF-8 JSON。

用法:  .venv\Scripts\python.exe scripts\asr_check.py
输出:  samples/asr_result.json（同时在控制台打印）
"""
from __future__ import annotations

import json
import pathlib
import sys

PC_DIR = pathlib.Path(__file__).resolve().parent.parent
sys.path.insert(0, str(PC_DIR))

from app.asr import SenseVoiceASR  # noqa: E402
from app.config import load_config  # noqa: E402
from app.text_cleaner import clean_text  # noqa: E402


def main() -> int:
    cfg = load_config()
    asr = SenseVoiceASR(cfg.model_dir, cfg.num_threads)
    rows = []
    for wav in sorted((PC_DIR / "samples").glob("*.wav")):
        r = asr.transcribe(wav.read_bytes(), cfg.max_audio_seconds)
        c = clean_text(r.text, "light", cfg.rules)
        rows.append(
            {
                "file": wav.name,
                "dur_s": round(r.duration_ms / 1000.0, 2),
                "asr_ms": round(r.asr_ms, 1),
                "raw": r.text,
                "light": c.text,
                "changes": c.changes,
            }
        )
    out = PC_DIR / "samples" / "asr_result.json"
    out.write_text(json.dumps(rows, ensure_ascii=False, indent=2), encoding="utf-8")
    print(f"model load: {asr.load_ms:.0f} ms")
    for row in rows:
        print(f"[{row['file']}] dur={row['dur_s']}s asr={row['asr_ms']}ms")
        print("  raw  :", row["raw"])
        print("  light:", row["light"].replace("\n", "\\n"))
        print("  chg  :", row["changes"])
    print("written", out)
    return 0


if __name__ == "__main__":
    sys.exit(main())
