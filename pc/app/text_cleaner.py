"""瞬语 M0 — 规则整理引擎（不依赖小模型）。

设计原则：保守、可测试、纯字符串操作。保持与规划文档第 7 节一致。
"""
from __future__ import annotations

import re
from dataclasses import dataclass, field
from typing import Any


DEFAULT_FILLERS = [
    "嗯", "呃", "额", "啊", "哦", "哎", "唉",
    "就是说", "然后那个", "你知道吧", "怎么说呢", "然后",
]

# 弱填充词：只在后面跟着标点/空白时才删（避免误删“那个东西”等）
WEAK_FILLERS = ["那个", "这个这个"]

# 常见的合法叠词，避免被重复合并规则误伤
REDUP_WHITELIST = {
    "看看", "试试", "想想", "说说", "聊聊", "等等", "找找", "问问", "听听", "写写",
    "谢谢", "哈哈", "哈哈哈", "呵呵", "嘻嘻", "拜拜",
    "宝宝", "星星", "常常", "刚刚", "渐渐", "偷偷", "悄悄", "默默",
    "妈妈", "爸爸", "哥哥", "姐姐", "弟弟", "妹妹", "爷爷", "奶奶", "外婆", "外公",
    "慢慢", "好好", "多多", "轻轻", "深深", "远远", "紧紧", "纷纷", "处处",
    "天天", "年年", "月月", "时时", "人人", "样样", "种种", "个个",
}

# 允许合并的“双字重复”词元（如“我我觉得”“这个这个方案”）
DOUBLE_TOKENS = [
    "我们", "你们", "他们", "这个", "那个", "然后", "因为", "所以", "但是", "可以",
    "我", "你", "他", "她", "它", "这", "那", "是", "就", "在", "有", "的", "了",
]

COMMAND_MAP = {"新段落": "\n\n", "换行": "\n"}
DELETE_LAST_TOKEN = "__delete_last_sentence__"

EMOJI_RE = re.compile(
    "[" 
    "\U0001F300-\U0001FAFF"
    "\U00002600-\U000027BF"
    "\U0001F000-\U0001F2FF"
    "\uFE0F\u200D"
    "]"
)
# 识别异常时偶尔混入的其他语种字符（希伯来/阿拉伯/印度诸文字/泰/藏/缅甸/高棉）
OTHER_SCRIPTS_RE = re.compile(
    "["
    "\u0590-\u08FF"
    "\u0900-\u0DFF"
    "\u0E00-\u0EFF"
    "\u0F00-\u0FFF"
    "\u1000-\u109F"
    "\u1780-\u17FF"
    "]"
)
TAG_RE = re.compile(r"<\|[^|>]*\|>")
SENTENCE_END = "。！？!?…\n"

DEFAULT_RULES: dict[str, Any] = {
    "fillers": True,
    "repeats": True,
    "commands": True,
    "punctuation": True,
    "dictionary": [],
    "templates": [],
    "max_chars": 500,
    "add_final_period": True,
    "space_between_cjk_and_ascii": True,
    "strip_emoji": True,
    "strip_other_scripts": True,
    "filler_words": DEFAULT_FILLERS,
    "protect_words": [],
}


@dataclass
class CleanResult:
    text: str
    raw: str
    changes: dict[str, int] = field(default_factory=dict)
    template: str = ""


def _apply_delete_last(text: str, changes: dict[str, int]) -> str:
    """处理“删除上一句”口令：仅在句首或标点/空白后独立出现时生效。"""
    pattern = re.compile(
        r"(^|[。！？.!?，,、；;：:\n\s])[，,、；;：:\s]*删除上一句[，,、。！？.!?；;：:\s]*"
    )
    for _ in range(10):
        m = pattern.search(text)
        if not m:
            break
        boundary = m.group(1)
        before = text[: m.start()]
        if boundary and boundary not in " \t\r\n，,、；;：:":
            # 句末标点属于上一句，也一并作为被删除句的一部分
            pass
        elif boundary:
            before += boundary
        tail = text[m.end():]

        trimmed = before.rstrip(" \t\r\n，,、；;：:")
        keep = ""
        if trimmed:
            if trimmed[-1] in SENTENCE_END:
                search = trimmed[:-1].rstrip(" \t\r\n，,、；;：:")
                cut = -1
                for idx in range(len(search) - 1, -1, -1):
                    if search[idx] in SENTENCE_END:
                        cut = idx
                        break
                keep = search[: cut + 1].rstrip() if cut >= 0 else ""
            else:
                cut = -1
                for idx in range(len(trimmed) - 1, -1, -1):
                    if trimmed[idx] in SENTENCE_END:
                        cut = idx
                        break
                keep = trimmed[: cut + 1].rstrip() if cut >= 0 else ""
        tail = tail.lstrip(" \t\r\n，,、；;：:")
        if keep and tail:
            sep = "" if (keep[-1] in " \t\r\n" or tail[0] in " \t\r\n。！？.!?，,、；;：:") else " "
            text = keep + sep + tail
        else:
            text = (keep + tail).strip(" \t\r\n，,、；;：:")
        text = re.sub(r"[，,、；;：:]+\s*(?=[。！？.!?])", "", text)
        changes["commands"] = changes.get("commands", 0) + 1
    return text.strip()


def _apply_template(text: str, template_id: str | None, cfg: dict[str, Any]) -> tuple[str, str]:
    """套用场景模板（纯字符串 {text} 占位）；未知模板原样返回。"""
    if not template_id or not text:
        return text, ""
    for tpl in cfg.get("templates") or []:
        if isinstance(tpl, dict) and tpl.get("id") == template_id:
            fmt = str(tpl.get("format") or "")
            if "{text}" in fmt:
                return fmt.replace("{text}", text), template_id
            break
    return text, ""


def _count_sub(pattern: re.Pattern, repl, text: str, changes: dict[str, int], name: str):
    """执行 re.sub 并记录命中次数。"""
    new_text, n = pattern.subn(repl, text)
    if n:
        changes[name] = changes.get(name, 0) + n
    return new_text


def _merge_repeats(text: str, changes: dict[str, int]) -> str:
    # 三连及以上任意 1~3 字 CJK 单元（如 我我我 / 这个这个这个），白名单里的叠词跳过
    triple_re = re.compile(r"([\u4e00-\u9fff]{1,3})\1{2,}")

    def triple_sub(m: re.Match) -> str:
        full = m.group(0)
        if full in REDUP_WHITELIST:
            return full
        changes["repeats"] = changes.get("repeats", 0) + 1
        return m.group(1)

    text = triple_re.sub(triple_sub, text)

    # 常见词元的双字重复（我我 → 我、这个这个 → 这个）
    token_re = re.compile("(" + "|".join(re.escape(t) for t in sorted(DOUBLE_TOKENS, key=len, reverse=True)) + r")\1+")

    def token_sub(m: re.Match) -> str:
        full = m.group(0)
        if full in REDUP_WHITELIST:
            return full
        changes["repeats"] = changes.get("repeats", 0) + 1
        return m.group(1)

    text = token_re.sub(token_sub, text)
    return text


def clean_text(
    raw: str,
    mode: str = "light",
    rules: dict[str, Any] | None = None,
    template: str | None = None,
) -> CleanResult:
    """规则整理入口。

    mode: "raw" 只做清洗（去特殊标记/表情/首尾空白）；"light" 走轻整理流水线。
    template: 可选场景模板 id（来自 rules 的 templates 列表），在整理结果外层套用。
    """
    cfg = dict(DEFAULT_RULES)
    # 允许用户配置覆盖（例如 protect_words 追加）
    user = rules or {}
    if user:
        protected = list(cfg.get("protect_words", [])) + list(user.get("protect_words", []))
        cfg.update({k: v for k, v in user.items() if k != "protect_words"})
        cfg["protect_words"] = protected

    changes: dict[str, int] = {}
    original_raw = raw or ""

    # 步骤 0：基础清洗（raw/light 共用）
    text = original_raw.replace("\r\n", "\n").replace("\r", "\n")
    n_tags = len(TAG_RE.findall(text))
    if n_tags:
        changes["strip_tags"] = n_tags
    text = TAG_RE.sub("", text)
    if cfg.get("strip_emoji", True):
        m = EMOJI_RE.findall(text)
        if m:
            changes["strip_emoji"] = len(m)
        text = EMOJI_RE.sub("", text)
    if cfg.get("strip_other_scripts", True):
        m = OTHER_SCRIPTS_RE.findall(text)
        if m:
            changes["strip_other_scripts"] = len(m)
        text = OTHER_SCRIPTS_RE.sub("", text)
    text = re.sub(r"[ \t\u3000]+", " ", text)
    text = re.sub(r" *\n *", "\n", text).strip()

    if mode == "raw":
        text, used_tpl = _apply_template(text, template, cfg)
        return CleanResult(text=text, raw=original_raw, changes=changes, template=used_tpl)

    if not text:
        return CleanResult(text="", raw=original_raw, changes=changes)

    # 允许通过 protect_words 保护某些片段不被填充词/重复规则改动
    # 做法：先换成占位符，最后换回。
    protected: list[str] = [p for p in cfg.get("protect_words", []) if p]
    placeholders: dict[str, str] = {}
    for i, word in enumerate(protected):
        ph = f"\uE000{i}\uE001"  # 私有区字符
        if word in text:
            text = text.replace(word, ph)
            placeholders[ph] = word

    # 步骤 1：语音口令
    if cfg.get("commands", True):
        command_map = cfg.get("command_map") or COMMAND_MAP
        if DELETE_LAST_TOKEN in command_map.values():
            text = _apply_delete_last(text, changes)
        for cmd, rep in command_map.items():
            if rep == DELETE_LAST_TOKEN:
                continue
            if cmd == "换行":
                pattern = re.compile(r"(?<!不)换行(?!符|行)")
            else:
                pattern = re.compile(re.escape(cmd))
            text = _count_sub(pattern, rep, text, changes, "commands")
        # 清理换行两侧的标点/空格：如 "第二行，\n\n，第三段" -> "第二行\n\n第三段"（保留换行数量）
        text = re.sub(r"[，,、；;：:]?[ \t]*(\n+)[\n \t，,、；;：:]*", lambda m: m.group(1), text)
        text = re.sub(r"\n{3,}", "\n\n", text)
        text = text.strip("\n")

    # 步骤 2：填充词 / 口头禅（句首或标点之后）
    if cfg.get("fillers", True):
        fillers = [f for f in cfg.get("filler_words", DEFAULT_FILLERS) if f]
        if fillers:
            alt = "|".join(re.escape(f) for f in sorted(fillers, key=len, reverse=True))
            lead_re = re.compile(rf"(^|[，,。.！!？?；;：:、\s])(?:(?:{alt})[，,、\s]*)+")
            text = _count_sub(lead_re, r"\1", text, changes, "fillers")
            # 弱填充词（那个/这个这个）：后面紧跟标点或空白才删
            weak = [f for f in WEAK_FILLERS if f]
            if weak:
                weak_alt = "|".join(re.escape(f) for f in sorted(weak, key=len, reverse=True))
                weak_re = re.compile(rf"(^|[，,。！？；：、\s])(?:{weak_alt})(?=[，,、；;：:\s])")
                text = _count_sub(weak_re, r"\1", text, changes, "fillers")
            # 句尾口气词（啊/哇/呀/啦/嘛/呃/嗯等）在标点或结尾前去掉
            tail_re = re.compile(r"(?:啊|哇|呀|啦|嘛|呃|嗯|哎|唉)(?=[，。！？,.!?；;：:]|$)")
            text = _count_sub(tail_re, "", text, changes, "fillers")
        text = re.sub(r"^[，,、；;：:\s]+", "", text)

    # 步骤 3：重复词合并
    if cfg.get("repeats", True):
        text = _merge_repeats(text, changes)

    # 步骤 4：词典纠错（精确替换，按 from 长度降序）
    dictionary = cfg.get("dictionary") or []
    if dictionary:
        items = sorted(dictionary, key=lambda d: len(d.get("from", "")), reverse=True)
        for item in items:
            src, dst = item.get("from", ""), item.get("to", "")
            if src and src in text:
                cnt = text.count(src)
                text = text.replace(src, dst)
                changes["dictionary"] = changes.get("dictionary", 0) + cnt

    # 还原保护词
    for ph, word in placeholders.items():
        text = text.replace(ph, word)

    # 步骤 5：标点与空格规范
    if cfg.get("punctuation", True):
        # 中文标点两侧不需要空格；中文与中文之间的空格去掉
        text = re.sub(r"[ \t]+([，。！？；：、])", r"\1", text)
        text = re.sub(r"([，。！？；：、])[ \t]+", r"\1", text)
        text = re.sub(r"(?<=[\u4e00-\u9fff])[ \t]+(?=[\u4e00-\u9fff])", "", text)
        # 合并重复标点（保留 "??"/"!!" 这类强调？保守：只合并完全相同的 ，。；：、）
        text = re.sub(r"([，,、；;：:])\1+", r"\1", text)
        text = re.sub(r"([。.！!？?])\1{2,}", r"\1", text)
        text = re.sub(r"[ \t]+", " ", text).strip()
        # 中英混排：中文与英文字母/数字之间补一个空格（可配置关闭）
        if cfg.get("space_between_cjk_and_ascii", True):
            text = re.sub(r"(?<=[\u4e00-\u9fff])(?=[A-Za-z0-9])", " ", text)
            text = re.sub(r"(?<=[A-Za-z0-9])(?=[\u4e00-\u9fff])", " ", text)
            text = re.sub(r"[ \t]{2,}", " ", text).strip()
        if cfg.get("add_final_period", True) and text and not text.endswith("\n"):
            if text[-1] in "，,":
                text = text[:-1] + "。"
            elif text[-1] not in "。！？.!?…；;：:、\"'”’）)】]":
                text += "。"

    # 步骤 6：长度保护 / 空保护
    max_chars = int(cfg.get("max_chars", 500))
    if not text and changes.get("commands"):
        # 口令把内容全部删掉（如“删除上一句”删空了）→ 返回空，交由服务端提示未识别
        return CleanResult(text="", raw=original_raw, changes=changes)
    if not text or len(text) > max_chars:
        fallback = re.sub(r"\s+", " ", original_raw).strip()
        fallback, used_tpl = _apply_template(fallback[:max_chars], template, cfg)
        return CleanResult(text=fallback, raw=original_raw, changes={**changes, "fallback": 1}, template=used_tpl)

    text, used_tpl = _apply_template(text, template, cfg)
    return CleanResult(text=text, raw=original_raw, changes=changes, template=used_tpl)
