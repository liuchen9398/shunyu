"""瞬语 — 技术验证版（M0）本地 HTTP 服务。

启动：  python -m app.server [--host 0.0.0.0] [--port 17890] [--token ...] [--dry-run]
协议：  docs/产品规划-v1.md 第 5.5 节（M0 实现 /api/health /api/utterance /api/commit /api/cancel）
"""
from __future__ import annotations

import argparse
import logging
import secrets
import threading
import time
import uuid
from datetime import datetime
from types import SimpleNamespace
from pathlib import Path

from fastapi import FastAPI, Request
from fastapi.responses import JSONResponse
from pydantic import BaseModel

from .asr import AudioError, SenseVoiceASR
from .config import CONFIG_PATH, Config, get_local_ipv4, load_config
from .injector import get_foreground_title, inject_text
from .text_cleaner import clean_text

VERSION = "0.1.0-m0"
PENDING_TTL = 120.0

logger = logging.getLogger("shunyu")


class CommitBody(BaseModel):
    id: str


class CancelBody(BaseModel):
    id: str


def _err(status: int, error: str, message: str, **extra) -> JSONResponse:
    payload = {"ok": False, "error": error, "message": message}
    payload.update(extra)
    return JSONResponse(status_code=status, content=payload)


def create_app(config: Config) -> FastAPI:
    """构建 FastAPI 应用（模型在此时加载一次）。"""
    app = FastAPI(title="瞬语 M0", version=VERSION)
    state = SimpleNamespace(
        paused=bool(config.paused),
        pending={},  # id -> {"text": str, "ts": float}
        lock=threading.Lock(),
    )

    logger.info("加载 SenseVoiceSmall 模型 ...")
    asr = SenseVoiceASR(config.model_dir, config.num_threads)
    logger.info("模型加载完成（%.0f ms）", asr.load_ms)

    def auth(request: Request):
        token = request.headers.get("x-pair-token", "")
        if not token or not secrets.compare_digest(token, config.token):
            return _err(401, "bad_token", "配对 token 无效，请重新配对")
        return None

    def gc_pending():
        now = time.time()
        for key in [k for k, v in state.pending.items() if now - v["ts"] > PENDING_TTL]:
            state.pending.pop(key, None)

    def do_inject(text: str) -> dict:
        if config.dry_run:
            return {"ok": True, "method": "dry_run"}
        return inject_text(
            text,
            method=config.paste_method,
            restore_clipboard=config.restore_clipboard,
            restore_delay_ms=config.restore_delay_ms,
        )

    @app.get("/")
    async def root():
        return {"name": "瞬语", "version": VERSION, "mode": "M0 技术验证"}

    @app.get("/api/health")
    async def health(request: Request):
        e = auth(request)
        if e:
            return e
        return {
            "ok": True,
            "version": VERSION,
            "model": "sensevoice-small-int8",
            "model_load_ms": round(asr.load_ms, 1),
            "paused": state.paused,
            "pc_name": config.pc_name,
            "max_seconds": config.max_audio_seconds,
            "dry_run": config.dry_run,
        }

    @app.post("/api/utterance")
    async def utterance(request: Request):
        e = auth(request)
        if e:
            return e
        if state.paused:
            return _err(503, "paused", "电脑端已暂停接收")

        mode = (request.query_params.get("mode") or "light").lower()
        if mode not in ("light", "raw"):
            mode = "light"
        auto_send = (request.query_params.get("auto_send") or "0").lower() in ("1", "true", "yes")

        body = await request.body()
        if not body:
            return _err(422, "invalid_audio", "未收到音频数据")
        if len(body) > config.max_audio_bytes:
            return _err(413, "audio_too_large", "音频文件过大（上限 %d 字节）" % config.max_audio_bytes)

        with state.lock:
            t_start = time.perf_counter()
            try:
                asr_res = asr.transcribe(body, config.max_audio_seconds)
            except AudioError as exc:
                return _err(422, "invalid_audio", str(exc))
            except Exception as exc:  # noqa: BLE001
                logger.exception("ASR failed")
                return _err(500, "asr_failed", f"识别出错: {exc}")
            t_after_asr = time.perf_counter()

            raw_text = asr_res.text.strip()
            cleaned = clean_text(raw_text, mode=mode, rules=config.rules)
            text = cleaned.text
            clean_ms = (time.perf_counter() - t_after_asr) * 1000.0
            total_ms = (time.perf_counter() - t_start) * 1000.0

            timings = {
                "audio_ms": round(asr_res.duration_ms, 1),
                "asr_ms": round(asr_res.asr_ms, 1),
                "clean_ms": round(clean_ms, 2),
                "total_ms": round(total_ms, 1),
            }
            if not raw_text or not text:
                return _err(422, "empty_text", "未识别到有效语音", timings=timings)

            uid = "u_" + datetime.now().strftime("%Y%m%d_%H%M%S") + "_" + uuid.uuid4().hex[:4]
            sent = False
            inject_info = None
            message = None

            if auto_send:
                inject_info = do_inject(text)
                sent = bool(inject_info.get("ok"))
                if not sent:
                    message = "自动粘贴失败，文本已暂存，可在手机上复制或重试"
                    state.pending[uid] = {"text": text, "ts": time.time()}
            else:
                state.pending[uid] = {"text": text, "ts": time.time()}
            gc_pending()

            resp = {
                "ok": True,
                "id": uid,
                "raw_text": raw_text,
                "text": text,
                "mode": mode,
                "auto_send": auto_send,
                "sent": sent,
                "timings": timings,
                "changes": cleaned.changes,
            }
            if inject_info is not None:
                resp["inject"] = inject_info
            if message:
                resp["message"] = message

            logger.info(
                "[utt] id=%s mode=%s auto_send=%s audio=%.2fs asr=%.1fms clean=%.2fms total=%.1fms sent=%s | fg=%r",
                uid, mode, auto_send, asr_res.duration_ms / 1000.0, asr_res.asr_ms,
                clean_ms, total_ms, sent, get_foreground_title(),
            )
            return resp

    @app.post("/api/commit")
    async def commit(request: Request, body: CommitBody):
        e = auth(request)
        if e:
            return e
        if state.paused:
            return _err(503, "paused", "电脑端已暂停接收")
        with state.lock:
            gc_pending()
            item = state.pending.pop(body.id, None)
        if not item:
            return _err(410, "expired", "待发送内容已过期或不存在")
        inject_info = do_inject(item["text"])
        sent = bool(inject_info.get("ok"))
        resp = {"ok": True, "id": body.id, "sent": sent, "inject": inject_info}
        if not sent:
            resp["message"] = "粘贴失败，请检查焦点窗口或手动 Ctrl+V"
        logger.info("[commit] id=%s sent=%s", body.id, sent)
        return resp

    @app.post("/api/cancel")
    async def cancel(request: Request, body: CancelBody):
        e = auth(request)
        if e:
            return e
        with state.lock:
            state.pending.pop(body.id, None)
        return {"ok": True, "id": body.id, "cancelled": True}

    return app


def main() -> None:
    parser = argparse.ArgumentParser(description="瞬语 M0 Windows 客户端")
    parser.add_argument("--host", default=None, help="监听地址（默认 0.0.0.0）")
    parser.add_argument("--port", type=int, default=None, help="监听端口（默认 17890）")
    parser.add_argument("--token", default=None, help="临时覆盖配对 token")
    parser.add_argument("--dry-run", action="store_true", help="不执行实际粘贴（测试用）")
    parser.add_argument("--config", default=str(CONFIG_PATH), help="配置文件路径")
    args = parser.parse_args()

    config = load_config(Path(args.config))
    if args.host:
        config.host = args.host
    if args.port:
        config.port = args.port
    if args.token:
        config.token = args.token
    if args.dry_run:
        config.dry_run = True

    logging.basicConfig(level=logging.INFO, format="%(asctime)s  %(levelname)-7s %(message)s")
    logging.getLogger("shunyu").setLevel(logging.INFO)

    print("=" * 62, flush=True)
    print(f" 瞬语 M0 · 技术验证版  {VERSION}", flush=True)
    print(f" 电脑名称 : {config.pc_name}", flush=True)
    ips = get_local_ipv4()
    if ips:
        for ip, iface in ips:
            print(f" 本机 IP  : {ip}  ({iface})", flush=True)
    else:
        print(" 本机 IP  : (未检测到局域网 IPv4)", flush=True)
    print(f" 端口     : {config.port}", flush=True)
    print(f" 配对 Token: {config.token}", flush=True)
    print(f" 模型     : {config.model_dir}", flush=True)
    print(f" 粘贴方式 : {config.paste_method}  restore_clipboard={config.restore_clipboard}  dry_run={config.dry_run}", flush=True)
    print("=" * 62, flush=True)

    app = create_app(config)
    import uvicorn

    uvicorn.run(app, host=config.host, port=config.port, log_level="warning")


if __name__ == "__main__":
    main()
