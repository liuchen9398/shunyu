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

const WEAK_FILLERS: &[&str] = &["那个", "这个这个", "这个", "就是说", "就是", "对吧", "是吧", "怎么讲呢"];

const REDUP_WHITELIST: &[&str] = &[
    "看看", "试试", "想想", "说说", "聊聊", "等等", "找找", "问问", "听听", "写写", "谢谢", "哈哈",
    "哈哈哈", "呵呵", "嘻嘻", "拜拜", "宝宝", "星星", "常常", "刚刚", "渐渐", "偷偷", "悄悄", "默默",
    "妈妈", "爸爸", "哥哥", "姐姐", "弟弟", "妹妹", "爷爷", "奶奶", "外婆", "外公", "慢慢", "好好",
    "多多", "轻轻", "深深", "远远", "紧紧", "纷纷", "处处", "天天", "年年", "月月", "时时", "人人",
    "样样", "种种", "个个",
];

const DOUBLE_TOKENS: &[&str] = &[
    "我们", "你们", "他们", "她们", "它们", "这个", "那个", "然后", "因为", "所以", "但是", "不过",
    "其实", "如果", "就是", "可以", "应该", "可能", "知道", "觉得", "时候", "现在", "怎么", "什么",
    "我", "你", "他", "她", "它", "这", "那", "是", "就", "在", "有", "的", "了", "和", "跟", "把",
    "被", "给", "也", "都", "还", "又", "很", "太", "不", "没", "会", "能", "要",
];

const TAG_PATTERN: &str = r"<\|[^|>]*\|>";
const EMOJI_PATTERN: &str = r"[\u{1F300}-\u{1FAFF}\u{02600}-\u{027BF}\u{1F000}-\u{1F2FF}\u{FE0F}\u{200D}]";
const OTHER_SCRIPTS_PATTERN: &str = r"[\u{0590}-\u{08FF}\u{0900}-\u{0DFF}\u{0E00}-\u{0EFF}\u{0F00}-\u{0FFF}\u{1000}-\u{109F}\u{1780}-\u{17FF}]";

#[derive(Clone, Debug)]
pub struct CleanResult {
    /// 套用场景模板 format 之后的最终文本。
    pub text: String,
    /// 套用模板之前的第一层整理结果（第二层本地模型润色的输入）。
    pub base: String,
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

/// 改口识别：“X，不对，我是说 Y” → 保留后半句 Y。
fn apply_corrections(text: &str, changes: &mut BTreeMap<String, i64>) -> String {
    let pat = r"(?m)^[^\n]*?(?:不对|不是|哦不|不不+)[，,、\s]*(?:我是说|我的意思是|我意思是|应该是|应该说|重新说|重说|改一下)[，,、：:\s]*";
    let (t, n) = re_sub(text, pat, |_| String::new());
    inc(changes, "corrections", n);
    t
}

/// 自定义正则替换（rules.replacements）；在保护词占位期间执行，不误改保护词。
fn apply_replacements(text: &str, rules: &EngineRules, changes: &mut BTreeMap<String, i64>) -> String {
    if rules.replacements.is_empty() {
        return text.to_string();
    }
    let mut out = text.to_string();
    let mut count = 0i64;
    for item in &rules.replacements {
        let Some(re) = compile_pattern(&item.pattern) else { continue };
        if !re.is_match(&out).unwrap_or(false) {
            continue;
        }
        let next = re.replace_all(&out, item.replacement.as_str()).to_string();
        if next != out {
            count += 1;
            out = next;
        }
    }
    inc(changes, "replacements", count);
    out
}

fn cn_digit_value(c: char) -> Option<u32> {
    match c {
        '零' | '〇' => Some(0),
        '一' => Some(1),
        '二' | '两' => Some(2),
        '三' => Some(3),
        '四' => Some(4),
        '五' => Some(5),
        '六' => Some(6),
        '七' => Some(7),
        '八' => Some(8),
        '九' => Some(9),
        _ => None,
    }
}

fn parse_cn_int(s: &str) -> Option<u64> {
    if s.is_empty() {
        return None;
    }
    let mut total: u64 = 0;
    let mut section: u64 = 0;
    let mut num: u64 = 0;
    let mut seen = false;
    for c in s.chars() {
        if let Some(d) = cn_digit_value(c) {
            num = d as u64;
            seen = true;
        } else {
            let unit: u64 = match c {
                '十' => 10,
                '百' => 100,
                '千' => 1000,
                '万' => 10_000,
                _ => return None,
            };
            seen = true;
            if num == 0 {
                num = 1;
            }
            if unit == 10_000 {
                section = (section + num) * unit;
                total += section;
                section = 0;
            } else {
                section += num * unit;
            }
            num = 0;
        }
    }
    if !seen {
        return None;
    }
    Some(total + section + num)
}

fn parse_cn_number(s: &str) -> Option<String> {
    let s = s.trim();
    if s.is_empty() {
        return None;
    }
    let (int_part, frac_part) = match s.split_once('点') {
        Some((a, b)) => (a, Some(b)),
        None => (s, None),
    };
    let int_val = if int_part.is_empty() { 0 } else { parse_cn_int(int_part)? };
    let mut out = int_val.to_string();
    if let Some(frac) = frac_part {
        if frac.is_empty() {
            return None;
        }
        let mut digits = String::new();
        for c in frac.chars() {
            digits.push(char::from_digit(cn_digit_value(c)?, 10)?);
        }
        out.push('.');
        out.push_str(&digits);
    }
    Some(out)
}

/// 数字/单位补漏：中文“百分之五十” → “50%”、“百分之三点五” → “3.5%”。
fn apply_itn(text: &str, changes: &mut BTreeMap<String, i64>) -> String {
    let (t, n) = re_sub(text, r"百分之([零〇一二两三四五六七八九十百千万点]+)", |caps| {
        let raw = caps.get(1).map(|g| g.as_str()).unwrap_or("");
        match parse_cn_number(raw) {
            Some(num) => format!("{num}%"),
            None => caps.get(0).map(|g| g.as_str().to_string()).unwrap_or_default(),
        }
    });
    inc(changes, "itn", n);
    t
}

/// 规范清洗：全角字母数字转半角、中文语境半角标点转全角、省略号统一、连续相同句折叠、行首多余标点清理。
fn normalize_punctuation(text: &str, changes: &mut BTreeMap<String, i64>) -> String {
    let mut t = text.to_string();

    // 全角字母数字 → 半角
    let (nt, n) = re_sub(&t, r"[Ａ-Ｚａ-ｚ０-９]", |caps| {
        let s = caps.get(0).map(|g| g.as_str()).unwrap_or("");
        let mut out = String::new();
        for ch in s.chars() {
            let code = ch as u32;
            if (0xFF01..=0xFF5E).contains(&code) {
                if let Some(h) = char::from_u32(code - 0xFEE0) {
                    out.push(h);
                    continue;
                }
            }
            out.push(ch);
        }
        out
    });
    t = nt;
    inc(changes, "punct_norm", n);

    // 省略号统一为「……」
    let (nt, n) = re_sub(&t, r"…+|⋯+|。{3,}", |_| "……".to_string());
    t = nt;
    inc(changes, "punct_norm", n);
    let src = t.clone();
    let (nt, n) = re_sub(&t, r"\.{3,}", |caps| {
        let m = caps.get(0).unwrap();
        let is_cjk_char = |c: char| ('\u{4e00}'..='\u{9fff}').contains(&c) || "，。！？；：、（）“”《》".contains(c);
        let before = src[..m.start()].chars().last();
        let after = src[m.end()..].chars().next();
        if m.start() == 0
            || m.end() == src.len()
            || before.map(is_cjk_char).unwrap_or(false)
            || after.map(is_cjk_char).unwrap_or(false)
        {
            "……".to_string()
        } else {
            m.as_str().to_string()
        }
    });
    t = nt;
    inc(changes, "punct_norm", n);

    // 中文语境半角标点 → 全角（连续重复折叠为一个）
    for (pat, rep) in [
        (r"(?<=[\u{4e00}-\u{9fff}])[,]+|[,]+(?=[\u{4e00}-\u{9fff}])", "，"),
        (r"(?<=[\u{4e00}-\u{9fff}])[?]+|[?]+(?=[\u{4e00}-\u{9fff}])", "？"),
        (r"(?<=[\u{4e00}-\u{9fff}])[!]+|[!]+(?=[\u{4e00}-\u{9fff}])", "！"),
        (r"(?<=[\u{4e00}-\u{9fff}]):(?=[\u{4e00}-\u{9fff}])", "："),
        (r"(?<=[\u{4e00}-\u{9fff}]);(?=[\u{4e00}-\u{9fff}])", "；"),
        (
            r"(?<=[\u{4e00}-\u{9fff}])\.(?![A-Za-z0-9.])|(?<![A-Za-z0-9.])\.(?=[\u{4e00}-\u{9fff}])",
            "。",
        ),
    ] {
        let (nt, n) = re_sub(&t, pat, |_| rep.to_string());
        t = nt;
        inc(changes, "punct_norm", n);
    }
    for (pat, rep) in [
        (r"(?<=[\u{4e00}-\u{9fff}]),|,(?=[\u{4e00}-\u{9fff}])", "，"),
        (r"(?<=[\u{4e00}-\u{9fff}])\?|\?(?=[\u{4e00}-\u{9fff}])", "？"),
        (r"(?<=[\u{4e00}-\u{9fff}])!|!(?=[\u{4e00}-\u{9fff}])", "！"),
    ] {
        let (nt, n) = re_sub(&t, pat, |_| rep.to_string());
        t = nt;
        inc(changes, "punct_norm", n);
    }

    // 连续完全相同句折叠（“好的。好的。” → “好的。”）
    let (nt, n) = re_sub(&t, r"([^。！？!?\n]{2,40}[。！？!?])(?:\s*\1)+", |caps| {
        caps.get(1).map(|g| g.as_str().to_string()).unwrap_or_default()
    });
    t = nt;
    inc(changes, "dedupe_sentence", n);

    // 行首多余标点
    let (nt, n) = re_sub(&t, r"(?m)^[ \t，,、；;：:。.！!？?]+", |_| String::new());
    t = nt;
    inc(changes, "punct_norm", n);
    t
}

fn cn_ordinal_number(word: &str) -> u32 {
    match word.chars().last().unwrap_or(' ') {
        '一' => 1,
        '二' => 2,
        '三' => 3,
        '四' => 4,
        '五' => 5,
        '六' => 6,
        '七' => 7,
        '八' => 8,
        '九' => 9,
        '十' => 10,
        _ => 1,
    }
}

/// 把序号标记替换为 `1. ` 等分行编号：保留句末标点并换行，丢弃逗号/顿号等分隔。
fn rewrite_numbered(text: &str, matches: &[(usize, usize, String, u32)]) -> String {
    let mut out = String::with_capacity(text.len() + 16);
    let mut last = 0usize;
    for (ms, me, boundary, n) in matches {
        if *ms < last {
            continue;
        }
        out.push_str(&text[last..*ms]);
        if boundary.is_empty() {
            // 行首
        } else if boundary == "\n" {
            out.push('\n');
        } else if boundary.chars().all(|c| c == ' ' || c == '\t') {
            if !out.is_empty() && !out.ends_with('\n') {
                out.push('\n');
            }
        } else if "，,；;".contains(boundary.as_str()) {
            out.push('\n');
        } else {
            out.push_str(boundary);
            out.push('\n');
        }
        out.push_str(&format!("{n}. "));
        last = *me;
    }
    out.push_str(&text[last..]);
    out
}

/// “第一/第二/第三…” → 分行编号（至少出现两个标记才生效）。
fn structure_cn_ordinals(text: &str) -> Option<String> {
    const PAT: &str = r"(?m)(^|[，,。；;！!？?\n])[ \t]*(第[一二三四五六七八九十])[，,、：: \t]+";
    let re = compile_pattern(PAT)?;
    let mut matches: Vec<(usize, usize, String, u32)> = Vec::new();
    for res in re.captures_iter(text) {
        let Ok(caps) = res else { continue };
        let Some(m) = caps.get(0) else { continue };
        let boundary = caps.get(1).map(|g| g.as_str().to_string()).unwrap_or_default();
        let word = caps.get(2).map(|g| g.as_str()).unwrap_or("");
        let n = cn_ordinal_number(word);
        matches.push((m.start(), m.end(), boundary, n));
    }
    if matches.len() < 2 {
        return None;
    }
    Some(rewrite_numbered(text, &matches))
}

/// “首先/其次/最后…” → 按出现顺序分行编号（至少出现两个标记才生效）。
fn structure_sequence_words(text: &str) -> Option<String> {
    const PAT: &str = r"(?m)(^|[，,。；;！!？?\n])[ \t]*(首先|其次|再次|最后)[，,、：: \t]+";
    let re = compile_pattern(PAT)?;
    let mut matches: Vec<(usize, usize, String, u32)> = Vec::new();
    for res in re.captures_iter(text) {
        let Ok(caps) = res else { continue };
        let Some(m) = caps.get(0) else { continue };
        let boundary = caps.get(1).map(|g| g.as_str().to_string()).unwrap_or_default();
        let n = matches.len() as u32 + 1;
        matches.push((m.start(), m.end(), boundary, n));
    }
    if matches.len() < 2 {
        return None;
    }
    Some(rewrite_numbered(text, &matches))
}

/// 阿拉伯序号 “1. / 1、/ 2.” → 分行编号（从 1 开始连续至少两项才生效）。
fn structure_arabic(text: &str) -> Option<String> {
    const PAT: &str = r"(?m)(^|[，,。；;！!？?\n \t])(\d{1,2})[.、．](?![0-9])[ \t]*";
    let re = compile_pattern(PAT)?;
    let mut candidates: Vec<(usize, usize, String, u32)> = Vec::new();
    for res in re.captures_iter(text) {
        let Ok(caps) = res else { continue };
        let Some(m) = caps.get(0) else { continue };
        let boundary = caps.get(1).map(|g| g.as_str().to_string()).unwrap_or_default();
        let num: u32 = caps.get(2).and_then(|g| g.as_str().parse().ok()).unwrap_or(0);
        if num == 0 {
            continue;
        }
        if boundary == " " || boundary == "\t" {
            // 排除“第 1. 条”“v1. 2.”之类
            if let Some(prev) = text[..m.start()].trim_end().chars().last() {
                if prev == '第' || prev.is_ascii_alphabetic() {
                    continue;
                }
            }
        }
        candidates.push((m.start(), m.end(), boundary, num));
    }
    let mut accepted: Vec<(usize, usize, String, u32)> = Vec::new();
    let mut expect: u32 = 1;
    for c in candidates {
        if c.3 == expect {
            accepted.push(c);
            expect += 1;
        }
    }
    if accepted.len() < 2 {
        return None;
    }
    Some(rewrite_numbered(text, &accepted))
}

fn is_numbered_line(line: &str) -> bool {
    let rest = line.trim_start();
    let digits: String = rest.chars().take_while(|c| c.is_ascii_digit()).collect();
    if digits.is_empty() || digits.len() > 2 {
        return false;
    }
    rest[digits.len()..].starts_with(". ")
}

/// 编号列表每行补句末标点（已有句末标点不动，停顿标点改为句号，无标点补「。」）。
fn add_list_periods(text: &str) -> String {
    let mut out: Vec<String> = Vec::new();
    for line in text.split('\n') {
        let trimmed = line.trim_end();
        if is_numbered_line(trimmed) {
            let last = trimmed.chars().last().unwrap_or(' ');
            if "。！？.!?…".contains(last) {
                out.push(trimmed.to_string());
            } else if "，,；;：:".contains(last) {
                let mut chars: Vec<char> = trimmed.chars().collect();
                chars.pop();
                chars.push('。');
                out.push(chars.into_iter().collect());
            } else {
                out.push(format!("{trimmed}。"));
            }
        } else {
            out.push(line.to_string());
        }
    }
    out.join("\n")
}

/// 轻结构化：口述序数、首先/其次/最后、数字序号 → 分行编号成稿。
fn apply_structure(text: &str, rules: &EngineRules, changes: &mut BTreeMap<String, i64>) -> String {
    if !rules.structured_enabled || text.is_empty() {
        return text.to_string();
    }
    let mut cur = text.to_string();
    let mut total = 0i64;
    if let Some(next) = structure_cn_ordinals(&cur) {
        cur = next;
        total += 1;
    }
    if total == 0 {
        if let Some(next) = structure_sequence_words(&cur) {
            cur = next;
            total += 1;
        }
    }
    if total == 0 {
        if let Some(next) = structure_arabic(&cur) {
            cur = next;
            total += 1;
        }
    }
    if total == 0 {
        return text.to_string();
    }
    inc(changes, "structure", total);
    add_list_periods(&cur)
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
        let base = text.clone();
        let (out, used) = apply_template(&text, template, rules);
        return CleanResult { text: out, base, raw: original_raw, changes, template: used };
    }
    if text.is_empty() {
        return CleanResult {
            text: String::new(),
            base: String::new(),
            raw: original_raw,
            changes,
            template: String::new(),
        };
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

    // 步骤 1.5：改口识别（“不对，我是说…” 保留后半句）
    text = apply_corrections(&text, &mut changes);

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
            // 弱填充词仅在后面跟分隔符/句末标点/空白/行尾时删除；同时吃掉后面的停顿分隔符，避免留下双逗号
            let weak_pat = format!(
                r"(^|[，,。！？；：、\s])(?:{weak_alt})(?=[，,、；;：:。！？.!?\s]|$)[，,、；;：:\s]*"
            );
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

    // 步骤 4.5：自定义正则替换（保护词已占位）
    text = apply_replacements(&text, rules, &mut changes);

    // 步骤 4.6：数字/单位补漏（“百分之五十” → “50%”）
    text = apply_itn(&text, &mut changes);

    // 还原保护词
    for (ph, word) in placeholders {
        text = text.replace(&ph, &word);
    }

    // 步骤 5：标点与空格规范
    if rules.punctuation_enabled {
        text = normalize_punctuation(&text, &mut changes);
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
        // 停顿标点后紧跟句末标点：“你好，。” → “你好。”
        let (t, n) = re_remove(&text, r"[，,、；;：:]+\s*(?=[。！？.!?])");
        text = t;
        inc(&mut changes, "punct_norm", n);
        // 连续相同句末/问叹标点折叠为一个（“。。” → “。”、“???” → “?”）
        text = re_sub(&text, r"([。.！!？?])\1+", |caps| {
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

    // 步骤 5.5：轻结构化（第一/第二、首先/其次/最后、1. 2. 3. → 分行编号）
    text = apply_structure(&text, rules, &mut changes);

    // 步骤 6：长度保护 / 空保护
    let max_chars = rules.max_chars.max(1);
    if text.is_empty() && changes.get("commands").copied().unwrap_or(0) > 0 {
        return CleanResult {
            text: String::new(),
            base: String::new(),
            raw: original_raw,
            changes,
            template: String::new(),
        };
    }
    if text.is_empty() || char_len(&text) > max_chars {
        // 超长回退原文（压缩空白但不截断，避免长语音丢字）
        let fallback = re_sub(&original_raw, r"\s+", |_| " ".to_string()).0.trim().to_string();
        let (out, used) = apply_template(&fallback, template, rules);
        inc(&mut changes, "fallback", 1);
        return CleanResult { text: out, base: fallback, raw: original_raw, changes, template: used };
    }
    let base = text;
    let (out, used) = apply_template(&base, template, rules);
    CleanResult { text: out, base, raw: original_raw, changes, template: used }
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
        assert_eq!(
            eng.templates.iter().map(|t| t.id.as_str()).collect::<Vec<_>>(),
            vec!["todo", "email", "quote", "req", "minutes"]
        );
        assert_eq!(eng.templates[0].engine, "rule");
        let req = eng.templates.iter().find(|t| t.id == "req").unwrap();
        assert_eq!(req.engine, "llm");
        assert!(req.prompt.contains("验收标准"));
        let minutes = eng.templates.iter().find(|t| t.id == "minutes").unwrap();
        assert_eq!(minutes.engine, "llm");
        assert!(minutes.prompt.contains("待办"));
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
        assert_eq!(r.base, "明天开会。");
        assert_eq!(r.template, "todo");
        let r = clean_text("明天开会", "light", &eng, Some("email"));
        assert_eq!(r.text, "主题：明天开会。");
        assert_eq!(r.base, "明天开会。");
        let r = clean_text("明天开会。", "raw", &eng, Some("quote"));
        assert_eq!(r.text, "> 明天开会。");
        assert_eq!(r.base, "明天开会。");
        assert_eq!(r.template, "quote");
        let r = clean_text("明天开会", "light", &eng, Some("nope"));
        assert_eq!(r.text, "明天开会。");
        assert_eq!(r.template, "");
    }

    #[test]
    fn template_engine_and_prompt_parse() {
        let data = serde_json::json!({
            "templates": [
                {"id": "mail", "name": "邮件", "format": "{text}", "engine": "llm", "prompt": "整理成邮件"},
                {"id": "todo", "format": "- [ ] {text}", "engine": "RULE"},
                {"id": "raw", "format": "{text}", "engine": "unknown"}
            ]
        });
        let eng = rules_from_json(&data);
        assert_eq!(eng.templates[0].engine, "llm");
        assert_eq!(eng.templates[0].prompt, "整理成邮件");
        assert_eq!(eng.templates[1].engine, "rule");
        assert_eq!(eng.templates[2].engine, "rule");
        assert_eq!(eng.templates[2].prompt, "");
        let r = clean_text("明天开会", "light", &eng, Some("mail"));
        assert_eq!(r.text, "明天开会。");
        assert_eq!(r.base, "明天开会。");
        let r = clean_text("明天开会", "light", &eng, Some("todo"));
        assert_eq!(r.text, "- [ ] 明天开会。");
        assert_eq!(r.base, "明天开会。");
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

    #[test]
    fn punctuation_normalization() {
        assert_eq!(clean("你好,世界", "light"), "你好，世界。");
        assert_eq!(clean("今天天气不错,我们去公园吧?好不好!", "light"), "今天天气不错，我们去公园吧？好不好！");
        assert_eq!(clean("真的吗???", "light"), "真的吗？");
        assert_eq!(clean("好的!!!", "light"), "好的！");
        assert_eq!(clean("等等...", "light"), "等等……");
        assert_eq!(clean("我想想。。。", "light"), "我想想……");
        assert_eq!(clean("ＡＢＣ１２３测试", "light"), "ABC123 测试。");
        assert_eq!(clean("升级到v1.2.3版本", "light"), "升级到 v1.2.3 版本。");
        assert_eq!(clean("打开文件.txt看看", "light"), "打开文件.txt 看看。");
        assert_eq!(clean("10:30开会", "light"), "10:30 开会。");
        assert_eq!(clean("Hello, world! How are you?", "light"), "Hello, world! How are you?");
        assert_eq!(clean("今天天气不错。今天天气不错。我们走吧。", "light"), "今天天气不错。我们走吧。");
        assert_eq!(clean("明天见，,。", "light"), "明天见。");
        assert_eq!(clean("你好，。世界", "light"), "你好。世界。");
        assert_eq!(clean("好的。。", "light"), "好的。");
    }

    #[test]
    fn corrections_keep_second_half() {
        assert_eq!(clean("明天下午三点开会，不对，我是说下午四点开会。", "light"), "下午四点开会。");
        assert_eq!(clean("买三斤苹果，不是，我的意思是买五斤苹果。", "light"), "买五斤苹果。");
        assert_eq!(clean("这个方案不行，哦不，我是说需要再改一下。", "light"), "需要再改一下。");
        assert_eq!(clean("我觉得这个不行，不是，我的意思是应该再想想。", "light"), "应该再想想。");
        // 没有改口标记时不误伤
        assert_eq!(clean("第一句不是重点，我是说第二句才是重点。", "light"), "第一句不是重点，我是说第二句才是重点。");
        assert_eq!(clean("他说的不是重点，不用管。", "light"), "他说的不是重点，不用管。");
    }

    #[test]
    fn itn_percent() {
        assert_eq!(clean("百分之五十", "light"), "50%。");
        assert_eq!(clean("百分之三点五", "light"), "3.5%。");
        assert_eq!(clean("百分之一百二十", "light"), "120%。");
        assert_eq!(clean("百分之百", "light"), "100%。");
        assert_eq!(clean("百分之零点五", "light"), "0.5%。");
        assert_eq!(clean("百分之一", "light"), "1%。");
        assert_eq!(clean("利率是百分之二十五左右", "light"), "利率是 25%左右。");
        assert_eq!(clean("占比 30% 左右", "light"), "占比 30% 左右。");
        assert_eq!(clean("版本 1.2.3 发布了。", "light"), "版本 1.2.3 发布了。");
    }

    #[test]
    fn structure_numbered_lists() {
        assert_eq!(
            clean("第一，买牛奶，第二，交水费，第三，写报告。", "light"),
            "1. 买牛奶。\n2. 交水费。\n3. 写报告。"
        );
        assert_eq!(
            clean("首先，打开电脑，其次，连接手机，最后，开始说话。", "light"),
            "1. 打开电脑。\n2. 连接手机。\n3. 开始说话。"
        );
        assert_eq!(
            clean("1. 买牛奶 2. 交水费 3. 写报告。", "light"),
            "1. 买牛奶。\n2. 交水费。\n3. 写报告。"
        );
        assert_eq!(clean("1、第一项，2、第二项", "light"), "1. 第一项。\n2. 第二项。");
        // 单个标记不转、序数词/版本号不误伤
        assert_eq!(clean("第一，我们要先确认需求。", "light"), "第一，我们要先确认需求。");
        assert_eq!(clean("第一次来北京，第二次去上海。", "light"), "第一次来北京，第二次去上海。");
        assert_eq!(clean("版本 1.2.3 发布了。", "light"), "版本 1.2.3 发布了。");
        assert_eq!(clean("第 1. 条，第 2. 条。", "light"), "第 1. 条，第 2. 条。");
        assert_eq!(clean("首先，我们要确认需求。", "light"), "首先，我们要确认需求。");
        let mut off = EngineRules::default();
        off.structured_enabled = false;
        assert_eq!(
            clean_text("第一，买牛奶，第二，交水费。", "light", &off, None).text,
            "第一，买牛奶，第二，交水费。"
        );
    }

    #[test]
    fn custom_replacements() {
        let mut rules = EngineRules::default();
        rules.replacements = vec![crate::rules::ReplacementItem {
            pattern: "方案\\s*(\\d+)".into(),
            replacement: "项目 $1".into(),
        }];
        let r = clean_text("请查看方案  12 和方案 3。", "light", &rules, None);
        assert_eq!(r.text, "请查看项目 12 和项目 3。");
        assert_eq!(r.changes.get("replacements").copied().unwrap_or(0), 1);

        let mut rules = EngineRules::default();
        rules.protect_words = vec!["方案 9".into()];
        rules.replacements = vec![crate::rules::ReplacementItem {
            pattern: "方案".into(),
            replacement: "计划".into(),
        }];
        assert_eq!(
            clean_text("方案 9 和方案 8", "light", &rules, None).text,
            "方案 9 和计划 8。"
        );

        // 无匹配时不计数
        let mut rules = EngineRules::default();
        rules.replacements = vec![crate::rules::ReplacementItem {
            pattern: "不存在".into(),
            replacement: "x".into(),
        }];
        let r = clean_text("普通文本", "light", &rules, None);
        assert_eq!(r.text, "普通文本。");
        assert_eq!(r.changes.get("replacements").copied().unwrap_or(0), 0);
    }

    #[test]
    fn weak_filler_no_double_comma() {
        assert_eq!(clean("我明天去，那个，上海出差。", "light"), "我明天去，上海出差。");
        assert_eq!(clean("这个，我觉得可以。", "light"), "我觉得可以。");
        assert_eq!(clean("嗯，那个，这个方案还是再想想吧。", "light"), "这个方案还是再想想吧。");
        assert_eq!(clean("这个方案不太行。", "light"), "这个方案不太行。");
    }

    /// 真实口述风格回归样本（50+ 条）：覆盖填充词、重复词、改口、标点规范、ITN、轻结构化、保护词。
    const REGRESSION_SAMPLES: &[(&str, &str)] = &[
        ("嗯，我我我觉得这个方案可以，然后明天再确认一下。", "我觉得这个方案可以，明天再确认一下。"),
        ("呃，那个，我们明天下午三点开会吧。", "我们明天下午三点开会吧。"),
        ("这个，我觉得可以。", "我觉得可以。"),
        ("你知道吧，这个方案不太行。", "这个方案不太行。"),
        ("怎么说呢，我觉得还得再想想。", "我觉得还得再想想。"),
        ("就是说，明天上午十点前给我。", "明天上午十点前给我。"),
        ("那个东西别忘了带。", "那个东西别忘了带。"),
        ("然后呢，我们下一步做什么？", "然后呢，我们下一步做什么？"),
        ("明天下午三点开会，不对，我是说下午四点开会。", "下午四点开会。"),
        ("买三斤苹果，不是，我的意思是买五斤苹果。", "买五斤苹果。"),
        ("这个方案不行，哦不，我是说需要再改一下。", "需要再改一下。"),
        ("我觉得这个不行，不是，我的意思是应该再想想。", "应该再想想。"),
        ("第一句不是重点，我是说第二句才是重点。", "第一句不是重点，我是说第二句才是重点。"),
        ("你好,世界", "你好，世界。"),
        ("今天天气不错,我们去公园吧?好不好!", "今天天气不错，我们去公园吧？好不好！"),
        ("真的吗???", "真的吗？"),
        ("好的!!!", "好的！"),
        ("Hello, world! How are you?", "Hello, world! How are you?"),
        ("等等...", "等等……"),
        ("我想想。。。", "我想想……"),
        ("我我我觉得这个可以。", "我觉得这个可以。"),
        ("这个这个方案可以。", "这个方案可以。"),
        ("我们我们去吃饭吧。", "我们去吃饭吧。"),
        ("嗯，就是，我也这么想。", "我也这么想。"),
        ("可以可以，没问题。", "可以，没问题。"),
        ("今天天气不错。今天天气不错。我们出去走走。", "今天天气不错。我们出去走走。"),
        ("ＡＢＣ１２３测试", "ABC123 测试。"),
        ("帮我打开 ChatGPT 然后搜索最新的 React 文档。", "帮我打开 ChatGPT 搜索最新的 React 文档。"),
        ("升级到v1.2.3版本", "升级到 v1.2.3 版本。"),
        ("打开文件.txt看看", "打开文件.txt 看看。"),
        ("10:30开会", "10:30 开会。"),
        ("利率是百分之三点五左右", "利率是 3.5%左右。"),
        ("成功率百分之五十", "成功率 50%。"),
        ("占比百分之一百二十", "占比 120%。"),
        ("浓度百分之零点五", "浓度 0.5%。"),
        ("百分之百确定", "100%确定。"),
        ("百分之十", "10%。"),
        ("第一，买牛奶，第二，交水费，第三，写报告。", "1. 买牛奶。\n2. 交水费。\n3. 写报告。"),
        ("首先，打开电脑，其次，连接手机，最后，开始说话。", "1. 打开电脑。\n2. 连接手机。\n3. 开始说话。"),
        ("1. 买牛奶 2. 交水费 3. 写报告。", "1. 买牛奶。\n2. 交水费。\n3. 写报告。"),
        ("1、第一项，2、第二项", "1. 第一项。\n2. 第二项。"),
        ("第一，我们要先确认需求。", "第一，我们要先确认需求。"),
        ("第一次来北京，第二次去上海。", "第一次来北京，第二次去上海。"),
        ("版本 1.2.3 发布了。", "版本 1.2.3 发布了。"),
        ("第 1. 条，第 2. 条。", "第 1. 条，第 2. 条。"),
        ("首先，我们要确认需求。", "首先，我们要确认需求。"),
        ("他说的不是重点，不用管。", "他说的不是重点，不用管。"),
        ("我明天去，那个，上海出差。", "我明天去，上海出差。"),
        ("我明天去上海出差。", "我明天去上海出差。"),
        ("请把文件发给我。", "请把文件发给我。"),
        ("这个方案可以可以，我们明天聊。", "这个方案可以，我们明天聊。"),
        ("那什么，你把那个报告发我一下。", "你把那个报告发我一下。"),
        ("反正就是这么回事。", "这么回事。"),
        ("也就是说，明天不用来了。", "明天不用来了。"),
        ("等于说，我们要重做。", "我们要重做。"),
        ("明天见，,。", "明天见。"),
        ("你好，。世界", "你好。世界。"),
        ("嗯，那个，这个方案还是再想想吧。", "这个方案还是再想想吧。"),
    ];

    #[test]
    fn regression_corpus_50_plus() {
        let eng = default_engine();
        assert!(REGRESSION_SAMPLES.len() >= 50, "回归样本需 ≥50 条");
        for (i, (input, expected)) in REGRESSION_SAMPLES.iter().enumerate() {
            let got = clean_text(input, "light", &eng, None).text;
            assert_eq!(got, *expected, "回归样本 #{} 不匹配: {input}", i + 1);
        }
    }

    #[test]
    fn regression_corpus_performance() {
        let eng = default_engine();
        // 预热正则缓存
        for (input, _) in REGRESSION_SAMPLES {
            let _ = clean_text(input, "light", &eng, None);
        }
        let rounds = 10;
        let t0 = std::time::Instant::now();
        for _ in 0..rounds {
            for (input, _) in REGRESSION_SAMPLES {
                let _ = clean_text(input, "light", &eng, None);
            }
        }
        let total = rounds * REGRESSION_SAMPLES.len();
        let avg_ms = t0.elapsed().as_secs_f64() * 1000.0 / total as f64;
        assert!(avg_ms < 5.0, "平均规则整理耗时 {avg_ms:.3} ms 超过 5 ms");
    }

    #[test]
    fn long_text_fallback_keeps_all_chars() {
        let mut rules = EngineRules::default();
        rules.max_chars = 5;
        let r = clean_text("这是一段超过五个字的长文本", "light", &rules, None);
        assert_eq!(r.changes.get("fallback").copied().unwrap_or(0), 1);
        assert_eq!(r.text, "这是一段超过五个字的长文本");
    }
}
