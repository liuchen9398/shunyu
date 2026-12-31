"""规则整理引擎单元测试。"""
from app.text_cleaner import clean_text


def test_basic_fillers_and_repeats():
    r = clean_text("嗯，我我我觉得这个方案可以，然后明天再确认一下。", mode="light")
    assert r.text == "我觉得这个方案可以，明天再确认一下。"
    assert r.changes.get("fillers", 0) >= 1
    assert r.changes.get("repeats", 0) >= 1


def test_reduplication_whitelist():
    r = clean_text("这个这个方案我们可以试试，我我我先看看。", mode="light")
    assert r.text == "这个方案我们可以试试，我先看看。"


def test_protect_weak_filler_word():
    # “那个东西”不能被“那个”填充词规则误删
    r = clean_text("那个东西呢？", mode="light")
    assert r.text == "那个东西呢？"


def test_commands():
    r = clean_text("第一行，换行，第二行，新段落，第三段。", mode="light")
    assert r.text == "第一行\n第二行\n\n第三段。"


def test_trailing_particle():
    r = clean_text("你好啊。", mode="light")
    assert r.text == "你好。"
    r = clean_text("你好哇。", mode="light")
    assert r.text == "你好。"


def test_raw_mode_keeps_fillers():
    r = clean_text("嗯，我我我觉得可以。", mode="raw")
    assert r.text == "嗯，我我我觉得可以。"


def test_empty_and_noise():
    assert clean_text("", mode="light").text == ""
    assert clean_text("   ", mode="light").text == ""


def test_special_tokens_and_emoji():
    r = clean_text("<|zh|><|NEUTRAL|>你好😀", mode="light")
    assert r.text == "你好。"
    assert r.changes.get("strip_tags", 0) == 2
    assert r.changes.get("strip_emoji", 0) >= 1


def test_protect_words():
    r = clean_text("那个东西呢？", mode="light", rules={"protect_words": ["那个东西"]})
    assert "那个东西" in r.text


def test_dictionary():
    r = clean_text("请用讯飞输入法。", mode="light", rules={"dictionary": [{"from": "讯飞", "to": "微信"}]})
    assert r.text == "请用微信输入法。"


def test_add_final_period():
    assert clean_text("明天见", mode="light").text == "明天见。"
    assert clean_text("明天见，", mode="light").text == "明天见。"


def test_mixed_english():
    r = clean_text("帮我打开 ChatGPT 然后搜索最新的 React 文档。", mode="light")
    assert r.text == "帮我打开 ChatGPT 搜索最新的 React 文档。"
