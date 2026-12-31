"""瞬语 — 规则配置文件（rules.yaml）的生成、读取与结构转换。

rules.yaml 面向用户，结构见规划 7.3；text_cleaner 内部使用扁平键（fillers/protect_words/...）。
"""
from __future__ import annotations

import logging
from pathlib import Path
from typing import Any

logger = logging.getLogger("shunyu")

DEFAULT_RULES_YAML = r"""# 瞬语 · 规则整理配置（轻整理模式）
# 修改后：托盘菜单 → 设置… → 重新加载规则（或重启客户端）
# 语法：YAML。中文冒号、引号注意使用英文半角；"\n" 表示换行。
version: 1

# 句首 / 标点后 / 空白后的口头禅（会被去掉）
fillers:
  - 嗯
  - 呃
  - 额
  - 啊
  - 哦
  - 哎
  - 唉
  - 就是说
  - 然后那个
  - 你知道吧
  - 怎么说呢
  - 然后

# 保护词：这些片段不会被去填充词 / 重复合并误改
protect_words:
  - 那个东西
  - 然后呢

# 语音口令（独立出现时替换为对应文本）
commands:
  换行: "\n"
  新段落: "\n\n"

# 词典纠错：语音识别结果 -> 正确写法（示例，按需取消注释并修改）
dictionary: []
#  - from: checkGPT
#    to: ChatGPT
#  - from: 讯飞
#    to: 讯飞

# 数字：依赖 SenseVoice 的 ITN（use_itn=true），保留开关备用
numbers:
  enable: true

# 标点规范
punctuation:
  add_final_period: true          # 句末没有标点时补句号
  space_between_cjk_and_ascii: true  # 中文与英文字母/数字之间加一个空格

strip_emoji: true                 # 去掉表情符号
max_chars: 500                    # 超过该字数时回退原文
"""


def ensure_rules_file(path: Path) -> Path:
    """rules.yaml 不存在时生成默认模板。"""
    path = Path(path)
    path.parent.mkdir(parents=True, exist_ok=True)
    if not path.exists():
        path.write_text(DEFAULT_RULES_YAML, encoding="utf-8")
    return path


def to_engine_rules(data: dict[str, Any] | None) -> dict[str, Any]:
    """把 rules.yaml 的结构转换为 text_cleaner 引擎使用的扁平规则字典。"""
    data = data if isinstance(data, dict) else {}
    out: dict[str, Any] = {}

    fillers = data.get("fillers")
    if isinstance(fillers, list):
        out["fillers"] = True
        words = [str(x) for x in fillers if x is not None and str(x).strip()]
        if words:
            out["filler_words"] = words
    elif isinstance(fillers, bool):
        out["fillers"] = fillers

    cmds = data.get("commands")
    if isinstance(cmds, dict):
        cmd_map = {str(k): str(v) for k, v in cmds.items() if str(k).strip()}
        if cmd_map:
            out["commands"] = True
            out["command_map"] = cmd_map
    elif isinstance(cmds, bool):
        out["commands"] = cmds

    protected = data.get("protect_words")
    if isinstance(protected, list):
        out["protect_words"] = [str(x) for x in protected if x is not None and str(x)]

    dictionary = data.get("dictionary")
    if isinstance(dictionary, list):
        items = []
        for item in dictionary:
            if isinstance(item, dict) and item.get("from"):
                items.append({"from": str(item.get("from", "")), "to": str(item.get("to", ""))})
        out["dictionary"] = items

    try:
        if "max_chars" in data and data["max_chars"] is not None:
            out["max_chars"] = max(1, int(data["max_chars"]))
    except (TypeError, ValueError):
        pass

    punct = data.get("punctuation")
    if isinstance(punct, dict):
        out["punctuation"] = True
        if "add_final_period" in punct:
            out["add_final_period"] = bool(punct["add_final_period"])
        if "space_between_cjk_and_ascii" in punct:
            out["space_between_cjk_and_ascii"] = bool(punct["space_between_cjk_and_ascii"])
    elif isinstance(punct, bool):
        out["punctuation"] = punct

    if "strip_emoji" in data:
        out["strip_emoji"] = bool(data["strip_emoji"])

    return out


def load_rules_file(path: Path | None = None, *, ensure: bool = True) -> dict[str, Any]:
    """读取 rules.yaml 并返回引擎规则；解析失败时回退空覆盖（使用内置默认）。"""
    if path is None:
        from .config import rules_path

        path = rules_path()
    path = Path(path)
    if ensure:
        ensure_rules_file(path)
    try:
        import yaml

        data = yaml.safe_load(path.read_text(encoding="utf-8"))
    except Exception as exc:  # 损坏的 YAML 不应让服务崩溃
        logger.warning("[rules] 读取 %s 失败，使用内置默认规则: %s", path, exc)
        return {}
    if data is None:
        return {}
    if not isinstance(data, dict):
        logger.warning("[rules] %s 顶层不是映射表，使用内置默认规则", path)
        return {}
    return to_engine_rules(data)
