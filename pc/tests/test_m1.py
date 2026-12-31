"""M1 模块测试：配置迁移 / rules.yaml / 历史 / 设备 / 配对链接 / 防火墙解析 / HTTP 协议（假 ASR）。"""
from __future__ import annotations

import json
import urllib.parse
from types import SimpleNamespace

import pytest
from fastapi.testclient import TestClient

from app import autostart
from app.asr import ASRResult, AudioError
from app.config import Config, load_config, reset_token, save_config
from app.devices import DeviceStore
from app.firewall import build_launch_script, parse_rule_output
from app.history import HistoryStore
from app.pairing import build_pair_uri, parse_pair_uri
from app.rules import ensure_rules_file, load_rules_file, to_engine_rules
from app.runtime import Runtime
from app.server import create_app
from app.text_cleaner import clean_text

TOKEN = "0123456789abcdef0123456789abcdef"
SAMPLE_RAW = "嗯，我我我觉得这个方案可以，然后明天再确认一下。"
SAMPLE_CLEAN = "我觉得这个方案可以，明天再确认一下。"


class FakeASR:
    load_ms = 12.5

    def __init__(self, text: str = SAMPLE_RAW, exc: Exception | None = None):
        self.text = text
        self.exc = exc

    def transcribe(self, wav_bytes: bytes, max_seconds: int = 60):
        if self.exc is not None:
            raise self.exc
        return ASRResult(text=self.text, duration_ms=1500.0, asr_ms=42.0)


@pytest.fixture()
def env(tmp_path):
    cfg = Config(token=TOKEN, pc_name="TEST-PC")
    cfg.dry_run = True
    cfg_path = tmp_path / "config.json"
    save_config(cfg, cfg_path)
    runtime = Runtime(cfg, asr=FakeASR(), data_dir=tmp_path, config_file=cfg_path, load_model=False)
    app = create_app(cfg, runtime)
    client = TestClient(app)
    headers = {"X-Pair-Token": TOKEN}
    return SimpleNamespace(cfg=cfg, runtime=runtime, client=client, headers=headers, tmp=tmp_path, cfg_path=cfg_path)


# ------------------------------------------------------------------ 配置

def test_config_migration_from_legacy(tmp_path):
    legacy = tmp_path / "old" / "config.json"
    legacy.parent.mkdir()
    legacy.write_text(json.dumps({
        "host": "0.0.0.0", "port": 18001, "token": "a" * 32, "paste_method": "clipboard",
        "restore_clipboard": False, "restore_delay_ms": 333, "dry_run": True, "paused": True,
        "unknown_key": 1,
    }), encoding="utf-8")
    new_path = tmp_path / "new" / "config.json"
    cfg = load_config(new_path, legacy)
    assert cfg.token == "a" * 32
    assert cfg.port == 18001
    assert cfg.paste_method == "clipboard"  # M0 旧值保留
    assert cfg.restore_clipboard is False
    assert cfg.restore_delay_ms == 333
    assert cfg.dry_run is False  # 运行态，不迁移
    assert cfg.paused is False
    assert cfg.default_mode == "light"
    assert cfg.keep_history is True
    assert new_path.exists()
    saved = json.loads(new_path.read_text(encoding="utf-8"))
    assert saved["token"] == "a" * 32
    assert "dry_run" not in saved and "paused" not in saved
    # 第二次读取以新配置为准（旧配置不覆盖）
    legacy.write_text(json.dumps({"token": "b" * 32, "port": 1}), encoding="utf-8")
    cfg2 = load_config(new_path, legacy)
    assert cfg2.token == "a" * 32
    assert cfg2.port == 18001


def test_config_sanitize_and_reset_token(tmp_path):
    p = tmp_path / "config.json"
    p.write_text(json.dumps({"port": "bad", "paste_method": "weird", "default_mode": "x", "token": ""}), encoding="utf-8")
    cfg = load_config(p, tmp_path / "missing.json")
    assert cfg.port == 17890
    assert cfg.paste_method == "auto"
    assert cfg.default_mode == "light"
    assert len(cfg.token) == 32
    old = cfg.token
    new = reset_token(cfg, p)
    assert new != old and len(new) == 32
    assert json.loads(p.read_text(encoding="utf-8"))["token"] == new


def test_autostart_command():
    cmd = autostart.autostart_command()
    assert "run_tray.py" in cmd
    assert cmd.startswith('"') and cmd.endswith("--minimized")


# ------------------------------------------------------------------ 规则

def test_rules_yaml_template_and_engine(tmp_path):
    path = tmp_path / "rules.yaml"
    ensure_rules_file(path)
    assert path.exists()
    engine = load_rules_file(path)
    assert engine["fillers"] is True
    assert engine["commands"] is True
    assert engine["command_map"]["换行"] == "\n"
    assert engine["command_map"]["新段落"] == "\n\n"
    assert engine["punctuation"] is True
    assert engine["add_final_period"] is True
    assert engine["space_between_cjk_and_ascii"] is True
    r = clean_text(SAMPLE_RAW, mode="light", rules=engine)
    assert r.text == SAMPLE_CLEAN
    # 语音口令也来自 YAML
    assert clean_text("第一行换行，第二行新段落第三段。", mode="light", rules=engine).text == "第一行\n第二行\n\n第三段。"


def test_rules_yaml_custom_dictionary_and_commands(tmp_path):
    path = tmp_path / "rules.yaml"
    path.write_text(
        "fillers: [嗯]\n"
        'commands:\n  回车一下: "\\n"\n'
        "dictionary:\n  - from: checkGPT\n    to: ChatGPT\n  - from: react\n    to: React\n"
        "punctuation:\n  add_final_period: false\n  space_between_cjk_and_ascii: true\n"
        "max_chars: 100\n",
        encoding="utf-8",
    )
    engine = load_rules_file(path, ensure=False)
    r = clean_text("嗯，帮我打开checkGPT然后搜索最新的react文档回车一下然后结束", mode="light", rules=engine)
    # “然后”不在本 YAML 的 fillers 里，不会被删；口令来自 YAML 的 commands
    assert r.text == "帮我打开 ChatGPT 然后搜索最新的 React 文档\n然后结束"
    assert r.changes.get("dictionary") == 2
    assert r.changes.get("commands") == 1


def test_rules_bad_yaml_falls_back(tmp_path):
    path = tmp_path / "rules.yaml"
    path.write_text("fillers: [unclosed", encoding="utf-8")
    assert load_rules_file(path, ensure=False) == {}


def test_to_engine_rules_ignores_garbage():
    engine = to_engine_rules({"fillers": "oops", "dictionary": [{"from": "", "to": "x"}, "bad"], "max_chars": -5, "commands": True})
    assert "fillers" not in engine
    assert engine["dictionary"] == []
    assert engine["max_chars"] == 1
    assert engine["commands"] is True


def test_cjk_ascii_spacing_rule():
    r = clean_text("帮我打开checkGPT搜索最新的react文档", mode="light")
    assert r.text == "帮我打开 checkGPT 搜索最新的 react 文档。"
    # 可关闭
    r2 = clean_text("帮我打开checkGPT", mode="light", rules={"space_between_cjk_and_ascii": False})
    assert r2.text == "帮我打开checkGPT。"
    # raw 模式不处理
    assert clean_text("打开checkGPT", mode="raw").text == "打开checkGPT"


# ------------------------------------------------------------------ 历史 / 设备 / 配对 / 防火墙

def test_history_store(tmp_path):
    p = tmp_path / "history.json"
    h = HistoryStore(p, keep=True)
    for i in range(25):
        h.add(f"u{i}", f"文本 {i}", "light", sent=False)
    items = h.list()
    assert len(items) == 20
    assert items[0]["text"] == "文本 24" and items[0]["sent"] is False
    h.mark_sent("u24", True)
    assert h.list()[0]["sent"] is True
    h.remove("u24")
    assert len(h.list()) == 19
    # 重新加载持久化
    h2 = HistoryStore(p, keep=True)
    assert len(h2.list()) == 19
    h2.clear()
    assert h2.list() == []
    # 关闭保留：清空且不再记录/删除文件
    h.add("x", "一条", "light", True)
    assert p.exists()
    h.set_keep(False)
    assert h.list() == [] and not p.exists()
    h.add("y", "不再记录", "light", True)
    assert h.list() == []


def test_device_store(tmp_path):
    p = tmp_path / "devices.json"
    d = DeviceStore(p)
    d.touch("dev-1", "小明的 iPhone")
    d.touch("dev-1", "改名 iPhone")
    d.touch("", "ignored")
    d.touch(None, "ignored")
    items = d.list()
    assert len(items) == 1 and items[0]["name"] == "改名 iPhone"
    d.touch("dev-2", "iPad")
    assert len(d.list()) == 2
    assert DeviceStore(p).list()[0]["id"] in ("dev-1", "dev-2")
    assert d.remove("dev-1") is True
    assert d.remove("dev-1") is False
    d.clear()
    assert d.list() == []


def test_pair_uri_roundtrip():
    uri = build_pair_uri("192.168.1.201", 17890, TOKEN, "我的 电脑")
    assert uri.startswith("shunyu://pair?host=192.168.1.201&port=17890&token=" + TOKEN)
    assert " " not in uri
    parsed = parse_pair_uri(uri)
    assert parsed == {"host": "192.168.1.201", "port": 17890, "token": TOKEN, "name": "我的 电脑"}
    with pytest.raises(ValueError):
        parse_pair_uri("https://example.com")
    with pytest.raises(ValueError):
        parse_pair_uri("shunyu://pair?host=1.2.3.4")


def test_firewall_helpers(tmp_path):
    assert parse_rule_output("本地端口: 17890".encode("gbk"), 17890) is True
    assert parse_rule_output(b"LocalPort: 17890", 17890) is True
    assert parse_rule_output(b"LocalPort: 80", 17890) is False
    assert parse_rule_output(b"", 17890) is False
    script = build_launch_script(17890, tmp_path / "add.ps1")
    assert "RunAs" in script and "add.ps1" in script


# ------------------------------------------------------------------ HTTP 协议

def test_http_auth_health_and_devices(env):
    r = env.client.get("/api/health")
    assert r.status_code == 401 and r.json()["error"] == "bad_token"
    r = env.client.get("/api/health", headers={"X-Pair-Token": "wrong"})
    assert r.status_code == 401
    assert env.runtime.devices.list() == []

    headers = dict(env.headers)
    headers["X-Device-Id"] = "dev-abc"
    headers["X-Device-Name"] = urllib.parse.quote("小明的 iPhone")
    r = env.client.get("/api/health", headers=headers)
    assert r.status_code == 200
    body = r.json()
    assert body["ok"] is True and body["paused"] is False
    assert body["pc_name"] == "TEST-PC" and body["default_mode"] == "light"
    assert body["version"].startswith("0.2.")
    devs = env.runtime.devices.list()
    assert len(devs) == 1 and devs[0]["id"] == "dev-abc" and devs[0]["name"] == "小明的 iPhone"


def test_preview_commit_history(env):
    r = env.client.post("/api/utterance?mode=light&auto_send=0", content=b"fake-wav", headers=env.headers)
    assert r.status_code == 200
    body = r.json()
    assert body["ok"] and body["sent"] is False and body["text"] == SAMPLE_CLEAN
    uid = body["id"]
    hist = env.runtime.history.list()
    assert len(hist) == 1 and hist[0]["id"] == uid and hist[0]["sent"] is False

    r = env.client.post("/api/commit", json={"id": uid}, headers=env.headers)
    assert r.status_code == 200
    assert r.json()["sent"] is True and r.json()["inject"]["method"] == "dry_run"
    assert env.runtime.history.list()[0]["sent"] is True
    # 再次 commit → 410
    r = env.client.post("/api/commit", json={"id": uid}, headers=env.headers)
    assert r.status_code == 410 and r.json()["error"] == "expired"


def test_auto_send_empty_cancel(env):
    r = env.client.post("/api/utterance?mode=light&auto_send=1", content=b"fake-wav", headers=env.headers)
    assert r.status_code == 200 and r.json()["sent"] is True
    assert env.runtime.history.list()[0]["sent"] is True

    # 空识别 → 422 empty_text，不记历史
    env.runtime.asr.text = ""
    r = env.client.post("/api/utterance", content=b"fake-wav", headers=env.headers)
    assert r.status_code == 422 and r.json()["error"] == "empty_text"
    assert len(env.runtime.history.list()) == 1

    # 预览 → cancel：历史移除
    env.runtime.asr.text = SAMPLE_RAW
    r = env.client.post("/api/utterance", content=b"fake-wav", headers=env.headers)
    uid = r.json()["id"]
    assert len(env.runtime.history.list()) == 2
    r = env.client.post("/api/cancel", json={"id": uid}, headers=env.headers)
    assert r.status_code == 200 and r.json()["cancelled"] is True
    assert [h["id"] for h in env.runtime.history.list()] == [env.runtime.history.list()[0]["id"]]
    assert all(h["id"] != uid for h in env.runtime.history.list())


def test_paused_busy_and_errors(env):
    env.runtime.set_paused(True)
    r = env.client.post("/api/utterance", content=b"x", headers=env.headers)
    assert r.status_code == 503 and r.json()["error"] == "paused"
    assert env.client.get("/api/health", headers=env.headers).json()["paused"] is True
    env.runtime.set_paused(False)
    assert env.client.get("/api/health", headers=env.headers).json()["paused"] is False

    # 处理中 → 409 busy
    assert env.runtime.lock.acquire(blocking=False)
    r = env.client.post("/api/utterance", content=b"x", headers=env.headers)
    assert r.status_code == 409 and r.json()["error"] == "busy"
    r = env.client.post("/api/commit", json={"id": "nope"}, headers=env.headers)
    assert r.status_code == 409
    env.runtime.lock.release()

    # 不存在的 id
    r = env.client.post("/api/commit", json={"id": "nope"}, headers=env.headers)
    assert r.status_code == 410
    # 无效音频（假 ASR 抛 AudioError）
    env.runtime.asr.exc = AudioError("需要 16kHz 采样率")
    r = env.client.post("/api/utterance", content=b"x", headers=env.headers)
    assert r.status_code == 422 and r.json()["error"] == "invalid_audio"
    env.runtime.asr.exc = None
    # 过大
    old = env.cfg.max_audio_bytes
    env.cfg.max_audio_bytes = 10
    r = env.client.post("/api/utterance", content=b"x" * 11, headers=env.headers)
    assert r.status_code == 413 and r.json()["error"] == "audio_too_large"
    env.cfg.max_audio_bytes = old
    # 空 body
    r = env.client.post("/api/utterance", content=b"", headers=env.headers)
    assert r.status_code == 422


def test_default_mode_and_token_reset(env):
    env.cfg.default_mode = "raw"
    r = env.client.post("/api/utterance", content=b"x", headers=env.headers)
    assert r.status_code == 200
    assert r.json()["mode"] == "raw" and r.json()["text"] == SAMPLE_RAW

    # 恢复默认 light
    env.cfg.default_mode = "light"
    env.client.get("/api/health", headers={**env.headers, "X-Device-Id": "d1", "X-Device-Name": "phone"})
    assert len(env.runtime.devices.list()) == 1
    new_token = env.runtime.reset_token(clear_devices=True)
    assert new_token != TOKEN
    assert env.runtime.devices.list() == []
    r = env.client.get("/api/health", headers=env.headers)
    assert r.status_code == 401
    r = env.client.get("/api/health", headers={"X-Pair-Token": new_token})
    assert r.status_code == 200
    # 新 token 已持久化
    assert json.loads(env.cfg_path.read_text(encoding="utf-8"))["token"] == new_token


def test_reload_rules_updates_runtime(env):
    env.runtime.rules_file.write_text(
        "dictionary:\n  - from: 方案\n    to: 计划\npunctuation:\n  add_final_period: true\n",
        encoding="utf-8",
    )
    env.runtime.reload_rules()
    r = env.client.post("/api/utterance", content=b"x", headers=env.headers)
    assert r.json()["text"] == "我觉得这个计划可以，明天再确认一下。"
