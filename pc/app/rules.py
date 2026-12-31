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

# 语音口令：独立出现（句首或标点/空白后）时生效
# “删除上一句”的值 __delete_last_sentence__ 是内置动作：丢弃刚说的最后一句
commands:
  换行: "\n"
  新段落: "\n\n"
  删除上一句: "__delete_last_sentence__"

# 词典纠错 / 热词：识别结果里的左侧写法 -> 右侧正确写法（可在托盘“词典与热词…”里管理）
dictionary: []
#  - from: checkGPT
#    to: ChatGPT
#  - from: 讯飞
#    to: 讯飞

# 场景模板：手机端选择后，套用在整理完成的文本外层（{text} 为整理后的文本）
templates:
  - id: todo
    name: 待办
    format: "- [ ] {text}"
  - id: email
    name: 邮件
    format: "主题：{text}"
  - id: quote
    name: 引用
    format: "> {text}"

# 数字：依赖 SenseVoice 的 ITN（use_itn=true），保留开关备用
numbers:
  enable: true

# 标点规范
punctuation:
  add_final_period: true          # 句末没有标点时补句号
  space_between_cjk_and_ascii: true  # 中文与英文字母/数字之间加一个空格

strip_emoji: true                 # 去掉表情符号
strip_other_scripts: true         # 去掉识别异常产生的其他语种文字（僧伽罗/泰/阿拉伯等）
max_chars: 500                    # 超过该字数时回退原文
"""

DELETE_LAST_TOKEN = "__delete_last_sentence__"
DEFAULT_TEMPLATES = [
    {"id": "todo", "name": "待办", "format": "- [ ] {text}"},
    {"id": "email", "name": "邮件", "format": "主题：{text}"},
    {"id": "quote", "name": "引用", "format": "> {text}"},
]


TEMPLATES_YAML_BLOCK = r"""
# 场景模板：手机端选择后，套用在整理完成的文本外层（{text} 为整理后的文本）
templates:
  - id: todo
    name: 待办
    format: "- [ ] {text}"
  - id: email
    name: 邮件
    format: "主题：{text}"
  - id: quote
    name: 引用
    format: "> {text}"
"""


def upgrade_rules_file(path: Path) -> bool:
    """给旧版（M1）rules.yaml 补齐 M2 新增项：templates 与“删除上一句”口令。

    只在缺项时追加/插入，不改动已有自定义内容与注释；无法解析的 YAML 不做修改。
    返回是否修改了文件。
    """
    import os
    import re

    path = Path(path)
    if not path.exists():
        return False
    text = path.read_text(encoding="utf-8")
    try:
        import yaml

        doc = yaml.safe_load(text)
    except Exception:  # noqa: BLE001
        return False
    if not isinstance(doc, dict):
        return False

    changed = False
    commands = doc.get("commands")
    if commands is None or isinstance(commands, dict):
        need_delete = not (isinstance(commands, dict) and "删除上一句" in commands)
        if need_delete:
            lines = text.splitlines(keepends=True)
            idx = next((i for i, line in enumerate(lines) if re.match(r"^commands\s*:\s*(#.*)?$", line)), None)
            if idx is not None:
                lines.insert(idx + 1, '  删除上一句: "__delete_last_sentence__"\n')
                text = "".join(lines)
                changed = True
            elif commands is None:
                text = (
                    text.rstrip()
                    + '\n\n# 语音口令（M2 新增“删除上一句”：丢弃刚说的最后一句）\n'
                    + 'commands:\n  换行: "\\n"\n  新段落: "\\n\\n"\n  删除上一句: "__delete_last_sentence__"\n'
                )
                changed = True

    if "templates" not in doc:
        text = text.rstrip() + "\n" + TEMPLATES_YAML_BLOCK
        changed = True

    if not changed:
        return False
    try:
        parsed = yaml.safe_load(text)
    except Exception:  # noqa: BLE001
        return False
    if not isinstance(parsed, dict) or "templates" not in parsed:
        return False
    tmp = path.with_suffix(path.suffix + ".tmp")
    tmp.write_text(text, encoding="utf-8")
    os.replace(tmp, path)
    logger.info("[rules] 已为旧规则文件补齐 M2 新项: %s", path)
    return True


def ensure_rules_file(path: Path) -> Path:
    """rules.yaml 不存在时生成默认模板；旧版模板自动补齐 M2 新项。"""
    path = Path(path)
    path.parent.mkdir(parents=True, exist_ok=True)
    if not path.exists():
        path.write_text(DEFAULT_RULES_YAML, encoding="utf-8")
    else:
        try:
            upgrade_rules_file(path)
        except Exception:  # noqa: BLE001
            logger.exception("[rules] 升级旧规则文件失败（保持原文件）")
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

    templates = data.get("templates")
    if isinstance(templates, list):
        tpls = []
        seen: set[str] = set()
        for item in templates:
            if not isinstance(item, dict):
                continue
            tid = str(item.get("id") or "").strip()
            fmt = str(item.get("format") or "")
            if not tid or tid in seen or "{text}" not in fmt:
                continue
            seen.add(tid)
            tpls.append({
                "id": tid,
                "name": str(item.get("name") or tid).strip() or tid,
                "format": fmt,
            })
        out["templates"] = tpls

    if "strip_other_scripts" in data:
        out["strip_other_scripts"] = bool(data["strip_other_scripts"])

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


def load_rules_doc(path: Path | None = None, *, ensure: bool = True) -> dict[str, Any]:
    """读取 rules.yaml 的原始字典（不做结构转换）；损坏或缺失时返回 {}。"""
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
    if not isinstance(data, dict):
        if data is not None:
            logger.warning("[rules] %s 顶层不是映射表，使用内置默认规则", path)
        return {}
    return data


def load_rules_file(path: Path | None = None, *, ensure: bool = True) -> dict[str, Any]:
    """读取 rules.yaml 并返回引擎规则；解析失败时回退空覆盖（使用内置默认）。"""
    return to_engine_rules(load_rules_doc(path, ensure=ensure))


# ---------------------------------------------------------------- 词典读写（供词典窗口使用）

def read_dictionary(path: Path | None = None) -> list[dict[str, str]]:
    doc = load_rules_doc(path, ensure=True)
    raw = doc.get("dictionary")
    if not isinstance(raw, list):
        return []
    items: list[dict[str, str]] = []
    for it in raw:
        if isinstance(it, dict) and str(it.get("from") or "").strip():
            items.append({"from": str(it.get("from")).strip(), "to": str(it.get("to") or "")})
    return items


def _normalize_dictionary(items: list[dict[str, Any]] | None) -> list[dict[str, str]]:
    out: list[dict[str, str]] = []
    seen: set[str] = set()
    for it in items or []:
        if not isinstance(it, dict):
            continue
        src = str(it.get("from") or "").strip()
        dst = str(it.get("to") or "").strip()
        if not src or src in seen:
            continue
        seen.add(src)
        out.append({"from": src, "to": dst})
    return out


def _dictionary_block(items: list[dict[str, str]]) -> str:
    import json

    if not items:
        return "dictionary: []\n"
    lines = ["dictionary:\n"]
    for it in items:
        lines.append(f"  - from: {json.dumps(it['from'], ensure_ascii=False)}\n")
        lines.append(f"    to: {json.dumps(it['to'], ensure_ascii=False)}\n")
    return "".join(lines)


def update_dictionary(path: Path, items: list[dict[str, Any]]) -> list[dict[str, str]]:
    """把 dictionary 写回 rules.yaml，尽量保留文件其余内容与注释。

    只替换顶层 `dictionary:` 段（到下一顶层键之前）；若结果无法通过 YAML 校验
    （例如文件结构特殊），回退为整文件重新序列化。返回写入的词典条目。
    """
    import os
    import re

    path = Path(path)
    ensure_rules_file(path)
    clean = _normalize_dictionary(items)
    text = path.read_text(encoding="utf-8")
    block = _dictionary_block(clean)

    new_text: str | None = None
    lines = text.splitlines(keepends=True)
    start = None
    for idx, line in enumerate(lines):
        if re.match(r"^dictionary\s*:", line):
            start = idx
            break
    candidate = None
    if start is not None:
        end = start + 1
        # 只吃掉缩进的列表项；顶格注释、空行和下一个顶层键保持原样
        while end < len(lines) and (lines[end].startswith(" ") or lines[end].startswith("\t")):
            end += 1
        candidate = "".join(lines[:start]) + block + "".join(lines[end:])
    else:
        candidate = text.rstrip() + "\n\n" + block
    try:
        import yaml

        parsed = yaml.safe_load(candidate)
        got = parsed.get("dictionary") if isinstance(parsed, dict) else None
        if isinstance(got, list):
            norm = []
            for it in got:
                if isinstance(it, dict) and it.get("from"):
                    norm.append({"from": str(it.get("from")), "to": str(it.get("to") or "")})
            if norm == clean:
                new_text = candidate
    except Exception:  # noqa: BLE001
        new_text = None

    if new_text is None:
        import yaml

        doc = load_rules_doc(path, ensure=False)
        doc["dictionary"] = clean
        new_text = (
            "# 瞬语 · 规则整理配置（由词典管理保存；完整字段见默认模板）\n"
            + yaml.safe_dump(doc, allow_unicode=True, sort_keys=False)
        )

    tmp = path.with_suffix(path.suffix + ".tmp")
    tmp.write_text(new_text, encoding="utf-8")
    os.replace(tmp, path)
    logger.info("[rules] dictionary 已更新（%d 条）", len(clean))
    return clean
