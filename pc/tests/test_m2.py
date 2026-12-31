"""M2 测试：规则扩展（删除上一句/模板/异常脚本清理/词典写回）、粘贴策略与诊断、
诊断包导出、全局热键、版本与新配置字段、HTTP 协议扩展。"""
from __future__ import annotations

import zipfile
from types import SimpleNamespace

import pytest
from fastapi.testclient import TestClient

from app import injector
from app.asr import ASRResult
from app.config import Config, VERSION, load_config, save_config
from app.diagnostics import export_diagnostics
from app.hotkey import GlobalHotkey, HOTKEY_LABEL
from app.rules import (
    DEFAULT_RULES_YAML,
    DELETE_LAST_TOKEN,
    ensure_rules_file,
    load_rules_doc,
    load_rules_file,
    read_dictionary,
    to_engine_rules,
    update_dictionary,
    upgrade_rules_file,
)
from app.runtime import Runtime
from app.server import create_app
from app.text_cleaner import clean_text

TOKEN = "0123456789abcdef0123456789abcdef"
SAMPLE_RAW = "嗯，我我我觉得这个方案可以，然后明天再确认一下。"
SAMPLE_CLEAN = "我觉得这个方案可以，明天再确认一下。"


class FakeASR:
    load_ms = 12.5

    def __init__(self, text: str = SAMPLE_RAW):
        self.text = text

    def transcribe(self, wav_bytes: bytes, max_seconds: int = 60):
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


def _default_engine() -> dict:
    import yaml

    return to_engine_rules(yaml.safe_load(DEFAULT_RULES_YAML))


# ------------------------------------------------------------------ 配置

def test_config_m2_defaults_and_persistence(tmp_path):
    old = {"host": "0.0.0.0", "port": 17890, "token": "a" * 32}
    p = tmp_path / "config.json"
    p.write_text('{"token": "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa", "port": 17890}', encoding="utf-8")
    cfg = load_config(p, tmp_path / "missing.json")
    # 旧配置缺少 M2 新字段时使用默认值
    assert cfg.clipboard_smart_restore is True
    assert cfg.warmup is True
    assert cfg.hotkey_enabled is True
    assert cfg.num_threads == 4
    cfg.clipboard_smart_restore = False
    cfg.warmup = False
    cfg.hotkey_enabled = False
    cfg.num_threads = 8
    save_config(cfg, p)
    cfg2 = load_config(p, tmp_path / "missing.json")
    assert cfg2.clipboard_smart_restore is False
    assert cfg2.warmup is False
    assert cfg2.hotkey_enabled is False
    assert cfg2.num_threads == 8
    assert VERSION.startswith("0.3.0-m2")


# ------------------------------------------------------------------ 规则：模板 / 删除上一句 / 清理

def test_default_rules_template_and_delete_command():
    import yaml

    doc = yaml.safe_load(DEFAULT_RULES_YAML)
    engine = to_engine_rules(doc)
    ids = [t["id"] for t in engine["templates"]]
    assert ids == ["todo", "email", "quote"]
    assert engine["command_map"]["删除上一句"] == DELETE_LAST_TOKEN
    assert engine["command_map"]["换行"] == "\n"
    assert engine["strip_other_scripts"] is True

    # 无效模板被忽略
    eng = to_engine_rules({
        "templates": [
            {"id": "a", "name": "A", "format": "x {text}"},
            {"id": "", "name": "bad", "format": "{text}"},
            {"id": "b", "name": "无占位", "format": "无"},
            {"id": "a", "name": "重复", "format": "{text}"},
            {"id": "c", "format": "{text}"},
            "bad",
        ]
    })
    assert [(t["id"], t["name"]) for t in eng["templates"]] == [("a", "A"), ("c", "c")]


def test_delete_last_sentence():
    eng = _default_engine()
    assert clean_text("第一句。第二句。删除上一句", "light", eng).text == "第一句。"
    assert clean_text("今天天气不错。删除上一句", "light", eng).text == ""
    # 非独立出现（前面是普通汉字）不触发
    assert clean_text("请帮我删除上一句。", "light", eng).text == "请帮我删除上一句。"
    # 连续删除
    assert clean_text("第一句。第二句。第三句。删除上一句删除上一句", "light", eng).text == "第一句。"
    # raw 模式不做口令处理
    assert clean_text("第一句。删除上一句", "raw", eng).text == "第一句。删除上一句"
    # 删空时返回空（不回退原文），且服务端提示整理后为空
    r = clean_text("删除上一句", "light", eng)
    assert r.text == "" and r.changes.get("commands") == 1


def test_template_application():
    eng = _default_engine()
    r = clean_text("明天开会", "light", eng, template="todo")
    assert r.text == "- [ ] 明天开会。" and r.template == "todo"
    r = clean_text("明天开会", "light", eng, template="email")
    assert r.text == "主题：明天开会。" and r.template == "email"
    # raw 模式也套用模板
    r = clean_text("明天开会。", "raw", eng, template="quote")
    assert r.text == "> 明天开会。" and r.template == "quote"
    # 未知模板忽略
    r = clean_text("明天开会", "light", eng, template="nope")
    assert r.text == "明天开会。" and r.template == ""


def test_strip_other_scripts():
    eng = _default_engine()
    r = clean_text("hello ඡඩ world", "light", eng)
    assert r.text == "hello world。" and r.changes.get("strip_other_scripts", 0) >= 2
    # 可关闭
    r2 = clean_text("hello ඡඩ", "light", rules={"strip_other_scripts": False})
    assert "ඡඩ" in r2.text
    # 中文与常见标点不受影响
    r3 = clean_text("你好，world！（测试）", "light", eng)
    assert "你好" in r3.text and "world" in r3.text


def test_update_dictionary_preserves_comments(tmp_path):
    path = tmp_path / "rules.yaml"
    ensure_rules_file(path)
    original = path.read_text(encoding="utf-8")
    assert "# 数字：依赖" in original and "templates:" in original

    clean = update_dictionary(path, [
        {"from": "checkGPT", "to": "ChatGPT"},
        {"from": " sidely ", "to": "Sideloadly"},
        {"from": "", "to": "x"},
        {"from": "checkGPT", "to": "重复"},
    ])
    assert clean == [
        {"from": "checkGPT", "to": "ChatGPT"},
        {"from": "sidely", "to": "Sideloadly"},
    ]
    text = path.read_text(encoding="utf-8")
    assert "# 数字：依赖" in text and "templates:" in text and "fillers:" in text
    assert read_dictionary(path) == clean
    engine = load_rules_file(path, ensure=False)
    r = clean_text("打开checkGPT，用sidely安装", "light", engine)
    assert "ChatGPT" in r.text and "Sideloadly" in r.text

    # 清空
    update_dictionary(path, [])
    assert read_dictionary(path) == []
    assert "dictionary: []" in path.read_text(encoding="utf-8")
    assert "# 数字：依赖" in path.read_text(encoding="utf-8")

    # 无 dictionary 键的合法 YAML：追加并保留原内容
    p2 = tmp_path / "nodict.yaml"
    p2.write_text("# 自定义规则\nfillers: [嗯]\n", encoding="utf-8")
    update_dictionary(p2, [{"from": "x", "to": "y"}])
    t2 = p2.read_text(encoding="utf-8")
    assert "# 自定义规则" in t2 and "fillers: [嗯]" in t2
    assert read_dictionary(p2) == [{"from": "x", "to": "y"}]

    # 损坏的 YAML：回退整文件重新序列化，仍能读回新词典
    broken = tmp_path / "broken.yaml"
    broken.write_text("fillers: [unclosed\n", encoding="utf-8")
    update_dictionary(broken, [{"from": "a", "to": "b"}])
    assert read_dictionary(broken) == [{"from": "a", "to": "b"}]


def test_upgrade_m1_rules_file(tmp_path):
    path = tmp_path / "rules.yaml"
    path.write_text(
        "# M1 自定义注释\n"
        "fillers:\n  - 嗯\n"
        "commands:\n  换行: \"\\n\"\n  新段落: \"\\n\\n\"\n"
        "dictionary: []\n"
        "punctuation:\n  add_final_period: true\n",
        encoding="utf-8",
    )
    ensure_rules_file(path)
    text = path.read_text(encoding="utf-8")
    assert "# M1 自定义注释" in text and "fillers:\n  - 嗯" in text
    engine = load_rules_file(path, ensure=False)
    assert engine["command_map"]["删除上一句"] == DELETE_LAST_TOKEN
    assert engine["command_map"]["换行"] == "\n"
    assert [t["id"] for t in engine["templates"]] == ["todo", "email", "quote"]
    # 幂等：再次 ensure 不修改文件
    before = path.read_text(encoding="utf-8")
    assert upgrade_rules_file(path) is False
    assert path.read_text(encoding="utf-8") == before
    # 新规则实际生效
    r = clean_text("第一句。第二句。删除上一句", "light", engine)
    assert r.text == "第一句。"


# ------------------------------------------------------------------ HTTP 协议扩展

def test_health_includes_templates_and_version(env):
    r = env.client.get("/api/health", headers=env.headers)
    assert r.status_code == 200
    body = r.json()
    assert body["version"] == VERSION
    assert body["templates"] == [
        {"id": "todo", "name": "待办"},
        {"id": "email", "name": "邮件"},
        {"id": "quote", "name": "引用"},
    ]
    assert "model_warmup_ms" in body
    root = env.client.get("/")
    assert root.json()["version"] == VERSION and "M2" in root.json()["mode"]


def test_utterance_template_param(env):
    r = env.client.post("/api/utterance?mode=light&auto_send=0&template=todo", content=b"fake-wav", headers=env.headers)
    assert r.status_code == 200
    body = r.json()
    assert body["text"] == "- [ ] " + SAMPLE_CLEAN
    assert body["template"] == "todo"
    assert body["sent"] is False

    # 不带模板
    r = env.client.post("/api/utterance?mode=light&auto_send=0", content=b"fake-wav", headers=env.headers)
    assert r.json()["text"] == SAMPLE_CLEAN and "template" not in r.json()

    # 未知模板忽略
    r = env.client.post("/api/utterance?mode=light&auto_send=0&template=unknown", content=b"fake-wav", headers=env.headers)
    assert r.json()["text"] == SAMPLE_CLEAN

    # raw + email 模板
    r = env.client.post("/api/utterance?mode=raw&auto_send=0&template=email", content=b"fake-wav", headers=env.headers)
    assert r.json()["text"] == "主题：" + SAMPLE_RAW and r.json()["template"] == "email"


def test_utterance_delete_last_empty_returns_422(env):
    env.runtime.asr.text = "今天天气不错。删除上一句"
    r = env.client.post("/api/utterance?mode=light&auto_send=0", content=b"fake-wav", headers=env.headers)
    assert r.status_code == 422
    body = r.json()
    assert body["error"] == "empty_text" and "整理后没有可发送的文本" in body["message"]


def test_reload_rules_updates_templates(env):
    env.runtime.rules_file.write_text(
        "templates:\n  - id: code\n    name: 代码\n    format: \"【{text}】\"\n",
        encoding="utf-8",
    )
    env.runtime.reload_rules()
    assert env.runtime.templates_public() == [{"id": "code", "name": "代码"}]
    r = env.client.post("/api/utterance?mode=light&auto_send=0&template=code", content=b"fake-wav", headers=env.headers)
    assert r.json()["text"] == "【" + SAMPLE_CLEAN + "】"


def test_server_inject_failure_message_and_retry(env, monkeypatch):
    calls = {"n": 0}

    def fake_inject(text):
        calls["n"] += 1
        if calls["n"] == 1:
            return {
                "ok": False,
                "method": "direct",
                "error": "elevated_target",
                "detail": "目标窗口以管理员身份运行，普通权限的瞬语无法向它粘贴。",
                "message": "目标窗口以管理员身份运行，普通权限的瞬语无法向它粘贴。",
                "clipboard_fallback": True,
                "foreground": {"title": "Secret.docx", "process": "winword.exe", "pid": 123},
            }
        if calls["n"] == 2:
            return {
                "ok": False,
                "method": "direct",
                "error": "sendinput_failed",
                "detail": "粘贴失败：无法发送按键。",
                "foreground": {"title": "notepad", "process": "notepad.exe", "pid": 456},
            }
        return {"ok": True, "method": "dry_run"}

    monkeypatch.setattr(env.runtime, "do_inject", fake_inject)

    # 直发失败：保留待发送 + 明确诊断提示；不把前台窗口细节返给手机
    r = env.client.post("/api/utterance?mode=light&auto_send=1", content=b"fake-wav", headers=env.headers)
    assert r.status_code == 200
    body = r.json()
    assert body["sent"] is False
    assert "自动粘贴失败" in body["message"] and "管理员身份运行" in body["message"]
    assert "剪贴板" in body["message"]
    assert body["inject"]["clipboard_fallback"] is True
    assert "foreground" not in body["inject"]
    uid = body["id"]
    assert env.runtime.history.list()[0]["sent"] is False

    # commit 失败：保留待发送，返回诊断
    r = env.client.post("/api/commit", json={"id": uid}, headers=env.headers)
    assert r.status_code == 200
    body = r.json()
    assert body["sent"] is False
    assert "粘贴失败" in body["message"] and "无法发送按键" in body["message"]
    assert "foreground" not in body["inject"]

    # 再次 commit 成功
    r = env.client.post("/api/commit", json={"id": uid}, headers=env.headers)
    assert r.json()["sent"] is True
    assert env.runtime.history.list()[0]["sent"] is True


# ------------------------------------------------------------------ 剪贴板策略与粘贴诊断（mock Win32）

def _patch_clipboard(monkeypatch, *, clipboard_fail=False, ctrlv_ok=True, unicode_ok=True, mutate_after_v=False):
    state = {"clip": "old-clip", "set_calls": []}

    def fake_get():
        return state["clip"]

    def fake_set(text):
        state["set_calls"].append(text)
        if clipboard_fail:
            return False
        state["clip"] = text
        return True

    def fake_ctrl_v():
        if not ctrlv_ok:
            return False
        if mutate_after_v:
            state["clip"] = "user-copied"
        return True

    def fake_unicode(text, per_char_delay=0.002):
        return unicode_ok

    monkeypatch.setattr(injector, "get_clipboard_text", fake_get)
    monkeypatch.setattr(injector, "set_clipboard_text", fake_set)
    monkeypatch.setattr(injector, "send_ctrl_v", fake_ctrl_v)
    monkeypatch.setattr(injector, "send_unicode_text", fake_unicode)
    monkeypatch.setattr(injector, "time", SimpleNamespace(sleep=lambda *_: None))
    monkeypatch.setattr(injector, "get_foreground_info", lambda: {"title": "t", "process": "p.exe", "pid": 0})
    return state


def test_inject_smart_restore(monkeypatch):
    # 1) 智能恢复：剪贴板仍是本次文本 → 恢复原内容
    state = _patch_clipboard(monkeypatch)
    res = injector.inject_text("hello", method="clipboard", restore_clipboard=True, smart_restore=True)
    assert res["ok"] is True and res["method"] == "clipboard"
    assert res["restored_clipboard"] is True and res["clipboard_restore_skipped"] is False
    assert state["clip"] == "old-clip"

    # 2) 智能恢复：期间用户复制了别的内容 → 不覆盖
    state = _patch_clipboard(monkeypatch, mutate_after_v=True)
    res = injector.inject_text("hello", method="clipboard", restore_clipboard=True, smart_restore=True)
    assert res["ok"] is True and res["restored_clipboard"] is False and res["clipboard_restore_skipped"] is True
    assert state["clip"] == "user-copied"

    # 3) 关闭智能恢复：即使剪贴板已被改动也恢复旧内容（旧行为）
    state = _patch_clipboard(monkeypatch, mutate_after_v=True)
    res = injector.inject_text("hello", method="clipboard", restore_clipboard=True, smart_restore=False)
    assert res["restored_clipboard"] is True and state["clip"] == "old-clip"

    # 4) 不恢复
    state = _patch_clipboard(monkeypatch)
    res = injector.inject_text("hello", method="clipboard", restore_clipboard=False, smart_restore=True)
    assert res["ok"] is True and res["restored_clipboard"] is False and state["clip"] == "hello"


def test_inject_fallbacks_and_diagnostics(monkeypatch):
    # 剪贴板写入失败 → 回退 direct 成功
    state = _patch_clipboard(monkeypatch, clipboard_fail=True)
    res = injector.inject_text("hello", method="clipboard", smart_restore=True)
    assert res["ok"] is True and res["method"] == "direct"
    assert "无法写入剪贴板" in res.get("fallback_reason", "")
    assert state["clip"] == "old-clip"

    # 剪贴板与逐字都失败 → 保留文本到剪贴板并给出诊断
    state = _patch_clipboard(monkeypatch, ctrlv_ok=False, unicode_ok=False)
    monkeypatch.setattr(injector, "is_process_elevated", lambda pid: False)
    res = injector.inject_text("hello", method="clipboard", smart_restore=True)
    assert res["ok"] is False and res["error"] == "sendinput_failed"
    assert res["clipboard_fallback"] is True and state["clip"] == "hello"
    assert "保留在电脑剪贴板" in res["detail"] and "foreground" in res

    # 目标窗口是管理员进程且自身非管理员 → elevated_target 诊断
    _patch_clipboard(monkeypatch, ctrlv_ok=False, unicode_ok=False)
    monkeypatch.setattr(injector, "get_foreground_info", lambda: {"title": "管理员窗口", "process": "app.exe", "pid": 999})
    monkeypatch.setattr(injector, "is_process_elevated", lambda pid: True)
    monkeypatch.setattr(injector, "is_self_elevated", lambda: False)
    res = injector.inject_text("hello", method="direct")
    assert res["ok"] is False and res["error"] == "elevated_target"
    assert res["foreground_elevated"] is True
    assert "管理员身份运行" in res["detail"] and "app.exe" in res["detail"]


def test_injector_helpers_safe():
    info = injector.get_foreground_info()
    assert set(info.keys()) >= {"title", "process", "pid"}
    assert injector.is_process_elevated(0) is None
    assert injector.is_self_elevated() in (True, False)


# ------------------------------------------------------------------ 诊断包

def test_export_diagnostics_hides_secrets(env):
    logs = env.tmp / "logs"
    logs.mkdir(parents=True, exist_ok=True)
    (logs / "shunyu.log").write_text("INFO test line\n", encoding="utf-8")
    env.runtime.history.add("u1", "秘密历史文本SENSITIVE", "light", sent=True)
    env.runtime.devices.touch("device-secret-id", "My iPhone")
    env.runtime.rules_file.write_text(
        "dictionary:\n  - from: 秘密词\n    to: 正确词\n", encoding="utf-8"
    )
    env.runtime.reload_rules()

    out_dir = env.tmp / "diag"
    path = export_diagnostics(env.runtime, env.cfg, dest_dir=out_dir)
    assert path.exists() and path.suffix == ".zip"
    with zipfile.ZipFile(path) as zf:
        names = zf.namelist()
        assert "summary.txt" in names and "logs/shunyu.log" in names
        summary = zf.read("summary.txt").decode("utf-8")
        assert "INFO test line" in zf.read("logs/shunyu.log").decode("utf-8")
    assert TOKEN not in summary
    assert "秘密历史文本SENSITIVE" not in summary
    assert "device-secret-id" not in summary
    assert "秘密词" not in summary
    assert "配对 Token  : 已隐藏" in summary
    assert VERSION in summary
    assert "dictionary=1" in summary


# ------------------------------------------------------------------ 全局热键

def test_global_hotkey_lifecycle():
    assert HOTKEY_LABEL == "Ctrl+Alt+Space"
    hk = GlobalHotkey(None)
    started = hk.start()
    assert isinstance(started, bool)
    hk.stop()
    assert hk.running is False and hk.registered is False
    hk.stop()  # 幂等


def test_runtime_warmup_optional(tmp_path):
    # FakeASR 无 warmup、load_model=False：warmup_ms 为 0 不报错
    cfg = Config(token=TOKEN)
    cfg.warmup = True
    rt = Runtime(cfg, asr=FakeASR(), data_dir=tmp_path / "d", config_file=tmp_path / "c.json", load_model=False)
    assert rt.warmup_ms == 0.0
    assert rt.templates_public()[0]["id"] == "todo"
    # 默认模板文件已生成
    assert (tmp_path / "d" / "rules.yaml").exists()
    doc = load_rules_doc(tmp_path / "d" / "rules.yaml", ensure=False)
    assert "templates" in doc and "commands" in doc
