//! 规则配置（rules.yaml）的读取、旧版升级与词典写回（与 Python 版 M2 行为一致）。

use crate::config::rules_path;
use serde_json::{json, Value};
use std::path::Path;

pub const DELETE_LAST_TOKEN: &str = "__delete_last_sentence__";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DictItem {
    pub from: String,
    pub to: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Template {
    pub id: String,
    pub name: String,
    pub format: String,
    /// `rule`（默认，仅套 format）或 `llm`（先用本地小模型润色 base，再套 format）。
    pub engine: String,
    /// `engine: llm` 时给本地模型的整理要求；空则用默认润色提示词。
    pub prompt: String,
}

/// 自定义正则替换（`replacements`）：pattern 用 fancy-regex 语法，replacement 支持 `$1` 捕获组。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReplacementItem {
    pub pattern: String,
    pub replacement: String,
}

pub const DEFAULT_FILLERS: &[&str] = &[
    "嗯", "呃", "额", "啊", "哦", "哎", "唉", "就是说", "也就是说", "等于说", "然后那个", "你知道吧",
    "怎么说呢", "然后", "那什么", "反正就是",
];

#[derive(Clone, Debug)]
pub struct EngineRules {
    pub fillers_enabled: bool,
    pub filler_words: Vec<String>,
    pub repeats: bool,
    pub commands_enabled: bool,
    pub command_map: Vec<(String, String)>,
    pub protect_words: Vec<String>,
    pub dictionary: Vec<DictItem>,
    pub replacements: Vec<ReplacementItem>,
    pub templates: Vec<Template>,
    pub punctuation_enabled: bool,
    pub add_final_period: bool,
    pub space_between_cjk_and_ascii: bool,
    pub structured_enabled: bool,
    pub strip_emoji: bool,
    pub strip_other_scripts: bool,
    pub max_chars: usize,
}

impl Default for EngineRules {
    fn default() -> Self {
        Self {
            fillers_enabled: true,
            filler_words: DEFAULT_FILLERS.iter().map(|s| s.to_string()).collect(),
            repeats: true,
            commands_enabled: true,
            command_map: vec![
                ("新段落".to_string(), "\n\n".to_string()),
                ("换行".to_string(), "\n".to_string()),
            ],
            protect_words: Vec::new(),
            dictionary: Vec::new(),
            replacements: Vec::new(),
            templates: Vec::new(),
            punctuation_enabled: true,
            add_final_period: true,
            space_between_cjk_and_ascii: true,
            structured_enabled: true,
            strip_emoji: true,
            strip_other_scripts: true,
            max_chars: 3000,
        }
    }
}

pub const DEFAULT_RULES_YAML: &str = r#"# 瞬语 · 规则整理配置（轻整理模式）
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
  - 也就是说
  - 等于说
  - 然后那个
  - 你知道吧
  - 怎么说呢
  - 然后
  - 那什么
  - 反正就是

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

# 轻结构化：口述“第一/第二”“首先/其次/最后”“1. 2. 3.”自动分行编号（false 关闭）
structured: true

# 自定义正则替换（可留空）：pattern 用 fancy-regex 语法，replacement 支持 $1 捕获组
replacements: []
#  - pattern: "方案\\s*(\\d+)"
#    replacement: "方案 $1"

# 场景模板：手机端选择后，套用在整理完成的文本外层（{text} 为整理后的文本）
# engine: rule（默认，仅套格式）| llm（由本地模型润色或在线 API 整理，再套 format）
# prompt: engine 为 llm 时发给整理模型的要求（省略则用默认提示词）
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
  - id: req
    name: 需求整理
    engine: llm
    format: "{text}"
    prompt: "你是产品需求整理助手。把用户的口述整理成结构化的 Vibe Coding 需求文档，使用 Markdown 输出，包含以下小节：## 目标、## 约束条件、## 验收标准。保留口述中的全部信息与数字，不添加未提及的功能，不写客套话；只输出文档正文。"
  - id: minutes
    name: 会议纪要
    engine: llm
    format: "{text}"
    prompt: "你是会议纪要助手。把用户的口述整理成简洁的会议纪要，使用 Markdown 输出，包含以下小节：## 议题、## 结论、## 待办。待办尽量写明负责人与时间（仅限口述中提到的）；保留全部信息与数字，不编造内容；只输出纪要正文。"

# 数字：依赖 SenseVoice 的 ITN（use_itn=true），保留开关备用
numbers:
  enable: true

# 标点规范
punctuation:
  add_final_period: true          # 句末没有标点时补句号
  space_between_cjk_and_ascii: true  # 中文与英文字母/数字之间加一个空格

strip_emoji: true                 # 去掉表情符号
strip_other_scripts: true         # 去掉识别异常产生的其他语种文字（僧伽罗/泰/阿拉伯等）
max_chars: 3000                   # 超过该字数时回退原文（不截断）
"#;

pub const TEMPLATES_YAML_BLOCK: &str = r#"
# 场景模板：手机端选择后，套用在整理完成的文本外层（{text} 为整理后的文本）
# engine: rule（默认，仅套格式）| llm（由本地模型润色或在线 API 整理，再套 format）
# prompt: engine 为 llm 时发给整理模型的要求（省略则用默认提示词）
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
  - id: req
    name: 需求整理
    engine: llm
    format: "{text}"
    prompt: "你是产品需求整理助手。把用户的口述整理成结构化的 Vibe Coding 需求文档，使用 Markdown 输出，包含以下小节：## 目标、## 约束条件、## 验收标准。保留口述中的全部信息与数字，不添加未提及的功能，不写客套话；只输出文档正文。"
  - id: minutes
    name: 会议纪要
    engine: llm
    format: "{text}"
    prompt: "你是会议纪要助手。把用户的口述整理成简洁的会议纪要，使用 Markdown 输出，包含以下小节：## 议题、## 结论、## 待办。待办尽量写明负责人与时间（仅限口述中提到的）；保留全部信息与数字，不编造内容；只输出纪要正文。"
"#;

/// 0.9.0 新增的在线长结构化模板（用于旧默认三项模板的自动追加）。
const LLM_TEMPLATES_YAML: &str = r#"  - id: req
    name: 需求整理
    engine: llm
    format: "{text}"
    prompt: "你是产品需求整理助手。把用户的口述整理成结构化的 Vibe Coding 需求文档，使用 Markdown 输出，包含以下小节：## 目标、## 约束条件、## 验收标准。保留口述中的全部信息与数字，不添加未提及的功能，不写客套话；只输出文档正文。"
  - id: minutes
    name: 会议纪要
    engine: llm
    format: "{text}"
    prompt: "你是会议纪要助手。把用户的口述整理成简洁的会议纪要，使用 Markdown 输出，包含以下小节：## 议题、## 结论、## 待办。待办尽量写明负责人与时间（仅限口述中提到的）；保留全部信息与数字，不编造内容；只输出纪要正文。"
"#;

/// 把 0.9.0 新增的 `req`/`minutes` 模板追加到旧默认三项 `templates:` 块末尾。
fn append_llm_templates(text: &str) -> Option<String> {
    let re = regex::Regex::new(r"^templates\s*:\s*(#.*)?$").ok()?;
    let lines: Vec<&str> = text.split_inclusive('\n').collect();
    let start = lines.iter().position(|l| re.is_match(l.trim_end_matches(['\r', '\n'])))?;
    let mut last_item: Option<usize> = None;
    let mut i = start + 1;
    while i < lines.len() {
        let trim = lines[i].trim_end_matches(['\r', '\n']);
        if trim.trim().is_empty() {
            i += 1;
            continue;
        }
        if trim.starts_with(' ') || trim.starts_with('\t') {
            if !trim.trim_start().starts_with('#') {
                last_item = Some(i);
            }
            i += 1;
            continue;
        }
        break;
    }
    let last = last_item?;
    let mut out = String::new();
    for (idx, line) in lines.iter().enumerate() {
        out.push_str(line);
        if idx == last {
            if !line.ends_with('\n') {
                out.push('\n');
            }
            out.push_str(LLM_TEMPLATES_YAML);
        }
    }
    Some(out)
}

pub fn parse_yaml_json(text: &str) -> Option<Value> {
    let v: serde_yaml::Value = serde_yaml::from_str(text).ok()?;
    if v.is_null() {
        return None;
    }
    serde_json::to_value(v).ok()
}

/// 把 YAML/dict 形式的规则字段应用到 base 上（宽松解析，与 Python to_engine_rules 对齐）。
pub fn apply_rules_json(base: &mut EngineRules, data: &Value, append_protect: bool) {
    let Some(obj) = data.as_object() else {
        return;
    };
    if let Some(f) = obj.get("fillers") {
        if let Some(arr) = f.as_array() {
            base.fillers_enabled = true;
            let words: Vec<String> = arr
                .iter()
                .filter_map(|x| x.as_str())
                .map(|s| s.to_string())
                .filter(|s| !s.trim().is_empty())
                .collect();
            if !words.is_empty() {
                base.filler_words = words;
            }
        } else if let Some(b) = f.as_bool() {
            base.fillers_enabled = b;
        }
    }
    if let Some(c) = obj.get("commands") {
        if let Some(map) = c.as_object() {
            let mut cmds = Vec::new();
            for (k, v) in map {
                let ks = k.trim();
                if ks.is_empty() {
                    continue;
                }
                let vs = match v {
                    Value::String(s) => s.clone(),
                    Value::Null => String::new(),
                    other => other.to_string(),
                };
                cmds.push((ks.to_string(), vs));
            }
            if !cmds.is_empty() {
                base.commands_enabled = true;
                base.command_map = cmds;
            }
        } else if let Some(b) = c.as_bool() {
            base.commands_enabled = b;
        }
    }
    if let Some(p) = obj.get("protect_words").and_then(|v| v.as_array()) {
        let words: Vec<String> = p
            .iter()
            .filter_map(|x| x.as_str())
            .filter(|s| !s.is_empty())
            .map(|s| s.to_string())
            .collect();
        if append_protect {
            base.protect_words.extend(words);
        } else {
            base.protect_words = words;
        }
    }
    if let Some(d) = obj.get("dictionary").and_then(|v| v.as_array()) {
        let mut items = Vec::new();
        for it in d {
            if let Some(o) = it.as_object() {
                if let Some(from) = o.get("from").and_then(|x| x.as_str()) {
                    if !from.is_empty() {
                        let to = o.get("to").and_then(|x| x.as_str()).unwrap_or("").to_string();
                        items.push(DictItem { from: from.to_string(), to });
                    }
                }
            }
        }
        base.dictionary = items;
    }
    if let Some(r) = obj.get("replacements") {
        if let Some(arr) = r.as_array() {
            let mut items = Vec::new();
            for it in arr {
                if let Some(o) = it.as_object() {
                    let pattern = o.get("pattern").and_then(|x| x.as_str()).unwrap_or("").trim();
                    if pattern.is_empty() || fancy_regex::Regex::new(pattern).is_err() {
                        continue;
                    }
                    let replacement = o.get("replacement").and_then(|x| x.as_str()).unwrap_or("").to_string();
                    items.push(ReplacementItem { pattern: pattern.to_string(), replacement });
                }
            }
            base.replacements = items;
        } else if let Some(b) = r.as_bool() {
            if !b {
                base.replacements.clear();
            }
        }
    }
    if let Some(b) = obj.get("structured").and_then(|x| x.as_bool()) {
        base.structured_enabled = b;
    }
    if let Some(t) = obj.get("templates").and_then(|v| v.as_array()) {
        let mut tpls = Vec::new();
        let mut seen = std::collections::HashSet::new();
        for it in t {
            if let Some(o) = it.as_object() {
                let id = o.get("id").and_then(|x| x.as_str()).unwrap_or("").trim().to_string();
                let fmt = o.get("format").and_then(|x| x.as_str()).unwrap_or("").to_string();
                if id.is_empty() || !seen.insert(id.clone()) || !fmt.contains("{text}") {
                    continue;
                }
                let name = o
                    .get("name")
                    .and_then(|x| x.as_str())
                    .map(|s| s.trim().to_string())
                    .filter(|s| !s.is_empty())
                    .unwrap_or_else(|| id.clone());
                let engine = match o
                    .get("engine")
                    .and_then(|x| x.as_str())
                    .map(|s| s.trim().to_ascii_lowercase())
                    .as_deref()
                {
                    Some("llm") => "llm".to_string(),
                    _ => "rule".to_string(),
                };
                let prompt = o
                    .get("prompt")
                    .and_then(|x| x.as_str())
                    .map(|s| s.trim().to_string())
                    .unwrap_or_default();
                tpls.push(Template { id, name, format: fmt, engine, prompt });
            }
        }
        base.templates = tpls;
    }
    if let Some(m) = obj.get("max_chars").and_then(|v| {
        v.as_i64()
            .or_else(|| v.as_u64().map(|u| u as i64))
            .or_else(|| v.as_f64().map(|f| f as i64))
            .or_else(|| v.as_str().and_then(|s| s.trim().parse::<i64>().ok()))
    }) {
        base.max_chars = m.max(1) as usize;
    }
    if let Some(p) = obj.get("punctuation") {
        if let Some(b) = p.as_bool() {
            base.punctuation_enabled = b;
        } else if let Some(o) = p.as_object() {
            base.punctuation_enabled = true;
            if let Some(b) = o.get("add_final_period").and_then(|x| x.as_bool()) {
                base.add_final_period = b;
            }
            if let Some(b) = o.get("space_between_cjk_and_ascii").and_then(|x| x.as_bool()) {
                base.space_between_cjk_and_ascii = b;
            }
        }
    }
    if let Some(b) = obj.get("strip_emoji").and_then(|x| x.as_bool()) {
        base.strip_emoji = b;
    }
    if let Some(b) = obj.get("strip_other_scripts").and_then(|x| x.as_bool()) {
        base.strip_other_scripts = b;
    }
}

pub fn rules_from_json(data: &Value) -> EngineRules {
    let mut rules = EngineRules::default();
    apply_rules_json(&mut rules, data, false);
    rules
}

pub fn load_rules_doc(path: &Path, ensure: bool) -> Option<Value> {
    if ensure {
        ensure_rules_file(path);
    }
    let text = std::fs::read_to_string(path).ok()?;
    match parse_yaml_json(&text) {
        Some(v) if v.is_object() => Some(v),
        Some(_) => {
            log::warn!(target: "shunyu", "[rules] {} 顶层不是映射表，使用内置默认规则", path.display());
            None
        }
        None => {
            log::warn!(target: "shunyu", "[rules] 读取 {} 失败，使用内置默认规则", path.display());
            None
        }
    }
}

pub fn load_rules_file(path: &Path) -> EngineRules {
    let doc = load_rules_doc(path, true);
    match doc {
        Some(v) => rules_from_json(&v),
        None => EngineRules::default(),
    }
}

pub fn default_rules_path() -> std::path::PathBuf {
    rules_path()
}

fn write_atomic(path: &Path, text: &str) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let tmp = path.with_extension(format!(
        "{}.tmp",
        path.extension().and_then(|e| e.to_str()).unwrap_or("yaml")
    ));
    std::fs::write(&tmp, text).map_err(|e| e.to_string())?;
    std::fs::rename(&tmp, path).map_err(|e| e.to_string())
}

fn insert_after_pattern(text: &str, pattern: &str, insert: &str) -> Option<String> {
    let re = regex::Regex::new(pattern).ok()?;
    let mut out = String::with_capacity(text.len() + insert.len());
    let mut inserted = false;
    for line in text.split_inclusive('\n') {
        out.push_str(line);
        if !inserted {
            let trimmed = line.trim_end_matches(['\r', '\n']);
            if re.is_match(trimmed) {
                if !line.ends_with('\n') {
                    out.push('\n');
                }
                out.push_str(insert);
                inserted = true;
            }
        }
    }
    if inserted {
        Some(out)
    } else {
        None
    }
}

/// 给旧版 rules.yaml 补齐 M2 新项（templates 与“删除上一句”）。保留已有内容与注释，幂等。
pub fn upgrade_rules_file(path: &Path) -> bool {
    let Ok(text) = std::fs::read_to_string(path) else {
        return false;
    };
    let Some(doc) = parse_yaml_json(&text) else {
        return false;
    };
    let Some(obj) = doc.as_object() else {
        return false;
    };
    let mut new_text = text.clone();
    let mut changed = false;

    let commands = obj.get("commands");
    let need_delete = match commands {
        None => true,
        Some(Value::Object(m)) => !m.contains_key("删除上一句"),
        _ => false,
    };
    if need_delete {
        let insert = "  删除上一句: \"__delete_last_sentence__\"\n";
        if let Some(t) = insert_after_pattern(&new_text, r"^commands\s*:\s*(#.*)?$", insert) {
            new_text = t;
            changed = true;
        } else if commands.is_none() {
            new_text = format!(
                "{}\n\n# 语音口令（M2 新增“删除上一句”：丢弃刚说的最后一句）\ncommands:\n  换行: \"\\n\"\n  新段落: \"\\n\\n\"\n  删除上一句: \"__delete_last_sentence__\"\n",
                new_text.trim_end()
            );
            changed = true;
        }
    }
    if !obj.contains_key("templates") {
        new_text = format!("{}\n{}", new_text.trim_end(), TEMPLATES_YAML_BLOCK);
        changed = true;
    } else {
        // 0.9.0：旧默认三项（todo/email/quote，无 engine/prompt）追加在线长结构化模板 req/minutes
        let is_old_default = obj
            .get("templates")
            .and_then(|v| v.as_array())
            .map(|arr| {
                arr.len() == 3
                    && arr.iter().zip(["todo", "email", "quote"]).all(|(it, id)| {
                        it.get("id").and_then(|x| x.as_str()) == Some(id)
                            && it.get("name").and_then(|x| x.as_str()).map(|n| !n.trim().is_empty()).unwrap_or(false)
                            && it.get("format").and_then(|x| x.as_str()).map(|f| f.contains("{text}")).unwrap_or(false)
                            && it.get("engine").is_none()
                            && it.get("prompt").is_none()
                    })
            })
            .unwrap_or(false);
        if is_old_default {
            if let Some(candidate) = append_llm_templates(&new_text) {
                let ok = parse_yaml_json(&candidate)
                    .and_then(|doc| doc.get("templates").and_then(|v| v.as_array()).cloned())
                    .map(|arr| {
                        arr.len() == 5
                            && arr.iter().any(|x| x.get("id").and_then(|v| v.as_str()) == Some("req"))
                            && arr.iter().any(|x| x.get("id").and_then(|v| v.as_str()) == Some("minutes"))
                    })
                    .unwrap_or(false);
                if ok {
                    new_text = candidate;
                    changed = true;
                }
            }
        }
    }
    if !obj.contains_key("replacements") {
        new_text = format!(
            "{}\n\n# 自定义正则替换（可留空）：pattern 用 fancy-regex 语法，replacement 支持 $1 捕获组\nreplacements: []\n",
            new_text.trim_end()
        );
        changed = true;
    }
    // 0.7.0：旧默认 max_chars=500 提升为 3000（用户自定义的其他值保留）
    let old_max = obj.get("max_chars").and_then(|v| {
        v.as_i64()
            .or_else(|| v.as_u64().map(|u| u as i64))
            .or_else(|| v.as_f64().map(|f| f as i64))
            .or_else(|| v.as_str().and_then(|s| s.trim().parse::<i64>().ok()))
    });
    if old_max == Some(500) {
        if let Ok(re) = regex::Regex::new(r"(?m)^(\s*max_chars:\s*)500(\s*(?:#.*)?)$") {
            let replaced = re.replace(&new_text, "${1}3000${2}").to_string();
            if replaced != new_text {
                new_text = replaced;
                changed = true;
            }
        }
    }
    if !changed {
        return false;
    }
    let valid = parse_yaml_json(&new_text)
        .map(|v| v.is_object() && v.get("templates").is_some() && v.get("replacements").is_some())
        .unwrap_or(false);
    if !valid {
        return false;
    }
    if let Err(e) = write_atomic(path, &new_text) {
        log::warn!(target: "shunyu", "[rules] 写入升级后的规则文件失败: {e}");
        return false;
    }
    log::info!(target: "shunyu", "[rules] 已为旧规则文件补齐 M2 新项: {}", path.display());
    true
}

pub fn ensure_rules_file(path: &Path) {
    if !path.exists() {
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        if let Err(e) = std::fs::write(path, DEFAULT_RULES_YAML) {
            log::warn!(target: "shunyu", "[rules] 写入默认规则失败: {e}");
        }
    } else {
        upgrade_rules_file(path);
    }
}

pub fn read_dictionary(path: &Path) -> Vec<DictItem> {
    let Some(doc) = load_rules_doc(path, true) else {
        return Vec::new();
    };
    let Some(arr) = doc.get("dictionary").and_then(|v| v.as_array()) else {
        return Vec::new();
    };
    arr.iter()
        .filter_map(|it| {
            let o = it.as_object()?;
            let from = o.get("from")?.as_str()?.trim();
            if from.is_empty() {
                return None;
            }
            let to = o.get("to").and_then(|x| x.as_str()).unwrap_or("").to_string();
            Some(DictItem { from: from.to_string(), to })
        })
        .collect()
}

pub fn normalize_dictionary(items: &[DictItem]) -> Vec<DictItem> {
    let mut out = Vec::new();
    let mut seen = std::collections::HashSet::new();
    for it in items {
        let from = it.from.trim().to_string();
        let to = it.to.trim().to_string();
        if from.is_empty() || !seen.insert(from.clone()) {
            continue;
        }
        out.push(DictItem { from, to });
    }
    out
}

fn dictionary_block(items: &[DictItem]) -> String {
    if items.is_empty() {
        return "dictionary: []\n".to_string();
    }
    let mut out = String::from("dictionary:\n");
    for it in items {
        let from = serde_json::to_string(&it.from).unwrap_or_else(|_| "\"\"".to_string());
        let to = serde_json::to_string(&it.to).unwrap_or_else(|_| "\"\"".to_string());
        out.push_str(&format!("  - from: {from}\n    to: {to}\n"));
    }
    out
}

/// 把 dictionary 写回 rules.yaml（只替换顶层 dictionary 段，尽量保留其余注释与内容）。
pub fn update_dictionary(path: &Path, items: &[DictItem]) -> Result<Vec<DictItem>, String> {
    ensure_rules_file(path);
    let clean = normalize_dictionary(items);
    let text = std::fs::read_to_string(path).map_err(|e| e.to_string())?;
    let block = dictionary_block(&clean);
    let lines: Vec<&str> = text.split_inclusive('\n').collect();
    let dict_re = regex::Regex::new(r"^dictionary\s*:").map_err(|e| e.to_string())?;
    let candidate = if let Some(start) = lines.iter().position(|l| dict_re.is_match(l)) {
        let mut end = start + 1;
        while end < lines.len() && (lines[end].starts_with(' ') || lines[end].starts_with('\t')) {
            end += 1;
        }
        let mut c = String::new();
        for l in &lines[..start] {
            c.push_str(l);
        }
        c.push_str(&block);
        for l in &lines[end..] {
            c.push_str(l);
        }
        c
    } else {
        format!("{}\n\n{}", text.trim_end(), block)
    };

    let mut new_text: Option<String> = None;
    if let Some(doc) = parse_yaml_json(&candidate) {
        if let Some(got) = doc.get("dictionary").and_then(|v| v.as_array()) {
            let norm: Vec<DictItem> = got
                .iter()
                .filter_map(|it| {
                    let o = it.as_object()?;
                    let from = o.get("from")?.as_str()?;
                    if from.is_empty() {
                        return None;
                    }
                    Some(DictItem {
                        from: from.to_string(),
                        to: o.get("to").and_then(|x| x.as_str()).unwrap_or("").to_string(),
                    })
                })
                .collect();
            if norm == clean {
                new_text = Some(candidate);
            }
        }
    }
    let final_text = match new_text {
        Some(t) => t,
        None => {
            let mut doc = parse_yaml_json(&text).unwrap_or_else(|| json!({}));
            if !doc.is_object() {
                doc = json!({});
            }
            let arr: Vec<Value> = clean.iter().map(|d| json!({"from": d.from, "to": d.to})).collect();
            doc["dictionary"] = Value::Array(arr);
            let yaml = serde_yaml::to_string(&doc).map_err(|e| e.to_string())?;
            format!("# 瞬语 · 规则整理配置（由词典管理保存；完整字段见默认模板）\n{yaml}")
        }
    };
    write_atomic(path, &final_text)?;
    log::info!(target: "shunyu", "[rules] dictionary 已更新（{} 条）", clean.len());
    Ok(clean)
}
