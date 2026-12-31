"""瞬语 M0 — HTTP 端到端冒烟测试。

先启动服务（测试建议加 --dry-run，避免真的往当前窗口粘贴）：
    pc\run_server.ps1 --dry-run
然后：
    pc\.venv\Scripts\python.exe pc\scripts\smoke_test.py
"""
from __future__ import annotations

import argparse
import json
import pathlib
import sys
import urllib.error
import urllib.request

PC_DIR = pathlib.Path(__file__).resolve().parent.parent


def get_json(url: str, headers: dict, timeout: int = 30):
    req = urllib.request.Request(url, headers=headers, method="GET")
    try:
        with urllib.request.urlopen(req, timeout=timeout) as r:
            return r.status, json.loads(r.read().decode("utf-8"))
    except urllib.error.HTTPError as e:
        body = e.read().decode("utf-8", "replace")
        try:
            body = json.loads(body)
        except Exception:
            pass
        return e.code, body


def post(url: str, data: bytes, headers: dict, timeout: int = 120):
    req = urllib.request.Request(url, data=data, headers=headers, method="POST")
    try:
        with urllib.request.urlopen(req, timeout=timeout) as r:
            return r.status, json.loads(r.read().decode("utf-8"))
    except urllib.error.HTTPError as e:
        body = e.read().decode("utf-8", "replace")
        try:
            body = json.loads(body)
        except Exception:
            pass
        return e.code, body


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("--url", default="http://127.0.0.1:17890")
    ap.add_argument("--token", default=None)
    ap.add_argument("--samples", default=str(PC_DIR / "samples"))
    ap.add_argument("--auto-send", action="store_true", help="同时验证直发模式（服务端需 --dry-run）")
    args = ap.parse_args()

    token = args.token
    if not token:
        cfg = json.loads((PC_DIR / "config.json").read_text(encoding="utf-8"))
        token = cfg["token"]

    base = args.url.rstrip("/")
    headers = {"X-Pair-Token": token}
    ok_all = True

    # 1) 鉴权失败
    st, body = get_json(base + "/api/health", {"X-Pair-Token": "wrong-token"})
    print(f"[auth] wrong token -> {st} {body}")
    ok_all &= (st == 401)

    # 2) 健康检查
    st, health = get_json(base + "/api/health", headers)
    print(f"[health] {st} {health}")
    ok_all &= (st == 200 and health.get("ok") is True)

    # 3) 样例逐个上传 → 预览 → commit
    wavs = sorted(pathlib.Path(args.samples).glob("*.wav"))
    if not wavs:
        print("!! 没有样例 WAV，请先运行 scripts/make_tts_wav.ps1")
        return 1
    for wav in wavs:
        data = wav.read_bytes()
        st, r = post(
            base + "/api/utterance?mode=light&auto_send=0",
            data,
            {**headers, "Content-Type": "audio/wav"},
        )
        print(f"\n[{wav.name}] HTTP {st}  timings={r.get('timings') if isinstance(r, dict) else r}")
        if st != 200 or not r.get("ok"):
            print("   FAIL:", r)
            ok_all = False
            continue
        print("   raw :", r.get("raw_text"))
        print("   text:", r.get("text"))
        print("   chg :", r.get("changes"))
        st2, r2 = post(
            base + "/api/commit",
            json.dumps({"id": r["id"]}).encode("utf-8"),
            {**headers, "Content-Type": "application/json"},
        )
        print(f"   commit -> {st2} {r2}")
        ok_all &= (st2 == 200 and bool(r2.get("ok")))

    # 4) 可选：直发模式 & 错误用例
    first = wavs[0].read_bytes()
    if args.auto_send:
        st, r = post(base + "/api/utterance?mode=light&auto_send=1", first, {**headers, "Content-Type": "audio/wav"})
        print(f"\n[auto_send] HTTP {st} sent={r.get('sent')} inject={r.get('inject')} text={r.get('text')}")
        ok_all &= (st == 200 and r.get("sent") is True)

    st, r = post(base + "/api/utterance?mode=light", b"not-a-wav", {**headers, "Content-Type": "audio/wav"})
    print(f"[invalid_audio] HTTP {st} {r}")
    ok_all &= (st == 422 and r.get("error") == "invalid_audio")

    st, r = post(base + "/api/commit", json.dumps({"id": "u_does_not_exist"}).encode(), {**headers, "Content-Type": "application/json"})
    print(f"[commit expired] HTTP {st} {r}")
    ok_all &= (st == 410 and r.get("error") == "expired")

    print("\nRESULT:", "PASS" if ok_all else "FAIL")
    return 0 if ok_all else 2


if __name__ == "__main__":
    sys.exit(main())
