//! 规则整理引擎（Rust 移植自 Python M2 版本，行为保持一致）。

use crate::rules::{EngineRules, DELETE_LAST_TOKEN};
use std::collections::{BTreeMap, HashMap};
use std::sync::{Arc, Mutex, OnceLock};

/// 正则编译缓存（规则/词典变化时模式集合很小；避免每条请求重复编译，规则整理保持毫秒级）。
fn compile_pattern(pattern: &str) -> Option<Arc<fancy_regex::Regex>> {
    static CACHE: OnceLock<Mutex<HashMap<String, Arc<fancy_regex::Regex>>>> = OnceLock::new();
    let cache = CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    if let Ok(map) = cache.lock() {
        if let Some(re) = map.get(pattern) {
            return Some(re.clone());
        }
    }
    let re = fancy_regex::Regex::new(pattern).ok()?;
    let arc = Arc::new(re);
    if let Ok(mut map) = cache.lock() {
        map.insert(pattern.to_string(), arc.clone());
    }
    Some(arc)
}

const WEAK_FILLERS: &[&str] = &["那个", "这个这个"];

const REDUP_WHITELIST: &[&str] = &[
    "看看", "试试", "想想", "说说", "聊聊", "等等", "找找", "问问", "听听", "写写", "谢谢", "哈哈",
    "哈哈哈", "呵呵", "嘻嘻", "拜拜", "宝宝", "星星", "常常", "刚刚", "渐渐", "偷偷", "悄悄", "默默",
    "妈妈", "爸爸", "哥哥", "姐姐", "弟弟", "妹妹", "爷爷", "奶奶", "外婆", "外公", "慢慢", "好好",
    "多多", "轻轻", "深深", "远远", "紧紧", "纷纷", "处处", "天天", "年年", "月月", "时时", "人人",
    "样样", "种种", "个个",
];

const DOUBLE_TOKENS: &[&str] = &[
    "我们", "你们", "他们", "这个", "那个", "然后", "因为", "所以", "但是", "可以", "我", "你", "他",
    "她", "它", "这", "那", "是", "就", "在", "有", "的", "了",
];

const TAG_PATTERN: &str = r"<\|[^|>]*\|>";
const EMOJI_PATTERN: &str = r"[\u{1F300}-\u{1FAFF}\u{02600}-\u{027BF}\u{1F000}-\u{1F2FF}\u{FE0F}\u{200D}]";
const OTHER_SCRIPTS_PATTERN: &str = r"[\u{0590}-\u{08FF}\u{0900}-\u{0DFF}\u{0E00}-\u{0EFF}\u{0F00}-\u{0FFF}\u{1000}-\u{109F}\u{1780}-\u{17FF}]";

#[derive(Clone, Debug)]
pub struct CleanResult {
    pub text: String,
    pub raw: String,
    pub changes: BTreeMap<String, i64>,
    pub template: String,
}

fn inc(changes: &mut BTreeMap<String, i64>, key: &str, n: i64) {
    if n > 0 {
        *changes.entry(key.to_string()).or_insert(0) += n;
    }
}

/// 用 fancy-regex 做一次全局替换，替换内容由闭包基于捕获组生成。
fn re_sub<F>(text: &str, pattern: &str, mut repl: F) -> (String, i64)
where
    F: FnMut(&fancy_regex::Captures<'_, str>) -> String,
{
    let Some(re) = compile_pattern(pattern) else {
        return (text.to_string(), 0);
    };
    let mut out = String::with_capacity(text.len() + 8);
    let mut last = 0usize;
    let mut count = 0i64;
    for res in re.captures_iter(text) {
        let Ok(caps) = res else { continue };
        let Some(m) = caps.get(0) else { continue };
        if m.start() < last {
            continue;
        }
        out.push_str(&text[last..m.start()]);
        let rep = repl(&caps);
        out.push_str(&rep);
        last = m.end();
        count += 1;
    }
    out.push_str(&text[last..]);
    (out, count)
}

fn re_remove(text: &str, pattern: &str) -> (String, i64) {
    re_sub(text, pattern, |_| String::new())
}

fn char_len(s: &str) -> usize {
    s.chars().count()
}

fn sort_words(words: &[String]) -> Vec<String> {
    let mut v = words.to_vec();
    v.sort_by(|a, b| char_len(b).cmp(&char_len(a)));
    v
}

fn apply_delete_last(original: &str, changes: &mut BTreeMap<String, i64>) -> String {
    let Some(pattern) = compile_pattern(
        r"(^|[。！？.!?，,、；;：:\n\s])[，,、；;：:\s]*删除上一句[，,、。！？.!?；;：:\s]*",
    ) else {
        return original.to_string();
    };
    let is_sentence_end = |c: char| "。！？!?…\n".contains(c);
    let is_soft = |c: char| " \t\r\n，,、；;：:".contains(c);
    let mut text = original.to_string();
    for _ in 0..10 {
        let Ok(Some(caps)) = pattern.captures(&text) else { break };
        let Some(m) = caps.get(0) else { break };
        let boundary = caps.get(1).map(|g| g.as_str().to_string()).unwrap_or_default();
        let mut before = text[..m.start()].to_string();
        if !boundary.is_empty() {
            let first = boundary.chars().next().unwrap_or(' ');
            if !" \t\r\n，,、；;：:".contains(first) {
                // 句末标点属于上一句，作为被删除句的一部分，不加回 before
            } else {
                before.push_str(&boundary);
            }
        }
        let tail_raw = text[m.end()..].to_string();

        let trimmed = before.trim_end_matches(is_soft).to_string();
        let mut keep = String::new();
        if !trimmed.is_empty() {
            let last = trimmed.chars().last().unwrap();
            if is_sentence_end(last) {
                let search = trimmed[..trimmed.len() - last.len_utf8()].trim_end_matches(is_soft);
                if let Some((idx, ch)) = search.char_indices().rev().find(|(_, c)| is_sentence_end(*c)) {
                    keep = search[..idx + ch.len_utf8()].trim_end().to_string();
                }
            } else if let Some((idx, ch)) = trimmed.char_indices().rev().find(|(_, c)| is_sentence_end(*c)) {
                keep = trimmed[..idx + ch.len_utf8()].trim_end().to_string();
            }
        }
        let tail = tail_raw.trim_start_matches(is_soft);
        if !keep.is_empty() && !tail.is_empty() {
            let keep_last = keep.chars().last().unwrap_or(' ');
            let tail_first = tail.chars().next().unwrap_or(' ');
            let sep = if " \t\r\n".contains(keep_last) || " \t\r\n。！？.!?，,、；;：:".contains(tail_first) {
                ""
            } else {
                " "
            };
            text = format!("{keep}{sep}{tail}");
        } else {
            text = format!("{keep}{tail}");
            text = text.trim_matches(is_soft).to_string();
        }
        let (t, _) = re_remove(&text, r"[，,、；;：:]+\s*(?=[。！？.!?])");
        text = t.trim().to_string();
        inc(changes, "commands", 1);
    }
    text.trim().to_string()
}

fn apply_template(text: &str, template: Option<&str>, rules: &EngineRules) -> (String, String) {
    let Some(tid) = template.filter(|s| !s.is_empty()) else {
        return (text.to_string(), String::new());
    };
    if text.is_empty() {
        return (text.to_string(), String::new());
    }
    for tpl in &rules.templates {
        if tpl.id == tid {
            if tpl.format.contains("{text}") {
                return (tpl.format.replace("{text}", text), tpl.id.clone());
            }
            break;
        }
    }
    (text.to_string(), String::new())
}

pub fn clean_text(raw: &str, mode: &str, rules: &EngineRules, template: Option<&str>) -> CleanResult {
    let original_raw = raw.to_string();
    let mut changes: BTreeMap<String, i64> = BTreeMap::new();

    // 步骤 0：基础清洗
    let mut text = raw.replace("\r\n", "\n").replace('\r', "\n");
    let (t, n) = re_remove(&text, TAG_PATTERN);
    text = t;
    inc(&mut changes, "strip_tags", n);
    if rules.strip_emoji {
        let (t, n) = re_remove(&text, EMOJI_PATTERN);
        text = t;
        inc(&mut changes, "strip_emoji", n);
    }
    if rules.strip_other_scripts {
        let (t, n) = re_remove(&text, OTHER_SCRIPTS_PATTERN);
        text = t;
        inc(&mut changes, "strip_other_scripts", n);
    }
    text = re_sub(&text, r"[ \t\u{3000}]+", |_| " ".to_string()).0;
    text = re_sub(&text, r" *\n *", |_| "\n".to_string()).0;
    text = text.trim().to_string();

    if mode == "raw" {
        let (out, used) = apply_template(&text, template, rules);
        return CleanResult { text: out, raw: original_raw, changes, template: used };
    }
    if text.is_empty() {
        return CleanResult { text: String::new(), raw: original_raw, changes, template: String::new() };
    }

    // 保护词占位
    let mut placeholders: Vec<(String, String)> = Vec::new();
    for (i, word) in rules.protect_words.iter().enumerate() {
        if word.is_empty() {
            continue;
        }
        let ph = format!("\u{E000}{i}\u{E001}");
        if text.contains(word.as_str()) {
            text = text.replace(word.as_str(), &ph);
            placeholders.push((ph, word.clone()));
        }
    }

    // 步骤 1：语音口令
    if rules.commands_enabled {
        let cmds = &rules.command_map;
        if cmds.iter().any(|(_, rep)| rep == DELETE_LAST_TOKEN) {
            text = apply_delete_last(&text, &mut changes);
        }
        for (cmd, rep) in cmds {
            if rep == DELETE_LAST_TOKEN || cmd.is_empty() {
                continue;
            }
            let pattern = if cmd == "换行" {
                r"(?<!不)换行(?!符|行)".to_string()
            } else {
                regex::escape(cmd)
            };
            let (t, n) = re_sub(&text, &pattern, |_| rep.clone());
            text = t;
            inc(&mut changes, "commands", n);
        }
        // 清理换行两侧的标点/空格
        let (t, _) = re_sub(&text, r"[，,、；;：:]?[ \t]*(\n+)[\n \t，,、；;：:]*", |caps| {
            caps.get(1).map(|g| g.as_str().to_string()).unwrap_or_default()
        });
        text = t;
        text = re_sub(&text, r"\n{3,}", |_| "\n\n".to_string()).0;
        text = text.trim_matches('\n').to_string();
    }

    // 步骤 2：填充词 / 口头禅
    if rules.fillers_enabled {
        if !rules.filler_words.is_empty() {
            let words = sort_words(&rules.filler_words);
            let alt = words.iter().map(|w| regex::escape(w)).collect::<Vec<_>>().join("|");
            let pat = format!(r"(^|[，,。.！!？?；;：:、\s])(?:(?:{alt})[，,、\s]*)+");
            let (t, n) = re_sub(&text, &pat, |caps| {
                caps.get(1).map(|g| g.as_str().to_string()).unwrap_or_default()
            });
            text = t;
            inc(&mut changes, "fillers", n);

            let weak = sort_words(&WEAK_FILLERS.iter().map(|s| s.to_string()).collect::<Vec<_>>());
            let weak_alt = weak.iter().map(|w| regex::escape(w)).collect::<Vec<_>>().join("|");
            let weak_pat = format!(r"(^|[，,。！？；：、\s])(?:{weak_alt})(?=[，,、；;：:\s])");
            let (t, n) = re_sub(&text, &weak_pat, |caps| {
                caps.get(1).map(|g| g.as_str().to_string()).unwrap_or_default()
            });
            text = t;
            inc(&mut changes, "fillers", n);
        }
        let (t, n) = re_remove(&text, r"(?:啊|哇|呀|啦|嘛|呃|嗯|哎|唉)(?=[，。！？,.!?；;：:]|$)");
        text = t;
        inc(&mut changes, "fillers", n);
        text = re_sub(&text, r"^[，,、；;：:\s]+", |_| String::new()).0;
    }

    // 步骤 3：重复词合并
    if rules.repeats {
        let (t, n) = re_sub(&text, r"([\u{4e00}-\u{9fff}]{1,3})\1{2,}", |caps| {
            let full = caps.get(0).map(|g| g.as_str()).unwrap_or("");
            if REDUP_WHITELIST.contains(&full) {
                full.to_string()
            } else {
                caps.get(1).map(|g| g.as_str().to_string()).unwrap_or_default()
            }
        });
        text = t;
        inc(&mut changes, "repeats", n);

        let tokens = sort_words(&DOUBLE_TOKENS.iter().map(|s| s.to_string()).collect::<Vec<_>>());
        let alt = tokens.iter().map(|w| regex::escape(w)).collect::<Vec<_>>().join("|");
        let pat = format!(r"({alt})\1+");
        let (t, n) = re_sub(&text, &pat, |caps| {
            let full = caps.get(0).map(|g| g.as_str()).unwrap_or("");
            if REDUP_WHITELIST.contains(&full) {
                full.to_string()
            } else {
                caps.get(1).map(|g| g.as_str().to_string()).unwrap_or_default()
            }
        });
        text = t;
        inc(&mut changes, "repeats", n);
    }

    // 步骤 4：词典纠错（精确替换，按 from 长度降序）
    if !rules.dictionary.is_empty() {
        let mut order: Vec<usize> = (0..rules.dictionary.len()).collect();
        order.sort_by(|&a, &b| char_len(&rules.dictionary[b].from).cmp(&char_len(&rules.dictionary[a].from)));
        let mut total = 0i64;
        for idx in order {
            let item = &rules.dictionary[idx];
            if item.from.is_empty() {
                continue;
            }
            let cnt = text.matches(item.from.as_str()).count() as i64;
            if cnt > 0 {
                text = text.replace(item.from.as_str(), item.to.as_str());
                total += cnt;
            }
        }
        inc(&mut changes, "dictionary", total);
    }

    // 还原保护词
    for (ph, word) in placeholders {
        text = text.replace(&ph, &word);
    }

    // 步骤 5：标点与空格规范
    if rules.punctuation_enabled {
        text = re_sub(&text, r"[ \t]+([，。！？；：、])", |caps| {
            caps.get(1).map(|g| g.as_str().to_string()).unwrap_or_default()
        })
        .0;
        text = re_sub(&text, r"([，。！？；：、])[ \t]+", |caps| {
            caps.get(1).map(|g| g.as_str().to_string()).unwrap_or_default()
        })
        .0;
        text = re_remove(&text, r"(?<=[\u{4e00}-\u{9fff}])[ \t]+(?=[\u{4e00}-\u{9fff}])").0;
        text = re_sub(&text, r"([，,、；;：:])\1+", |caps| {
            caps.get(1).map(|g| g.as_str().to_string()).unwrap_or_default()
        })
        .0;
        text = re_sub(&text, r"([。.！!？?])\1{2,}", |caps| {
            caps.get(1).map(|g| g.as_str().to_string()).unwrap_or_default()
        })
        .0;
        text = re_sub(&text, r"[ \t]+", |_| " ".to_string()).0;
        text = text.trim().to_string();
        if rules.space_between_cjk_and_ascii {
            text = re_sub(&text, r"(?<=[\u{4e00}-\u{9fff}])(?=[A-Za-z0-9])", |_| " ".to_string()).0;
            text = re_sub(&text, r"(?<=[A-Za-z0-9])(?=[\u{4e00}-\u{9fff}])", |_| " ".to_string()).0;
            text = re_sub(&text, r"[ \t]{2,}", |_| " ".to_string()).0;
            text = text.trim().to_string();
        }
        if rules.add_final_period && !text.is_empty() && !text.ends_with('\n') {
            let last = text.chars().last().unwrap();
            if last == '，' || last == ',' {
                let mut chars: Vec<char> = text.chars().collect();
                chars.pop();
                chars.push('。');
                text = chars.into_iter().collect();
            } else if !"。！？.!?…；;：:\"'”’）)】]".contains(last) {
                text.push('。');
            }
        }
    }

    // 步骤 6：长度保护 / 空保护
    let max_chars = rules.max_chars.max(1);
    if text.is_empty() && changes.get("commands").copied().unwrap_or(0) > 0 {
        return CleanResult { text: String::new(), raw: original_raw, changes, template: String::new() };
    }
    if text.is_empty() || char_len(&text) > max_chars {
        let fallback = re_sub(&original_raw, r"\s+", |_| " ".to_string()).0.trim().to_string();
        let truncated: String = fallback.chars().take(max_chars).collect();
        let (out, used) = apply_template(&truncated, template, rules);
        inc(&mut changes, "fallback", 1);
        return CleanResult { text: out, raw: original_raw, changes, template: used };
    }
    let (out, used) = apply_template(&text, template, rules);
    CleanResult { text: out, raw: original_raw, changes, template: used }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rules::{parse_yaml_json, rules_from_json, DEFAULT_RULES_YAML};

    fn default_engine() -> EngineRules {
        rules_from_json(&parse_yaml_json(DEFAULT_RULES_YAML).unwrap())
    }

    fn clean(raw: &str, mode: &str) -> String {
        clean_text(raw, mode, &EngineRules::default(), None).text
    }

    #[test]
    fn basic_fillers_and_repeats() {
        let r = clean_text("嗯，我我我觉得这个方案可以，然后明天再确认一下。", "light", &EngineRules::default(), None);
        assert_eq!(r.text, "我觉得这个方案可以，明天再确认一下。");
        assert!(r.changes.get("fillers").copied().unwrap_or(0) >= 1);
        assert!(r.changes.get("repeats").copied().unwrap_or(0) >= 1);
    }

    #[test]
    fn reduplication_whitelist() {
        assert_eq!(clean("这个这个方案我们可以试试，我我我先看看。", "light"), "这个方案我们可以试试，我先看看。");
    }

    #[test]
    fn protect_weak_filler_word() {
        assert_eq!(clean("那个东西呢？", "light"), "那个东西呢？");
    }

    #[test]
    fn commands() {
        assert_eq!(clean("第一行，换行，第二行，新段落，第三段。", "light"), "第一行\n第二行\n\n第三段。");
    }

    #[test]
    fn trailing_particle() {
        assert_eq!(clean("你好啊。", "light"), "你好。");
        assert_eq!(clean("你好哇。", "light"), "你好。");
    }

    #[test]
    fn raw_mode_keeps_fillers() {
        assert_eq!(clean("嗯，我我我觉得可以。", "raw"), "嗯，我我我觉得可以。");
    }

    #[test]
    fn empty_and_noise() {
        assert_eq!(clean("", "light"), "");
        assert_eq!(clean("   ", "light"), "");
    }

    #[test]
    fn special_tokens_and_emoji() {
        let r = clean_text("<|zh|><|NEUTRAL|>你好😀", "light", &EngineRules::default(), None);
        assert_eq!(r.text, "你好。");
        assert_eq!(r.changes.get("strip_tags").copied().unwrap_or(0), 2);
        assert!(r.changes.get("strip_emoji").copied().unwrap_or(0) >= 1);
    }

    #[test]
    fn protect_words() {
        let mut rules = EngineRules::default();
        rules.protect_words = vec!["那个东西".into()];
        let r = clean_text("那个东西呢？", "light", &rules, None);
        assert!(r.text.contains("那个东西"));
    }

    #[test]
    fn dictionary() {
        let mut rules = EngineRules::default();
        rules.dictionary = vec![crate::rules::DictItem { from: "讯飞".into(), to: "微信".into() }];
        let r = clean_text("请用讯飞输入法。", "light", &rules, None);
        assert_eq!(r.text, "请用微信输入法。");
    }

    #[test]
    fn add_final_period() {
        assert_eq!(clean("明天见", "light"), "明天见。");
        assert_eq!(clean("明天见，", "light"), "明天见。");
    }

    #[test]
    fn mixed_english() {
        let r = clean_text("帮我打开 ChatGPT 然后搜索最新的 React 文档。", "light", &EngineRules::default(), None);
        assert_eq!(r.text, "帮我打开 ChatGPT 搜索最新的 React 文档。");
    }

    #[test]
    fn m2_default_rules_templates_and_delete() {
        let eng = default_engine();
        assert_eq!(eng.templates.iter().map(|t| t.id.as_str()).collect::<Vec<_>>(), vec!["todo", "email", "quote"]);
        let cmds: Vec<(&str, &str)> = eng.command_map.iter().map(|(k, v)| (k.as_str(), v.as_str())).collect();
        assert!(cmds.contains(&("删除上一句", DELETE_LAST_TOKEN)));
        assert!(cmds.contains(&("换行", "\n")));
        assert!(eng.strip_other_scripts);
    }

    #[test]
    fn invalid_templates_ignored() {
        let data = serde_json::json!({
            "templates": [
                {"id": "a", "name": "A", "format": "x {text}"},
                {"id": "", "name": "bad", "format": "{text}"},
                {"id": "b", "name": "无占位", "format": "无"},
                {"id": "a", "name": "重复", "format": "{text}"},
                {"id": "c", "format": "{text}"},
                "bad"
            ]
        });
        let eng = rules_from_json(&data);
        let ids: Vec<(&str, &str)> = eng.templates.iter().map(|t| (t.id.as_str(), t.name.as_str())).collect();
        assert_eq!(ids, vec![("a", "A"), ("c", "c")]);
    }

    #[test]
    fn delete_last_sentence() {
        let eng = default_engine();
        let l = |s: &str| clean_text(s, "light", &eng, None).text;
        assert_eq!(l("第一句。第二句。删除上一句"), "第一句。");
        assert_eq!(l("今天天气不错。删除上一句"), "");
        assert_eq!(l("请帮我删除上一句。"), "请帮我删除上一句。");
        assert_eq!(l("第一句。第二句。第三句。删除上一句删除上一句"), "第一句。");
        assert_eq!(clean_text("第一句。删除上一句", "raw", &eng, None).text, "第一句。删除上一句");
        let r = clean_text("删除上一句", "light", &eng, None);
        assert_eq!(r.text, "");
        assert_eq!(r.changes.get("commands").copied().unwrap_or(0), 1);
    }

    #[test]
    fn templates_application() {
        let eng = default_engine();
        let r = clean_text("明天开会", "light", &eng, Some("todo"));
        assert_eq!(r.text, "- [ ] 明天开会。");
        assert_eq!(r.template, "todo");
        let r = clean_text("明天开会", "light", &eng, Some("email"));
        assert_eq!(r.text, "主题：明天开会。");
        let r = clean_text("明天开会。", "raw", &eng, Some("quote"));
        assert_eq!(r.text, "> 明天开会。");
        assert_eq!(r.template, "quote");
        let r = clean_text("明天开会", "light", &eng, Some("nope"));
        assert_eq!(r.text, "明天开会。");
        assert_eq!(r.template, "");
    }

    #[test]
    fn strip_other_scripts() {
        let eng = default_engine();
        let r = clean_text("hello ඡඩ world", "light", &eng, None);
        assert_eq!(r.text, "hello world。");
        assert!(r.changes.get("strip_other_scripts").copied().unwrap_or(0) >= 2);
        let mut off = eng.clone();
        off.strip_other_scripts = false;
        let r2 = clean_text("hello ඡඩ", "light", &off, None);
        assert!(r2.text.contains("ඡඩ"));
        let r3 = clean_text("你好，world！（测试）", "light", &eng, None);
        assert!(r3.text.contains("你好") && r3.text.contains("world"));
    }

    #[test]
    fn cjk_ascii_spacing() {
        let r = clean_text("帮我打开checkGPT搜索最新的react文档", "light", &EngineRules::default(), None);
        assert_eq!(r.text, "帮我打开 checkGPT 搜索最新的 react 文档。");
        let mut off = EngineRules::default();
        off.space_between_cjk_and_ascii = false;
        assert_eq!(clean_text("帮我打开checkGPT", "light", &off, None).text, "帮我打开checkGPT。");
        assert_eq!(clean_text("打开checkGPT", "raw", &EngineRules::default(), None).text, "打开checkGPT");
    }
}
