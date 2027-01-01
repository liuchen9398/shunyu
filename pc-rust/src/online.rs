//! 第三层：在线 API 大模型整理（OpenAI 兼容 `chat/completions`）。
//!
//! - 预设 DeepSeek（`deepseek-flash`，关闭思考）+ 自定义 OpenAI 兼容端点（`base_url` / `model` / `key`）；
//! - API Key 只存 Windows 凭据管理器（目标 `Shunyu/OnlineApiKey`，Generic），不写入 `config.json`、
//!   日志、诊断 zip、`/api/health`；请求头 `Authorization: Bearer <key>` 只在内存中出现；
//! - 用量（调用次数 / tokens / DeepSeek 估算费用）按本地日期持久化到 `online-usage.json`；
//! - 固定 10 秒超时、每日调用上限（默认 100）；任何失败返回 `OnlineError`，由调用方回退第二层/第一层。

use crate::config::{Config, DEEPSEEK_BASE_URL, DEEPSEEK_MODEL, ONLINE_DAILY_LIMIT_MAX};
use crate::store::{now_ts, write_json_atomic};
use chrono::{DateTime, Datelike, Local, Timelike, Weekday};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, Instant};

pub const ONLINE_TIMEOUT_MS: u64 = 10_000;
pub const ONLINE_MAX_INPUT_CHARS: usize = 3000;
pub const ONLINE_MAX_OUTPUT_CHARS: usize = 4000;
pub const ONLINE_MAX_TOKENS: u32 = 1024;
const CRED_TARGET: &str = "Shunyu/OnlineApiKey";
const CRED_ERR_NOT_FOUND: i32 = 1168;

pub const DEFAULT_ONLINE_PROMPT: &str = "你是中文语音输入的文字整理助手。把用户的口述整理成通顺、简洁、自然的书面中文：去掉口语残留和重复，把口头表达改为书面表达，理顺语序，补全标点；保留原意、数字、英文、专有名词、换行与列表格式；不扩写、不解释、不添加新信息。";

pub fn provider(cfg: &Config) -> &str {
    if cfg.online_provider.trim() == "custom" {
        "custom"
    } else {
        "deepseek"
    }
}

pub fn base_url(cfg: &Config) -> String {
    if provider(cfg) == "custom" {
        let v = cfg.online_base_url.trim().trim_end_matches('/');
        if v.is_empty() {
            DEEPSEEK_BASE_URL.to_string()
        } else {
            v.to_string()
        }
    } else {
        DEEPSEEK_BASE_URL.to_string()
    }
}

pub fn model(cfg: &Config) -> String {
    if provider(cfg) == "custom" {
        let v = cfg.online_model.trim();
        if v.is_empty() {
            DEEPSEEK_MODEL.to_string()
        } else {
            v.to_string()
        }
    } else {
        DEEPSEEK_MODEL.to_string()
    }
}

/// 拼接 `chat/completions` 端点；兼容用户直接填完整端点的情况。
pub fn endpoint(base: &str) -> String {
    let b = base.trim().trim_end_matches('/');
    if b.ends_with("/chat/completions") {
        b.to_string()
    } else {
        format!("{b}/chat/completions")
    }
}

// ------------------------------------------------------------ Windows 凭据管理器

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

fn load_key_for(target: &str) -> Result<Option<String>, String> {
    use windows_sys::Win32::Security::Credentials::{CredFree, CredReadW, CREDENTIALW, CRED_TYPE_GENERIC};
    let w = wide(target);
    let mut ptr: *mut CREDENTIALW = std::ptr::null_mut();
    let ok = unsafe { CredReadW(w.as_ptr(), CRED_TYPE_GENERIC, 0, &mut ptr) };
    if ok == 0 {
        let err = std::io::Error::last_os_error();
        if err.raw_os_error() == Some(CRED_ERR_NOT_FOUND) {
            return Ok(None);
        }
        return Err(err.to_string());
    }
    if ptr.is_null() {
        return Ok(None);
    }
    let result = unsafe {
        let cred = &*ptr;
        let blob: &[u8] = if cred.CredentialBlob.is_null() || cred.CredentialBlobSize == 0 {
            &[]
        } else {
            std::slice::from_raw_parts(cred.CredentialBlob, cred.CredentialBlobSize as usize)
        };
        let s = String::from_utf8_lossy(blob).trim().to_string();
        CredFree(ptr as *const core::ffi::c_void);
        s
    };
    if result.is_empty() {
        Ok(None)
    } else {
        Ok(Some(result))
    }
}

fn save_key_for(target: &str, persist: u32, key: &str) -> Result<(), String> {
    use windows_sys::Win32::Security::Credentials::{
        CredWriteW, CREDENTIALW, CRED_MAX_CREDENTIAL_BLOB_SIZE, CRED_TYPE_GENERIC,
    };
    let key = key.trim();
    if key.is_empty() {
        return delete_key_for(target);
    }
    if key.len() > CRED_MAX_CREDENTIAL_BLOB_SIZE as usize {
        return Err("Key 过长".to_string());
    }
    let mut target_w = wide(target);
    let mut blob = key.as_bytes().to_vec();
    let cred = CREDENTIALW {
        Flags: 0,
        Type: CRED_TYPE_GENERIC,
        TargetName: target_w.as_mut_ptr(),
        Comment: std::ptr::null_mut(),
        LastWritten: unsafe { std::mem::zeroed() },
        CredentialBlobSize: blob.len() as u32,
        CredentialBlob: blob.as_mut_ptr(),
        Persist: persist,
        AttributeCount: 0,
        Attributes: std::ptr::null_mut(),
        TargetAlias: std::ptr::null_mut(),
        UserName: std::ptr::null_mut(),
    };
    let ok = unsafe { CredWriteW(&cred, 0) };
    if ok == 0 {
        return Err(std::io::Error::last_os_error().to_string());
    }
    Ok(())
}

fn delete_key_for(target: &str) -> Result<(), String> {
    use windows_sys::Win32::Security::Credentials::{CredDeleteW, CRED_TYPE_GENERIC};
    let w = wide(target);
    let ok = unsafe { CredDeleteW(w.as_ptr(), CRED_TYPE_GENERIC, 0) };
    if ok != 0 {
        return Ok(());
    }
    let err = std::io::Error::last_os_error();
    if err.raw_os_error() == Some(CRED_ERR_NOT_FOUND) {
        Ok(())
    } else {
        Err(err.to_string())
    }
}

/// 读取已保存的 API Key（仅用于在线请求，不写日志/诊断/响应）。
pub fn load_api_key() -> Option<String> {
    load_key_for(CRED_TARGET).ok().flatten()
}

pub fn has_api_key() -> bool {
    load_api_key().is_some()
}

/// 保存 API Key 到 Windows 凭据管理器；空字符串表示删除。
pub fn save_api_key(key: &str) -> Result<(), String> {
    save_key_for(CRED_TARGET, windows_sys::Win32::Security::Credentials::CRED_PERSIST_LOCAL_MACHINE, key)
}

pub fn delete_api_key() -> Result<(), String> {
    delete_key_for(CRED_TARGET)
}

// ------------------------------------------------------------ 请求与响应

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct Usage {
    #[serde(default)]
    pub prompt_tokens: u64,
    #[serde(default)]
    pub completion_tokens: u64,
    #[serde(default)]
    pub total_tokens: u64,
    #[serde(default)]
    pub cache_hit_tokens: u64,
    #[serde(default)]
    pub cache_miss_tokens: u64,
}

pub fn build_body(cfg: &Config, input: &str, prompt: Option<&str>) -> Value {
    let custom = prompt.map(|p| p.trim()).filter(|p| !p.is_empty());
    let system = match custom {
        Some(p) => p.to_string(),
        None => format!("{DEFAULT_ONLINE_PROMPT}\n只输出整理后的文本，不要解释、不要加引号或前后缀。"),
    };
    let mut body = json!({
        "model": model(cfg),
        "messages": [
            {"role": "system", "content": system},
            {"role": "user", "content": input}
        ],
        "temperature": 0.2,
        "max_tokens": ONLINE_MAX_TOKENS,
        "stream": false
    });
    if provider(cfg) == "deepseek" {
        // DeepSeek 预设关闭思考模式；若服务端不认识该字段，run_chat 会去掉后重试一次
        body["thinking"] = json!({"type": "disabled"});
    }
    body
}

pub fn parse_response(body: &str) -> Result<(String, Usage), String> {
    let v: Value = serde_json::from_str(body).map_err(|_| "响应不是 JSON".to_string())?;
    let content = v
        .get("choices")
        .and_then(|c| c.get(0))
        .and_then(|c| c.get("message"))
        .and_then(|m| m.get("content"))
        .and_then(|x| x.as_str())
        .ok_or_else(|| "响应缺少内容".to_string())?;
    let u = v.get("usage").cloned().unwrap_or(Value::Null);
    let prompt = u.get("prompt_tokens").and_then(|x| x.as_u64()).unwrap_or(0);
    let completion = u.get("completion_tokens").and_then(|x| x.as_u64()).unwrap_or(0);
    let total = u
        .get("total_tokens")
        .and_then(|x| x.as_u64())
        .unwrap_or(prompt + completion);
    let hit_field = u
        .get("prompt_cache_hit_tokens")
        .and_then(|x| x.as_u64())
        .or_else(|| {
            u.get("prompt_tokens_details")
                .and_then(|d| d.get("cached_tokens"))
                .and_then(|x| x.as_u64())
        });
    let miss_field = u.get("prompt_cache_miss_tokens").and_then(|x| x.as_u64());
    let hit = hit_field.unwrap_or(0).min(prompt);
    let miss = match miss_field {
        Some(m) => m.min(prompt),
        None => prompt.saturating_sub(hit),
    };
    Ok((
        content.to_string(),
        Usage {
            prompt_tokens: prompt,
            completion_tokens: completion,
            total_tokens: total,
            cache_hit_tokens: hit,
            cache_miss_tokens: miss,
        },
    ))
}

/// 在线输出校验：空 / 过长 / 明显拒绝语视为失败（调用方回退第二层/第一层）。
pub fn validate_output(output: &str) -> Result<String, String> {
    let out = output.trim();
    if out.is_empty() {
        return Err("输出为空".to_string());
    }
    if out.chars().count() > ONLINE_MAX_OUTPUT_CHARS {
        return Err("输出过长".to_string());
    }
    for m in [
        "作为一个人工智能",
        "作为一个AI",
        "抱歉，我无法",
        "我无法完成",
        "抱歉，我不能",
        "作为 AI 助手",
    ] {
        if out.contains(m) {
            return Err("输出不符合要求".to_string());
        }
    }
    Ok(out.to_string())
}

// ------------------------------------------------------------ 价格与时段（DeepSeek 估算）

/// 高峰时段：北京时间工作日 9:00–12:00、14:00–18:00（按本地时区；未区分法定节假日）。
pub fn is_peak_local(now: DateTime<Local>) -> bool {
    let weekday = !matches!(now.weekday(), Weekday::Sat | Weekday::Sun);
    let hour = now.hour();
    weekday && ((9..12).contains(&hour) || (14..18).contains(&hour))
}

/// DeepSeek `deepseek-flash` 估算费用（人民币元）：空闲 0.02 / 1 / 4，高峰翻倍（每百万 tokens）。
pub fn estimate_cost(usage: &Usage, peak: bool) -> f64 {
    let (hit_price, miss_price, out_price) = if peak {
        (0.04, 2.0, 8.0)
    } else {
        (0.02, 1.0, 4.0)
    };
    let hit = usage.cache_hit_tokens as f64;
    let miss = usage.cache_miss_tokens as f64;
    let out = usage.completion_tokens as f64;
    (hit * hit_price + miss * miss_price + out * out_price) / 1_000_000.0
}

fn today_str() -> String {
    Local::now().format("%Y-%m-%d").to_string()
}

fn elapsed_ms(started: Instant) -> f64 {
    started.elapsed().as_secs_f64() * 1000.0
}

fn truncate(s: &str, max: usize) -> String {
    s.chars().take(max).collect()
}

fn classify_status(code: u16) -> &'static str {
    match code {
        401 | 403 => "auth",
        402 => "insufficient_balance",
        429 => "rate_limit",
        _ => "http_error",
    }
}

fn http_post_chat(url: &str, key: Option<&str>, body: &str, timeout: Duration) -> Result<(u16, String), String> {
    let agent = ureq::AgentBuilder::new().timeout(timeout).build();
    let mut req = agent.post(url).set("Content-Type", "application/json");
    if let Some(k) = key.map(str::trim).filter(|k| !k.is_empty()) {
        req = req.set("Authorization", &format!("Bearer {k}"));
    }
    match req.send_string(body) {
        Ok(resp) => {
            let status = resp.status();
            resp.into_string()
                .map(|t| (status, t))
                .map_err(|e| format!("读取响应失败：{e}"))
        }
        Err(ureq::Error::Status(code, resp)) => {
            let txt = resp.into_string().unwrap_or_default();
            Ok((code, txt))
        }
        Err(ureq::Error::Transport(t)) => Err(format!("传输错误：{t}")),
    }
}

struct ChatFailure {
    reason: &'static str,
    detail: String,
}

impl ChatFailure {
    fn new(reason: &'static str, detail: impl Into<String>) -> Self {
        Self { reason, detail: detail.into() }
    }
}

struct ChatOutcome {
    content: String,
    usage: Usage,
}

/// 在工作线程中执行 HTTP 调用（含 DeepSeek thinking 字段 400/422 重试一次）。
fn run_chat(
    cfg: &Config,
    url: &str,
    deepseek_style: bool,
    key: Option<&str>,
    input: &str,
    prompt: Option<&str>,
    timeout_ms: u64,
) -> Result<ChatOutcome, ChatFailure> {
    let body = build_body(cfg, input, prompt);
    let body_str = serde_json::to_string(&body)
        .map_err(|_| ChatFailure::new("error", "序列化请求失败"))?;
    let timeout = Duration::from_millis(timeout_ms + 800);
    let mut res = http_post_chat(url, key, &body_str, timeout);
    if deepseek_style {
        if let Ok((code, text)) = &res {
            if (*code == 400 || *code == 422) && text.to_ascii_lowercase().contains("thinking") {
                let mut retry_body = body.clone();
                if let Some(o) = retry_body.as_object_mut() {
                    o.remove("thinking");
                }
                if let Ok(s) = serde_json::to_string(&retry_body) {
                    res = http_post_chat(url, key, &s, timeout);
                }
            }
        }
    }
    match res {
        Ok((code, text)) if (200..300).contains(&code) => match parse_response(&text) {
            Ok((content, usage)) => Ok(ChatOutcome { content, usage }),
            Err(e) => Err(ChatFailure::new(
                "invalid_response",
                format!("{e}：{}", truncate(&text, 160)),
            )),
        },
        Ok((code, text)) => Err(ChatFailure::new(
            classify_status(code),
            format!("HTTP {code}：{}", truncate(&text, 200)),
        )),
        Err(e) => Err(ChatFailure::new("network", truncate(&e, 200))),
    }
}

// ------------------------------------------------------------ 用量与状态

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct UsageDay {
    #[serde(default)]
    pub date: String,
    #[serde(default)]
    pub calls: u32,
    #[serde(default)]
    pub prompt_tokens: u64,
    #[serde(default)]
    pub completion_tokens: u64,
    #[serde(default)]
    pub cache_hit_tokens: u64,
    #[serde(default)]
    pub cost_yuan: f64,
}

#[derive(Clone, Debug)]
pub struct LastOnline {
    pub status: String,
    pub reason: String,
    pub model: String,
    pub ms: f64,
    pub at: f64,
}

#[derive(Debug, Clone)]
pub struct OnlineOutcome {
    pub text: String,
    pub provider: String,
    pub model: String,
    pub ms: f64,
    pub usage: Usage,
    pub cost_yuan: Option<f64>,
}

#[derive(Debug, Clone)]
pub struct OnlineError {
    pub reason: &'static str,
    pub ms: f64,
}

impl OnlineError {
    fn new(reason: &'static str) -> Self {
        Self { reason, ms: 0.0 }
    }
}

pub struct OnlineService {
    data_dir: PathBuf,
    usage: Mutex<UsageDay>,
    last: Mutex<Option<LastOnline>>,
}

impl OnlineService {
    pub fn new(data_dir: PathBuf) -> Self {
        let mut usage = Self::load_usage(&data_dir);
        let today = today_str();
        if usage.date != today {
            usage = UsageDay { date: today, ..Default::default() };
        }
        Self { data_dir, usage: Mutex::new(usage), last: Mutex::new(None) }
    }

    fn usage_path(data_dir: &Path) -> PathBuf {
        data_dir.join("online-usage.json")
    }

    fn load_usage(data_dir: &Path) -> UsageDay {
        std::fs::read_to_string(Self::usage_path(data_dir))
            .ok()
            .and_then(|s| serde_json::from_str::<UsageDay>(&s).ok())
            .unwrap_or_default()
    }

    fn save_usage(&self, u: &UsageDay) {
        let value = serde_json::to_value(u).unwrap_or_else(|_| json!({}));
        if let Err(e) = write_json_atomic(&Self::usage_path(&self.data_dir), &value) {
            log::warn!(target: "shunyu", "[online] 保存用量失败: {e}");
        }
    }

    /// 今日用量快照（跨日自动归零）。
    pub fn usage_snapshot(&self) -> UsageDay {
        let today = today_str();
        let mut u = self.usage.lock().unwrap();
        if u.date != today {
            *u = UsageDay { date: today, ..Default::default() };
        }
        u.clone()
    }

    fn record_usage(&self, usage: &Usage, cost_yuan: Option<f64>) {
        let today = today_str();
        let snapshot = {
            let mut u = self.usage.lock().unwrap();
            if u.date != today {
                *u = UsageDay { date: today, ..Default::default() };
            }
            u.calls = u.calls.saturating_add(1);
            u.prompt_tokens = u.prompt_tokens.saturating_add(usage.prompt_tokens);
            u.completion_tokens = u.completion_tokens.saturating_add(usage.completion_tokens);
            u.cache_hit_tokens = u.cache_hit_tokens.saturating_add(usage.cache_hit_tokens);
            if let Some(c) = cost_yuan {
                u.cost_yuan += c;
            }
            u.clone()
        };
        self.save_usage(&snapshot);
    }

    fn set_last_ok(&self, model: &str, ms: f64) {
        let mut last = self.last.lock().unwrap();
        *last = Some(LastOnline {
            status: "ok".to_string(),
            reason: String::new(),
            model: model.to_string(),
            ms,
            at: now_ts(),
        });
    }

    fn set_last_fail(&self, model: &str, reason: &str, ms: f64) {
        let mut last = self.last.lock().unwrap();
        *last = Some(LastOnline {
            status: "fallback".to_string(),
            reason: reason.to_string(),
            model: model.to_string(),
            ms,
            at: now_ts(),
        });
    }

    pub fn last_snapshot(&self) -> Option<LastOnline> {
        self.last.lock().unwrap().clone()
    }

    /// 配置变更（服务/模型/开关/上限）时清除上一次请求的结果提示。
    pub fn clear_last(&self) {
        *self.last.lock().unwrap() = None;
    }

    fn fail(&self, model_name: &str, reason: &'static str, started: Instant, detail: String) -> OnlineError {
        let ms = elapsed_ms(started);
        self.set_last_fail(model_name, reason, ms);
        log::warn!(
            target: "shunyu",
            "[online] 回退 reason={reason} model={model_name} ms={ms:.0} detail={}",
            truncate(&detail, 200)
        );
        OnlineError { reason, ms }
    }

    /// 在线整理（生产入口：从 Windows 凭据管理器读取 API Key）。
    pub fn polish(&self, cfg: &Config, text: &str, prompt: Option<&str>) -> Result<OnlineOutcome, OnlineError> {
        let key = load_api_key();
        self.polish_with(cfg, key.as_deref(), text, prompt, ONLINE_TIMEOUT_MS)
    }

    /// 可注入 Key / 超时的内部入口（测试与生产共用）。
    pub(crate) fn polish_with(
        &self,
        cfg: &Config,
        key: Option<&str>,
        text: &str,
        prompt: Option<&str>,
        timeout_ms: u64,
    ) -> Result<OnlineOutcome, OnlineError> {
        self.polish_inner(cfg, None, key, text, prompt, timeout_ms)
    }

    fn polish_inner(
        &self,
        cfg: &Config,
        url_override: Option<&str>,
        key: Option<&str>,
        text: &str,
        prompt: Option<&str>,
        timeout_ms: u64,
    ) -> Result<OnlineOutcome, OnlineError> {
        let started = Instant::now();
        if !cfg.online_enabled {
            return Err(OnlineError::new("disabled"));
        }
        let provider_name = provider(cfg).to_string();
        let model_name = model(cfg);
        let input = text.trim();
        if input.is_empty() {
            return Err(self.fail(&model_name, "error", started, "输入为空".to_string()));
        }
        let input_chars = input.chars().count();
        if input_chars > ONLINE_MAX_INPUT_CHARS {
            return Err(self.fail(
                &model_name,
                "too_long",
                started,
                format!("输入 {input_chars} 字超过 {ONLINE_MAX_INPUT_CHARS}"),
            ));
        }
        let limit = cfg.online_daily_limit.clamp(1, ONLINE_DAILY_LIMIT_MAX);
        let snap = self.usage_snapshot();
        if snap.calls >= limit {
            return Err(self.fail(
                &model_name,
                "daily_limit",
                started,
                format!("今日调用 {}/{} 已达上限", snap.calls, limit),
            ));
        }
        let key_trimmed = key.map(str::trim).filter(|k| !k.is_empty());
        if provider_name == "deepseek" && key_trimmed.is_none() {
            return Err(self.fail(&model_name, "missing_key", started, "未配置 API Key".to_string()));
        }

        let url = match url_override {
            Some(u) => u.to_string(),
            None => endpoint(&base_url(cfg)),
        };
        let deepseek_style = provider_name == "deepseek";
        let (tx, rx) = std::sync::mpsc::channel();
        let cfg_owned = cfg.clone();
        let key_owned = key_trimmed.map(|k| k.to_string());
        let input_owned = input.to_string();
        let prompt_owned = prompt.map(|p| p.to_string());
        let spawned = std::thread::Builder::new()
            .name("shunyu-online".to_string())
            .spawn(move || {
                let r = run_chat(
                    &cfg_owned,
                    &url,
                    deepseek_style,
                    key_owned.as_deref(),
                    &input_owned,
                    prompt_owned.as_deref(),
                    timeout_ms,
                );
                let _ = tx.send(r);
            });
        if let Err(e) = spawned {
            return Err(self.fail(&model_name, "error", started, format!("无法启动请求线程：{e}")));
        }
        let chat = match rx.recv_timeout(Duration::from_millis(timeout_ms)) {
            Ok(Ok(c)) => c,
            Ok(Err(f)) => {
                // 某些自定义服务会在错误响应里回显 Key，写入日志前脱敏
                let detail = match key_trimmed {
                    Some(k) if !k.is_empty() => f.detail.replace(k, "***"),
                    _ => f.detail,
                };
                return Err(self.fail(&model_name, f.reason, started, detail));
            }
            Err(_) => {
                return Err(self.fail(
                    &model_name,
                    "timeout",
                    started,
                    format!("超过 {timeout_ms} ms 未完成"),
                ))
            }
        };

        // 已收到 API 成功响应：计入当日用量（即使输出校验失败，也已产生 token 消耗）
        let cost = if provider_name == "deepseek" {
            Some(estimate_cost(&chat.usage, is_peak_local(Local::now())))
        } else {
            None
        };
        self.record_usage(&chat.usage, cost);

        let cleaned = crate::llm::sanitize_output(&chat.content);
        match validate_output(&cleaned) {
            Ok(out) => {
                let ms = elapsed_ms(started);
                self.set_last_ok(&model_name, ms);
                log::info!(
                    target: "shunyu",
                    "[online] 整理完成 provider={provider_name} model={model_name} chars={}->{} ms={ms:.0} prompt_tokens={} completion_tokens={} cache_hit={} cost_yuan={:?}",
                    input_chars,
                    out.chars().count(),
                    chat.usage.prompt_tokens,
                    chat.usage.completion_tokens,
                    chat.usage.cache_hit_tokens,
                    cost
                );
                Ok(OnlineOutcome {
                    text: out,
                    provider: provider_name,
                    model: model_name,
                    ms,
                    usage: chat.usage,
                    cost_yuan: cost,
                })
            }
            Err(e) => Err(self.fail(&model_name, "invalid_output", started, e)),
        }
    }

    /// `/api/health` 的 `online` 状态对象（不含 Key / base_url）。
    pub fn health(&self, cfg: &Config) -> Value {
        let snap = self.usage_snapshot();
        let provider_name = provider(cfg);
        let limit = cfg.online_daily_limit.clamp(1, ONLINE_DAILY_LIMIT_MAX);
        let state = if !cfg.online_enabled {
            "disabled"
        } else if provider_name == "deepseek" && !has_api_key() {
            "missing_key"
        } else if snap.calls >= limit {
            "daily_limit"
        } else {
            "ready"
        };
        let last = self.last_snapshot();
        json!({
            "enabled": cfg.online_enabled,
            "provider": provider_name,
            "model": model(cfg),
            "state": state,
            "daily_limit": limit,
            "today": {
                "calls": snap.calls,
                "prompt_tokens": snap.prompt_tokens,
                "completion_tokens": snap.completion_tokens,
                "cache_hit_tokens": snap.cache_hit_tokens,
                "cost_yuan": (snap.cost_yuan * 1_000_000.0).round() / 1_000_000.0,
            },
            "last": match last {
                Some(l) => json!({
                    "status": l.status,
                    "reason": if l.reason.is_empty() { Value::Null } else { Value::String(l.reason) },
                    "model": l.model,
                    "ms": (l.ms * 10.0).round() / 10.0,
                    "at": l.at,
                }),
                None => Value::Null,
            },
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;
    use std::io::{Read, Write};
    use std::net::TcpListener;

    fn tmp_dir() -> PathBuf {
        let d = std::env::temp_dir().join(format!("shunyu_online_test_{}", uuid::Uuid::new_v4().simple()));
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    fn read_full_request(s: &mut std::net::TcpStream) -> String {
        let mut buf: Vec<u8> = Vec::new();
        let mut tmp = [0u8; 1024];
        loop {
            match s.read(&mut tmp) {
                Ok(0) => break,
                Ok(n) => {
                    buf.extend_from_slice(&tmp[..n]);
                    if let Some(pos) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
                        let head = String::from_utf8_lossy(&buf[..pos]).to_ascii_lowercase();
                        let mut need = 0usize;
                        for line in head.lines() {
                            if let Some(v) = line.strip_prefix("content-length:") {
                                need = v.trim().parse().unwrap_or(0);
                            }
                        }
                        if buf.len() >= pos + 4 + need {
                            break;
                        }
                    }
                }
                Err(_) => break,
            }
        }
        String::from_utf8_lossy(&buf).to_string()
    }

    fn respond(s: &mut std::net::TcpStream, status: u16, body: &str) {
        let reason = match status {
            200 => "OK",
            400 => "Bad Request",
            401 => "Unauthorized",
            402 => "Payment Required",
            429 => "Too Many Requests",
            _ => "Internal Server Error",
        };
        let resp = format!(
            "HTTP/1.1 {status} {reason}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
            body.len(),
            body
        );
        let _ = s.write_all(resp.as_bytes());
        let _ = s.flush();
    }

    fn chat_ok_body(content: &str) -> String {
        json!({
            "choices": [{"message": {"role": "assistant", "content": content}}],
            "usage": {
                "prompt_tokens": 12,
                "completion_tokens": 5,
                "total_tokens": 17,
                "prompt_cache_hit_tokens": 4,
                "prompt_cache_miss_tokens": 8
            }
        })
        .to_string()
    }

    fn custom_cfg(port: u16) -> Config {
        let mut cfg = Config::default();
        cfg.online_enabled = true;
        cfg.online_provider = "custom".to_string();
        cfg.online_base_url = format!("http://127.0.0.1:{port}/v1");
        cfg.online_model = "test-model".to_string();
        cfg.online_daily_limit = 5;
        cfg
    }

    #[test]
    fn config_defaults_and_provider_rules() {
        let old = Config::from_json_value(&json!({"token": "t"}));
        assert!(!old.online_enabled);
        assert_eq!(old.online_provider, "deepseek");
        assert_eq!(old.online_base_url, DEEPSEEK_BASE_URL);
        assert_eq!(old.online_model, DEEPSEEK_MODEL);
        assert_eq!(old.online_daily_limit, 100);

        let fixed = Config::from_json_value(&json!({
            "online_provider": "deepseek",
            "online_base_url": "https://evil.example",
            "online_model": "other",
            "online_daily_limit": 99999
        }));
        assert_eq!(fixed.online_base_url, DEEPSEEK_BASE_URL);
        assert_eq!(fixed.online_model, DEEPSEEK_MODEL);
        assert_eq!(fixed.online_daily_limit, 10_000);

        let custom = Config::from_json_value(&json!({
            "online_provider": "custom",
            "online_base_url": " https://example.com/v1 ",
            "online_model": " my-model ",
            "online_daily_limit": 0
        }));
        assert_eq!(custom.online_base_url, "https://example.com/v1");
        assert_eq!(custom.online_model, "my-model");
        assert_eq!(custom.online_daily_limit, 1);
        assert_eq!(provider(&custom), "custom");
        assert_eq!(model(&custom), "my-model");
        assert_eq!(endpoint(&base_url(&custom)), "https://example.com/v1/chat/completions");

        let full = Config::from_json_value(&json!({
            "online_provider": "custom",
            "online_base_url": "http://127.0.0.1:1234/v1/chat/completions/",
            "online_model": "m"
        }));
        assert_eq!(endpoint(&base_url(&full)), "http://127.0.0.1:1234/v1/chat/completions");
    }

    #[test]
    fn request_body_and_response_parsing() {
        let ds = Config::default();
        let body = build_body(&ds, "你好", None);
        assert_eq!(body["model"], "deepseek-flash");
        assert_eq!(body["messages"][0]["role"], "system");
        assert!(body["messages"][0]["content"].as_str().unwrap().contains("整理"));
        assert_eq!(body["messages"][1]["content"], "你好");
        assert_eq!(body["thinking"]["type"], "disabled");
        assert_eq!(body["stream"], false);
        assert_eq!(body["max_tokens"], ONLINE_MAX_TOKENS);
        assert_eq!(body["temperature"], 0.2);

        let custom = custom_cfg(1);
        let cbody = build_body(&custom, "你好", None);
        assert!(cbody.get("thinking").is_none());
        assert_eq!(cbody["model"], "test-model");

        let templ = build_body(&ds, "你好", Some("把口述整理成会议纪要"));
        assert_eq!(templ["messages"][0]["content"], "把口述整理成会议纪要");
        assert_eq!(templ["messages"][1]["content"], "你好");

        let (content, usage) = parse_response(&chat_ok_body("明天开会。")).unwrap();
        assert_eq!(content, "明天开会。");
        assert_eq!(usage.prompt_tokens, 12);
        assert_eq!(usage.completion_tokens, 5);
        assert_eq!(usage.total_tokens, 17);
        assert_eq!(usage.cache_hit_tokens, 4);
        assert_eq!(usage.cache_miss_tokens, 8);

        // OpenAI 风格 cached_tokens；无 cache 字段时全部按未命中
        let (_, u2) = parse_response(
            r#"{"choices":[{"message":{"content":"x"}}],"usage":{"prompt_tokens":10,"completion_tokens":2,"prompt_tokens_details":{"cached_tokens":3}}}"#,
        )
        .unwrap();
        assert_eq!(u2.cache_hit_tokens, 3);
        assert_eq!(u2.cache_miss_tokens, 7);
        assert_eq!(u2.total_tokens, 12);
        let (_, u3) = parse_response(
            r#"{"choices":[{"message":{"content":"x"}}],"usage":{"prompt_tokens":10,"completion_tokens":2}}"#,
        )
        .unwrap();
        assert_eq!(u3.cache_hit_tokens, 0);
        assert_eq!(u3.cache_miss_tokens, 10);

        assert!(parse_response("not json").is_err());
        assert!(parse_response(r#"{"choices":[]}"#).is_err());
    }

    #[test]
    fn output_validation() {
        assert_eq!(validate_output("  明天开会。 ").unwrap(), "明天开会。");
        assert!(validate_output("").is_err());
        assert!(validate_output(&"长".repeat(ONLINE_MAX_OUTPUT_CHARS + 1)).is_err());
        assert!(validate_output("抱歉，我无法完成这个请求。").is_err());
        assert!(validate_output("作为一个人工智能，我建议……").is_err());
        assert_eq!(
            crate::llm::sanitize_output("整理后：明天开会。"),
            "明天开会。"
        );
    }

    #[test]
    fn peak_time_and_cost_estimation() {
        let d = |y, m, day, h, min| Local.with_ymd_and_hms(y, m, day, h, min, 0).single().unwrap();
        // 2027-01-04 周一
        assert!(is_peak_local(d(2027, 1, 4, 9, 0)));
        assert!(is_peak_local(d(2027, 1, 4, 11, 59)));
        assert!(!is_peak_local(d(2027, 1, 4, 12, 0)));
        assert!(!is_peak_local(d(2027, 1, 4, 13, 59)));
        assert!(is_peak_local(d(2027, 1, 4, 14, 0)));
        assert!(is_peak_local(d(2027, 1, 4, 17, 59)));
        assert!(!is_peak_local(d(2027, 1, 4, 18, 0)));
        // 2027-01-02 周六
        assert!(!is_peak_local(d(2027, 1, 2, 10, 0)));

        let usage = Usage {
            prompt_tokens: 1000,
            completion_tokens: 500,
            total_tokens: 1500,
            cache_hit_tokens: 400,
            cache_miss_tokens: 600,
        };
        let off = estimate_cost(&usage, false);
        let peak = estimate_cost(&usage, true);
        let expected_off = (400.0 * 0.02 + 600.0 * 1.0 + 500.0 * 4.0) / 1_000_000.0;
        assert!((off - expected_off).abs() < 1e-12, "off={off} expected={expected_off}");
        assert!((peak - expected_off * 2.0).abs() < 1e-12, "peak={peak}");
    }

    #[test]
    fn polish_success_records_usage_and_limit() {
        let dir = tmp_dir();
        let svc = OnlineService::new(dir.clone());
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let handle = std::thread::spawn(move || {
            let (mut s, _) = listener.accept().unwrap();
            let req = read_full_request(&mut s);
            assert!(req.contains("POST /v1/chat/completions"));
            assert!(req.to_ascii_lowercase().contains("authorization: bearer test-key"));
            respond(&mut s, 200, &chat_ok_body("整理后：明天开会。"));
        });
        let cfg = custom_cfg(port);
        let out = svc.polish_with(&cfg, Some(" test-key "), "嗯，明天开会。", None, 3000).unwrap();
        handle.join().unwrap();
        assert_eq!(out.text, "明天开会。");
        assert_eq!(out.provider, "custom");
        assert_eq!(out.model, "test-model");
        assert_eq!(out.usage.prompt_tokens, 12);
        assert!(out.cost_yuan.is_none());
        assert!(out.ms >= 0.0);

        let snap = svc.usage_snapshot();
        assert_eq!(snap.calls, 1);
        assert_eq!(snap.prompt_tokens, 12);
        assert_eq!(snap.completion_tokens, 5);
        assert_eq!(snap.cache_hit_tokens, 4);
        assert_eq!(snap.cost_yuan, 0.0);
        // 持久化
        let saved = OnlineService::load_usage(&dir);
        assert_eq!(saved.calls, 1);
        assert_eq!(saved.date, today_str());
        let last = svc.last_snapshot().unwrap();
        assert_eq!(last.status, "ok");
        assert_eq!(last.model, "test-model");

        // health：custom + enabled + 未达上限 → ready；含今日用量与 last，不含 Key
        let h = svc.health(&cfg);
        assert_eq!(h["enabled"], true);
        assert_eq!(h["provider"], "custom");
        assert_eq!(h["state"], "ready");
        assert_eq!(h["today"]["calls"], 1);
        assert!(h.get("key").is_none());
        assert!(!h.to_string().contains("test-key"));

        // 每日上限：limit=1 时已达上限，不再发请求
        let mut cfg1 = cfg.clone();
        cfg1.online_daily_limit = 1;
        let err = svc.polish_with(&cfg1, Some("test-key"), "明天见。", None, 3000).unwrap_err();
        assert_eq!(err.reason, "daily_limit");
        assert_eq!(svc.last_snapshot().unwrap().reason, "daily_limit");
        let h1 = svc.health(&cfg1);
        assert_eq!(h1["state"], "daily_limit");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn polish_missing_key_and_too_long() {
        let dir = tmp_dir();
        let svc = OnlineService::new(dir.clone());
        let cfg = Config::default(); // deepseek
        // disabled
        let mut disabled = cfg.clone();
        disabled.online_enabled = false;
        assert_eq!(svc.polish_with(&disabled, None, "你好", None, 3000).unwrap_err().reason, "disabled");
        let mut ds = cfg.clone();
        ds.online_enabled = true;
        assert_eq!(svc.polish_with(&ds, None, "你好", None, 3000).unwrap_err().reason, "missing_key");
        assert_eq!(svc.polish_with(&ds, Some("  "), "你好", None, 3000).unwrap_err().reason, "missing_key");
        let long = "字".repeat(ONLINE_MAX_INPUT_CHARS + 1);
        assert_eq!(svc.polish_with(&ds, Some("k"), &long, None, 3000).unwrap_err().reason, "too_long");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn http_status_mapping_and_invalid_output() {
        let dir = tmp_dir();
        let svc = OnlineService::new(dir.clone());
        for (status, reason) in [
            (401u16, "auth"),
            (403, "auth"),
            (402, "insufficient_balance"),
            (429, "rate_limit"),
            (500, "http_error"),
        ] {
            let listener = TcpListener::bind("127.0.0.1:0").unwrap();
            let port = listener.local_addr().unwrap().port();
            let handle = std::thread::spawn(move || {
                let (mut s, _) = listener.accept().unwrap();
                let _ = read_full_request(&mut s);
                respond(&mut s, status, r#"{"error":{"message":"test error"}}"#);
            });
            let cfg = custom_cfg(port);
            let before = svc.usage_snapshot().calls;
            let err = svc.polish_with(&cfg, Some("k"), "你好", None, 3000).unwrap_err();
            handle.join().unwrap();
            assert_eq!(err.reason, reason, "status {status}");
            assert_eq!(svc.usage_snapshot().calls, before, "HTTP 错误不计入用量");
        }
        // 200 但输出是拒绝语：计入用量并返回 invalid_output
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let handle = std::thread::spawn(move || {
            let (mut s, _) = listener.accept().unwrap();
            let _ = read_full_request(&mut s);
            respond(&mut s, 200, &chat_ok_body("抱歉，我无法完成这个请求。"));
        });
        let cfg = custom_cfg(port);
        let before = svc.usage_snapshot().calls;
        let err = svc.polish_with(&cfg, Some("k"), "你好", None, 3000).unwrap_err();
        handle.join().unwrap();
        assert_eq!(err.reason, "invalid_output");
        assert_eq!(svc.usage_snapshot().calls, before + 1);
        // 200 但响应不是 JSON → invalid_response
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let handle = std::thread::spawn(move || {
            let (mut s, _) = listener.accept().unwrap();
            let _ = read_full_request(&mut s);
            respond(&mut s, 200, "not-json");
        });
        let cfg = custom_cfg(port);
        let err = svc.polish_with(&cfg, Some("k"), "你好", None, 3000).unwrap_err();
        handle.join().unwrap();
        assert_eq!(err.reason, "invalid_response");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn timeout_falls_back() {
        let dir = tmp_dir();
        let svc = OnlineService::new(dir.clone());
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let handle = std::thread::spawn(move || {
            let (mut s, _) = listener.accept().unwrap();
            let _ = read_full_request(&mut s);
            std::thread::sleep(Duration::from_millis(900));
            respond(&mut s, 200, &chat_ok_body("很晚的响应"));
        });
        let cfg = custom_cfg(port);
        let t0 = Instant::now();
        let err = svc.polish_with(&cfg, Some("k"), "你好", None, 200).unwrap_err();
        let elapsed = t0.elapsed().as_millis();
        assert_eq!(err.reason, "timeout");
        assert!(elapsed < 800, "timeout should fire early, elapsed={elapsed}ms");
        assert_eq!(svc.last_snapshot().unwrap().reason, "timeout");
        let _ = handle.join();
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn deepseek_thinking_retry_and_cost() {
        let dir = tmp_dir();
        let svc = OnlineService::new(dir.clone());
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let handle = std::thread::spawn(move || {
            // 第一次：服务端不识别 thinking 字段
            let (mut s, _) = listener.accept().unwrap();
            let req1 = read_full_request(&mut s);
            assert!(req1.contains("thinking"));
            respond(&mut s, 400, r#"{"error":{"message":"unknown field: thinking"}}"#);
            // 第二次：去掉 thinking 后成功
            let (mut s2, _) = listener.accept().unwrap();
            let req2 = read_full_request(&mut s2);
            assert!(!req2.to_ascii_lowercase().contains("\"thinking\""));
            assert!(req2.to_ascii_lowercase().contains("authorization: bearer ds-key"));
            respond(&mut s2, 200, &chat_ok_body("明天开会。"));
        });
        let mut cfg = Config::default(); // deepseek 预设
        cfg.online_enabled = true;
        cfg.online_daily_limit = 5;
        let url = format!("http://127.0.0.1:{port}/chat/completions");
        let out = svc
            .polish_inner(&cfg, Some(&url), Some("ds-key"), "嗯，明天开会。", None, 3000)
            .unwrap();
        handle.join().unwrap();
        assert_eq!(out.text, "明天开会。");
        assert_eq!(out.provider, "deepseek");
        assert_eq!(out.model, "deepseek-flash");
        let cost = out.cost_yuan.expect("DeepSeek 预设计算费用");
        assert!(cost > 0.0, "cost={cost}");
        let snap = svc.usage_snapshot();
        assert_eq!(snap.calls, 1);
        assert!(snap.cost_yuan > 0.0);
        // custom 预设不计费用（已验证 cost None）
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn credential_manager_roundtrip() {
        let target = format!("Shunyu/test/{}", uuid::Uuid::new_v4().simple());
        let _ = delete_key_for(&target);
        // 1 = CRED_PERSIST_SESSION（仅当前登录会话，测试结束即清理）
        save_key_for(&target, 1, "  secret-key-123  ").unwrap();
        assert_eq!(load_key_for(&target).unwrap().as_deref(), Some("secret-key-123"));
        // 空串/空白 → 删除
        save_key_for(&target, 1, "   ").unwrap();
        assert_eq!(load_key_for(&target).unwrap(), None);
        // 再写入后显式删除
        save_key_for(&target, 1, "k2").unwrap();
        assert_eq!(load_key_for(&target).unwrap().as_deref(), Some("k2"));
        let _ = delete_key_for(&target);
        assert_eq!(load_key_for(&target).unwrap(), None);
    }
}
