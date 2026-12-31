"""瞬语 — M1 体验版 Windows 本地 HTTP 服务。

启动（开发/控制台模式）：  python -m app.server [--host 0.0.0.0] [--port 17890] [--token ...] [--dry-run]
正式托盘入口：             python run_tray.py（或 pc\\run_tray.ps1）
协议：docs/产品规划-v1.md 第 5.5 节
  GET  /api/health
  POST /api/utterance?mode=light|raw&auto_send=0|1   （body = 16k/16bit/mono WAV）
  POST /api/commit   {"id": "..."}
  POST /api/cancel   {"id": "..."}
"""
from __future__ import annotations

import argparse
import logging
import time
import uuid
from datetime import datetime
from pathlib import Path
from urllib.parse import unquote

from fastapi import FastAPI, Request
from fastapi.responses import JSONResponse
from pydantic import BaseModel

from .asr import AudioError
from .config import Config, VERSION, config_path, get_local_ipv4, load_config
from .injector import get_foreground_title
from .runtime import Runtime
from .text_cleaner import clean_text

logger = logging.getLogger("shunyu")


class CommitBody(BaseModel):
    id: str


class CancelBody(BaseModel):
    id: str


def _err(status: int, error: str, message: str, **extra) -> JSONResponse:
    payload = {"ok": False, "error": error, "message": message}
    payload.update(extra)
    return JSONResponse(status_code=status, content=payload)


def _parse_device(request: Request) -> tuple[str, str]:
    """可选的 X-Device-Id / X-Device-Name（名称是 percent-encoded UTF-8）。"""
    device_id = (request.headers.get("x-device-id") or "").strip()
    device_name = (request.headers.get("x-device-name") or "").strip()
    if device_name:
        try:
            device_name = unquote(device_name)
        except Exception:  # noqa: BLE001
            pass
    return device_id, device_name


def create_app(config: Config, runtime: Runtime | None = None) -> FastAPI:
    """构建 FastAPI 应用。runtime 为空时按默认路径创建（含加载模型）。"""
    runtime = runtime or Runtime(config)
    app = FastAPI(title="瞬语", version=VERSION)
    app.state.runtime = runtime

    def auth(request: Request):
        token = request.headers.get("x-pair-token", "")
        if not runtime.check_token(token):
            return _err(401, "bad_token", "配对 token 无效，请重新配对")
        device_id, device_name = _parse_device(request)
        if device_id:
            runtime.touch_device(device_id, device_name or None)
        return None

    @app.get("/")
    async def root():
        return {"name": "瞬语", "version": VERSION, "mode": "M1 体验版"}

    @app.get("/api/health")
    async def health(request: Request):
        e = auth(request)
        if e:
            return e
        return {
            "ok": True,
            "version": VERSION,
            "model": "sensevoice-small-int8",
            "model_load_ms": round(runtime.load_ms, 1),
            "paused": runtime.paused,
            "pc_name": config.pc_name,
            "max_seconds": config.max_audio_seconds,
            "default_mode": config.default_mode,
            "dry_run": config.dry_run,
        }

    @app.post("/api/utterance")
    async def utterance(request: Request):
        e = auth(request)
        if e:
            return e
        if runtime.paused:
            return _err(503, "paused", "电脑端已暂停接收")

        mode = (request.query_params.get("mode") or config.default_mode or "light").lower()
        if mode not in ("light", "raw"):
            mode = config.default_mode if config.default_mode in ("light", "raw") else "light"
        auto_send = (request.query_params.get("auto_send") or "0").lower() in ("1", "true", "yes")

        body = await request.body()
        if not body:
            return _err(422, "invalid_audio", "未收到音频数据")
        if len(body) > config.max_audio_bytes:
            return _err(413, "audio_too_large", "音频文件过大（上限 %d 字节）" % config.max_audio_bytes)

        # 串行处理：抢不到锁说明上一条还在处理/粘贴中 → 409 busy
        if not runtime.lock.acquire(blocking=False):
            return _err(409, "busy", "电脑正在处理上一条，请稍后重试")

        try:
            t_start = time.perf_counter()
            try:
                asr_res = runtime.asr.transcribe(body, config.max_audio_seconds)
            except AudioError as exc:
                return _err(422, "invalid_audio", str(exc))
            except Exception as exc:  # noqa: BLE001
                logger.exception("ASR failed")
                return _err(500, "asr_failed", f"识别出错：{exc}")
            t_after_asr = time.perf_counter()

            raw_text = (asr_res.text or "").strip()
            cleaned = clean_text(raw_text, mode=mode, rules=runtime.effective_rules())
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
                inject_info = runtime.do_inject(text)
                sent = bool(inject_info.get("ok"))
                if sent:
                    runtime.history.add(uid, text, mode, sent=True)
                else:
                    # 自动粘贴失败：文本进入待发送，可重试 commit / 手机复制
                    runtime.add_pending(uid, text)
                    runtime.history.add(uid, text, mode, sent=False)
                    message = "自动粘贴失败，文本已暂存，可在手机上复制或重试"
            else:
                runtime.add_pending(uid, text)
                runtime.history.add(uid, text, mode, sent=False)
            runtime.gc_pending()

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
        finally:
            runtime.lock.release()

    @app.post("/api/commit")
    async def commit(request: Request, body: CommitBody):
        e = auth(request)
        if e:
            return e
        if runtime.paused:
            return _err(503, "paused", "电脑端已暂停接收")
        if not runtime.lock.acquire(blocking=False):
            return _err(409, "busy", "电脑正在处理上一条，请稍后重试")
        try:
            runtime.gc_pending()
            item = runtime.pop_pending(body.id)
            if not item:
                return _err(410, "expired", "待发送内容已过期或不存在")
            inject_info = runtime.do_inject(item["text"])
            sent = bool(inject_info.get("ok"))
            if sent:
                runtime.history.mark_sent(body.id, True)
            else:
                # 粘贴失败：保留待发送内容，允许手机重试
                runtime.add_pending(body.id, item["text"])
            resp = {"ok": True, "id": body.id, "sent": sent, "inject": inject_info}
            if not sent:
                resp["message"] = "粘贴失败，请检查焦点窗口或手动 Ctrl+V（内容已暂存，可重试）"
            logger.info("[commit] id=%s sent=%s", body.id, sent)
            return resp
        finally:
            runtime.lock.release()

    @app.post("/api/cancel")
    async def cancel(request: Request, body: CancelBody):
        e = auth(request)
        if e:
            return e
        item = runtime.pop_pending(body.id)
        runtime.history.remove(body.id)
        return {"ok": True, "id": body.id, "cancelled": True, "found": item is not None}

    return app


def main() -> None:
    parser = argparse.ArgumentParser(description="瞬语 Windows 客户端（HTTP 服务 / 控制台开发模式）")
    parser.add_argument("--host", default=None, help="监听地址（默认 0.0.0.0）")
    parser.add_argument("--port", type=int, default=None, help="监听端口（默认 17890）")
    parser.add_argument("--token", default=None, help="临时覆盖配对 token")
    parser.add_argument("--dry-run", action="store_true", help="不执行实际粘贴（测试用）")
    parser.add_argument("--config", default=None, help="配置文件路径（默认 %%APPDATA%%\\shunyu\\config.json）")
    args = parser.parse_args()

    cfg_path = Path(args.config) if args.config else None
    config = load_config(cfg_path)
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

    runtime = Runtime(config, config_file=cfg_path or config_path())
    app = create_app(config, runtime)

    print("=" * 62, flush=True)
    print(f" 瞬语 · M1 体验版  {VERSION}", flush=True)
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
    print(f" 配置目录 : {runtime.data_dir}", flush=True)
    print(f" 粘贴方式 : {config.paste_method}  restore_clipboard={config.restore_clipboard}  dry_run={config.dry_run}", flush=True)
    print("=" * 62, flush=True)

    import uvicorn

    uvicorn.run(app, host=config.host, port=config.port, log_level="warning", access_log=False)


if __name__ == "__main__":
    main()
