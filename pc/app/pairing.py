"""瞬语 — 配对二维码内容（shunyu://pair?...）的生成。"""
from __future__ import annotations

from urllib.parse import parse_qs, quote, urlencode, urlparse

SCHEME = "shunyu"
PAIR_ACTION = "pair"


def build_pair_uri(host: str, port: int, token: str, name: str) -> str:
    """生成二维码内容：shunyu://pair?host=<ip>&port=<port>&token=<hex>&name=<PC名>。"""
    query = urlencode(
        {"host": host, "port": int(port), "token": token, "name": name},
        quote_via=quote,
        safe="",
    )
    return f"{SCHEME}://{PAIR_ACTION}?{query}"


def parse_pair_uri(uri: str) -> dict:
    """解析配对链接（主要给测试/排障用；字段：host/port/token/name）。"""
    parsed = urlparse(uri)
    if parsed.scheme != SCHEME or parsed.netloc != PAIR_ACTION:
        raise ValueError("不是瞬语的配对链接")
    q = parse_qs(parsed.query, keep_blank_values=True)
    host = (q.get("host") or [""])[0].strip()
    token = (q.get("token") or [""])[0].strip()
    name = (q.get("name") or [""])[0].strip()
    try:
        port = int((q.get("port") or ["17890"])[0])
    except ValueError as exc:
        raise ValueError("配对链接端口无效") from exc
    if not host or not token:
        raise ValueError("配对链接缺少 host 或 token")
    return {"host": host, "port": port, "token": token, "name": name}
