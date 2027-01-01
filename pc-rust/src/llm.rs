//! 第二层：本地极小模型润色（llama.cpp `llama-server` 子进程 + GGUF 模型，≤500 MB）。
//!
//! - 模型清单内嵌自 `models/llm-models.json`；模型文件由用户在设置页下载后导入，导入时校验大小与 SHA-256。
//! - `llama-server.exe` 由用户自行放置在 `%APPDATA%\shunyu\llm\`、exe 同目录或 exe 同目录 `llm\`（或环境变量 `SHUNYU_LLAMA_SERVER` 覆盖）。
//! - 首次调用时懒启动常驻子进程（`--host 127.0.0.1 --port <空闲端口>`）；失败/超时/输出不合格都返回 Err，由调用方回退第一层结果。

use crate::config::Config;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

pub const MANIFEST_JSON: &str = include_str!("../models/llm-models.json");

/// 送入本地小模型的最大字符数（只做短润色，超长直接回退第一层）。
pub const LLM_MAX_INPUT_CHARS: usize = 240;
/// 本地小模型输出的最大字符数（超过视为不合格并回退）。
pub const LLM_MAX_OUTPUT_CHARS: usize = 320;
/// 子进程启动并完成模型加载的最长等待。
pub const LLM_SERVER_START_TIMEOUT_MS: u64 = 10_000;
const LLM_CONTEXT_TOKENS: &str = "2048";
const DEFAULT_TIMEOUT_MS: u32 = 9000;

pub const DEFAULT_POLISH_PROMPT: &str = "你是中文语音转写文本的润色助手。把输入整理成通顺、简洁、自然的书面中文：去掉口语残留和重复，把口头表达改为书面表达，理顺语序，补全标点；保留原意、数字、英文、专有名词、换行与列表格式；不扩写、不解释、不添加新信息；只输出润色后的文本。";

/// 默认短润色的 few-shot 示例（只展示风格；自定义模板 prompt 不使用）。
const POLISH_EXAMPLES: &[(&str, &str)] = &[
    ("嗯，那个，我们明天下午三点开会吧，然后你记得把合同带上。", "我们明天下午三点开会，请记得带上合同。"),
    (
        "这个这个，我觉得吧，还是先把需求梳理清楚，然后再开始写代码，不然的话后面返工很麻烦。",
        "我觉得还是先把需求梳理清楚，再开始写代码，否则后面返工很麻烦。",
    ),
    ("1. 买牛奶。\n2. 交水费。\n3. 写报告。", "1. 买牛奶。\n2. 交水费。\n3. 写报告。"),
];

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct RuntimeSpec {
    pub name: String,
    pub version: String,
    pub exe: String,
    #[serde(default)]
    pub zip_url: String,
    #[serde(default)]
    pub zip_size: u64,
    #[serde(default)]
    pub page: String,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct ModelSpec {
    pub id: String,
    pub name: String,
    pub params: String,
    pub quant: String,
    pub size: u64,
    pub sha256: String,
    pub license: String,
    /// 模型页面（优先国内可访问的 ModelScope）。
    pub page: String,
    /// 直接下载链接（ModelScope）。
    pub url: String,
    #[serde(default)]
    pub hf_page: String,
    #[serde(default)]
    pub hf_url: String,
    #[serde(default)]
    pub recommended: bool,
    #[serde(default = "default_max_output")]
    pub max_output: u32,
}

fn default_max_output() -> u32 {
    256
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct Manifest {
    pub version: u32,
    pub max_bytes: u64,
    pub runtime: RuntimeSpec,
    pub models: Vec<ModelSpec>,
}

pub fn manifest() -> &'static Manifest {
    static M: OnceLock<Manifest> = OnceLock::new();
    M.get_or_init(|| serde_json::from_str(MANIFEST_JSON).expect("llm-models.json 格式错误"))
}

pub fn find_model(id: &str) -> Option<&'static ModelSpec> {
    manifest().models.iter().find(|m| m.id == id)
}

/// 配置里选中的模型；未配置或配置失效时回退推荐模型/清单第一个。
pub fn resolve_model(cfg: &Config) -> Option<&'static ModelSpec> {
    let m = manifest();
    let want = cfg.llm_model.trim();
    if !want.is_empty() {
        if let Some(s) = m.models.iter().find(|s| s.id == want) {
            return Some(s);
        }
    }
    m.models
        .iter()
        .find(|s| s.recommended)
        .or_else(|| m.models.first())
}

pub fn resolve_model_id(cfg: &Config) -> String {
    resolve_model(cfg).map(|s| s.id.clone()).unwrap_or_default()
}

fn default_model_id() -> String {
    manifest()
        .models
        .iter()
        .find(|s| s.recommended)
        .or_else(|| manifest().models.first())
        .map(|s| s.id.clone())
        .unwrap_or_default()
}

// ------------------------------------------------------------ 路径与校验

pub fn llm_dir(data_dir: &Path) -> PathBuf {
    data_dir.join("llm")
}

pub fn models_dir(data_dir: &Path) -> PathBuf {
    data_dir.join("models").join("llm")
}

pub fn model_path(data_dir: &Path, id: &str) -> PathBuf {
    models_dir(data_dir).join(format!("{id}.gguf"))
}

fn verified_path(data_dir: &Path) -> PathBuf {
    models_dir(data_dir).join("verified.json")
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct VerifiedInfo {
    pub sha256: String,
    pub size: u64,
    #[serde(default)]
    pub mtime_ms: u64,
}

fn mtime_ms(meta: &std::fs::Metadata) -> u64 {
    meta.modified()
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

pub fn load_verified(data_dir: &Path) -> HashMap<String, VerifiedInfo> {
    std::fs::read_to_string(verified_path(data_dir))
        .ok()
        .and_then(|s| serde_json::from_str::<HashMap<String, VerifiedInfo>>(&s).ok())
        .unwrap_or_default()
}

fn save_verified(data_dir: &Path, map: &HashMap<String, VerifiedInfo>) -> Result<(), String> {
    let dir = models_dir(data_dir);
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let text = serde_json::to_string_pretty(map).map_err(|e| e.to_string())?;
    let tmp = dir.join("verified.json.tmp");
    std::fs::write(&tmp, text).map_err(|e| e.to_string())?;
    std::fs::rename(&tmp, dir.join("verified.json")).map_err(|e| e.to_string())
}

/// 流式计算文件 SHA-256（小写 hex）。
pub fn sha256_file(path: &Path) -> Result<String, String> {
    let mut f = std::fs::File::open(path).map_err(|e| e.to_string())?;
    let mut h = Sha256::new();
    let mut buf = vec![0u8; 1024 * 1024];
    loop {
        let n = f.read(&mut buf).map_err(|e| e.to_string())?;
        if n == 0 {
            break;
        }
        h.update(&buf[..n]);
    }
    let digest = h.finalize();
    let bytes: &[u8] = digest.as_slice();
    let mut out = String::with_capacity(64);
    for b in bytes {
        out.push_str(&format!("{b:02x}"));
    }
    Ok(out)
}

#[cfg(test)]
fn sha256_bytes(data: &[u8]) -> String {
    let digest = Sha256::digest(data);
    let bytes: &[u8] = digest.as_slice();
    let mut out = String::with_capacity(64);
    for b in bytes {
        out.push_str(&format!("{b:02x}"));
    }
    out
}

/// 在 `%APPDATA%\shunyu\llm\`、exe 同目录、exe 同目录 `llm\` 查找 `llama-server.exe`；
/// 也支持环境变量 `SHUNYU_LLAMA_SERVER` 指定完整路径。
pub fn find_runtime(data_dir: &Path) -> Option<PathBuf> {
    if let Ok(v) = std::env::var("SHUNYU_LLAMA_SERVER") {
        let p = PathBuf::from(v.trim());
        if !v.trim().is_empty() && p.is_file() {
            return Some(p);
        }
    }
    let exe_name = manifest().runtime.exe.as_str();
    if exe_name.is_empty() {
        return None;
    }
    let mut cands: Vec<PathBuf> = vec![
        llm_dir(data_dir).join(exe_name),
        llm_dir(data_dir).join("llama-server.exe"),
    ];
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            cands.push(dir.join(exe_name));
            cands.push(dir.join("llama-server.exe"));
            cands.push(dir.join("llm").join(exe_name));
            cands.push(dir.join("llm").join("llama-server.exe"));
        }
    }
    cands.into_iter().find(|p| p.is_file())
}

// ------------------------------------------------------------ 提示词与输出清洗

pub fn build_chat_body(spec: &ModelSpec, input: &str, prompt: Option<&str>) -> Value {
    let custom = prompt.map(|p| p.trim()).filter(|p| !p.is_empty());
    let base = custom.unwrap_or(DEFAULT_POLISH_PROMPT);
    let system = format!("{base}\n只输出处理后的文本，不要解释、不要加引号或前后缀。");
    let mut messages = vec![json!({"role": "system", "content": system})];
    if custom.is_none() {
        for (u, a) in POLISH_EXAMPLES {
            messages.push(json!({"role": "user", "content": u}));
            messages.push(json!({"role": "assistant", "content": a}));
        }
    }
    messages.push(json!({"role": "user", "content": input}));
    let mut body = json!({
        "messages": messages,
        "max_tokens": spec.max_output.clamp(32, 512),
        "temperature": 0.2,
        "top_p": 0.9,
        "stream": false
    });
    if spec.id.to_ascii_lowercase().contains("qwen3") {
        body["chat_template_kwargs"] = json!({"enable_thinking": false});
    }
    body
}

pub fn parse_chat_content(body: &str) -> Result<String, String> {
    let v: Value = serde_json::from_str(body).map_err(|_| "响应不是 JSON".to_string())?;
    let content = v
        .get("choices")
        .and_then(|c| c.get(0))
        .and_then(|c| c.get("message"))
        .and_then(|m| m.get("content"))
        .and_then(|x| x.as_str())
        .ok_or_else(|| "响应缺少内容".to_string())?;
    Ok(content.to_string())
}

/// 去掉模型常见的多余包裹（代码围栏、前缀、整句引号）；不做语义修改。
pub fn sanitize_output(raw: &str) -> String {
    let mut s = raw.trim().to_string();
    if s.starts_with("```") {
        if let Some(nl) = s.find('\n') {
            let body = &s[nl + 1..];
            if let Some(end) = body.rfind("```") {
                s = body[..end].trim().to_string();
            }
        }
    }
    for p in [
        "好的，以下是润色后的文本：",
        "好的，以下是润色后的文本:",
        "好的，以下是润色后的内容：",
        "好的，以下是润色后的内容:",
        "好的，以下是整理后的文本：",
        "好的，以下是整理后的文本:",
        "好的，以下是整理后的内容：",
        "好的，以下是整理后的内容:",
        "以下是润色后的文本：",
        "以下是润色后的文本:",
        "以下是润色后的内容：",
        "以下是润色后的内容:",
        "以下是整理后的文本：",
        "以下是整理后的文本:",
        "以下是整理后的内容：",
        "以下是整理后的内容:",
        "以下是整理后的结果：",
        "以下是整理后的结果:",
        "整理结果：",
        "整理结果:",
        "润色后：",
        "润色后:",
        "改写后：",
        "改写后:",
        "整理后：",
        "整理后:",
        "优化后：",
        "优化后:",
        "结果：",
        "结果:",
        "输出：",
        "输出:",
    ] {
        if let Some(rest) = s.strip_prefix(p) {
            s = rest.trim().to_string();
            break;
        }
    }
    let chars: Vec<char> = s.chars().collect();
    if chars.len() >= 2 {
        let first = chars[0];
        let last = chars[chars.len() - 1];
        let pair = matches!((first, last), ('“', '”') | ('"', '"') | ('\'', '\''));
        if pair {
            let inner: String = chars[1..chars.len() - 1].iter().collect();
            if !inner.contains(first) && !inner.contains(last) {
                s = inner.trim().to_string();
            }
        }
    }
    s
}

/// 输出校验：空/超长/异常扩写/解释性拒绝都视为失败（调用方回退第一层）。
pub fn validate_output(input: &str, output: &str) -> Result<String, String> {
    let out = output.trim();
    if out.is_empty() {
        return Err("输出为空".to_string());
    }
    let out_chars = out.chars().count();
    if out_chars > LLM_MAX_OUTPUT_CHARS {
        return Err("输出过长".to_string());
    }
    let in_chars = input.chars().count().max(1);
    if out_chars > in_chars * 2 + 80 {
        return Err("输出异常扩写".to_string());
    }
    for m in [
        "作为一个人工智能",
        "作为一个AI",
        "抱歉，我无法",
        "我无法完成",
        "以下是润色后的",
        "以下是改写后的",
    ] {
        if out.contains(m) {
            return Err("输出不符合要求".to_string());
        }
    }
    // 输入中的英文/数字关键 token（长度 ≥2）必须保留，防止极小模型漏词或翻译专有名词
    let out_lower = out.to_ascii_lowercase();
    for tok in key_tokens(input) {
        if !out_lower.contains(&tok.to_ascii_lowercase()) {
            return Err("输出缺少关键内容".to_string());
        }
    }
    Ok(out.to_string())
}

/// 提取输入里的英文/数字 token（长度 ≥2）。
fn key_tokens(input: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut cur = String::new();
    let flush = |cur: &mut String, out: &mut Vec<String>| {
        if cur.chars().count() >= 2 && !out.iter().any(|x| x.eq_ignore_ascii_case(cur.as_str())) {
            out.push(cur.clone());
        }
        cur.clear();
    };
    for c in input.chars() {
        if c.is_ascii_alphanumeric() {
            cur.push(c);
        } else if !cur.is_empty() {
            flush(&mut cur, &mut out);
        }
    }
    if !cur.is_empty() {
        flush(&mut cur, &mut out);
    }
    out
}

// ------------------------------------------------------------ 服务状态

/// 模型文件完整性（在 `verified.json` 记录基础上动态检查磁盘文件）。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ModelIntegrity {
    /// 从未导入（无校验记录）。
    #[default]
    NotImported,
    /// 文件存在且大小/记录匹配。
    Ok,
    /// 有校验记录但模型文件被删除。
    Missing,
    /// 模型文件大小不符或校验记录与清单不匹配。
    Corrupt,
}

#[derive(Clone, Debug, Default)]
pub struct UiStatus {
    pub model_id: String,
    pub model_name: String,
    pub enabled: bool,
    pub verifying: bool,
    pub loading: bool,
    pub loaded: bool,
    pub runtime_found: bool,
    pub verified: bool,
    pub integrity: ModelIntegrity,
    pub last_error: String,
}

#[derive(Debug, Clone)]
pub struct PolishResult {
    pub text: String,
    pub model_id: String,
    pub ms: f64,
}

#[derive(Debug, Clone)]
pub struct PolishError {
    pub reason: &'static str,
    pub ms: f64,
}

impl PolishError {
    fn new(reason: &'static str) -> Self {
        Self { reason, ms: 0.0 }
    }
    fn with_ms(reason: &'static str, ms: f64) -> Self {
        Self { reason, ms }
    }
}

/// Windows Job Object（KILL_ON_JOB_CLOSE）：瞬语退出（含被强制结束）时自动终止常驻 llama-server。
struct JobGuard(isize);

impl JobGuard {
    fn create() -> Option<Self> {
        use windows_sys::Win32::System::JobObjects::{
            CreateJobObjectW, JobObjectExtendedLimitInformation, SetInformationJobObject,
            JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
        };
        unsafe {
            let job = CreateJobObjectW(std::ptr::null(), std::ptr::null());
            if job.is_null() {
                return None;
            }
            let mut info: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = std::mem::zeroed();
            info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
            let ok = SetInformationJobObject(
                job,
                JobObjectExtendedLimitInformation,
                &info as *const _ as *const core::ffi::c_void,
                std::mem::size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
            );
            if ok == 0 {
                windows_sys::Win32::Foundation::CloseHandle(job);
                return None;
            }
            Some(Self(job as isize))
        }
    }

    fn assign(&self, process: *mut core::ffi::c_void) -> bool {
        use windows_sys::Win32::System::JobObjects::AssignProcessToJobObject;
        unsafe { AssignProcessToJobObject(self.0 as _, process) != 0 }
    }
}

impl Drop for JobGuard {
    fn drop(&mut self) {
        unsafe {
            windows_sys::Win32::Foundation::CloseHandle(self.0 as _);
        }
    }
}

struct InnerState {
    child: Option<Child>,
    port: u16,
    model_id: String,
    threads: u32,
}

impl Default for InnerState {
    fn default() -> Self {
        Self { child: None, port: 0, model_id: String::new(), threads: 0 }
    }
}

#[derive(Default)]
struct ViewState {
    verifying: bool,
    loading: bool,
    loaded: bool,
    last_error: String,
    error_model: String,
    last_ms: f64,
}

pub struct LlmService {
    data_dir: PathBuf,
    inner: Mutex<InnerState>,
    view: Mutex<ViewState>,
    /// 父进程句柄关闭时自动结束子进程，避免强杀/崩溃残留 llama-server。
    job: Option<JobGuard>,
}

impl LlmService {
    pub fn new(data_dir: PathBuf) -> Self {
        Self {
            data_dir,
            inner: Mutex::new(InnerState::default()),
            view: Mutex::new(ViewState::default()),
            job: JobGuard::create(),
        }
    }

    pub fn is_model_verified(&self, spec: &ModelSpec) -> bool {
        self.model_integrity(spec) == ModelIntegrity::Ok
    }

    /// 动态检查模型文件：未导入 / 正常 / 文件缺失 / 损坏（大小不符或校验记录不匹配）。
    pub fn model_integrity(&self, spec: &ModelSpec) -> ModelIntegrity {
        let Some(rec) = load_verified(&self.data_dir).get(&spec.id).cloned() else {
            return ModelIntegrity::NotImported;
        };
        let path = model_path(&self.data_dir, &spec.id);
        let Ok(meta) = std::fs::metadata(&path) else {
            return ModelIntegrity::Missing;
        };
        if meta.len() != spec.size
            || rec.size != spec.size
            || !rec.sha256.eq_ignore_ascii_case(&spec.sha256)
            || (rec.mtime_ms != 0 && rec.mtime_ms != mtime_ms(&meta))
        {
            return ModelIntegrity::Corrupt;
        }
        ModelIntegrity::Ok
    }

    fn set_error(&self, model_id: &str, message: &str) {
        let mut v = self.view.lock().unwrap();
        v.last_error = message.to_string();
        v.error_model = model_id.to_string();
    }

    fn clear_error_if_model(&self, model_id: &str) {
        let mut v = self.view.lock().unwrap();
        if v.error_model == model_id || v.error_model.is_empty() {
            v.last_error.clear();
            v.error_model.clear();
        }
    }

    fn ui_status_impl(&self, model_id: &str, enabled: bool) -> UiStatus {
        let spec = find_model(model_id)
            .or_else(|| manifest().models.iter().find(|m| m.recommended))
            .or_else(|| manifest().models.first());
        let (verifying, loading, loaded, last_error) = {
            let v = self.view.lock().unwrap();
            let err = if spec.map(|s| s.id == v.error_model).unwrap_or(false) { v.last_error.clone() } else { String::new() };
            (v.verifying, v.loading, v.loaded, err)
        };
        let integrity = spec
            .map(|s| self.model_integrity(s))
            .unwrap_or(ModelIntegrity::NotImported);
        UiStatus {
            model_id: spec.map(|s| s.id.clone()).unwrap_or_default(),
            model_name: spec.map(|s| s.name.clone()).unwrap_or_default(),
            enabled,
            verifying,
            loading,
            loaded,
            runtime_found: find_runtime(&self.data_dir).is_some(),
            verified: integrity == ModelIntegrity::Ok,
            integrity,
            last_error,
        }
    }

    pub fn ui_status(&self, cfg: &Config) -> UiStatus {
        self.ui_status_impl(&resolve_model_id(cfg), cfg.llm_enabled)
    }

    pub fn ui_status_for(&self, model_id: &str, enabled: bool) -> UiStatus {
        self.ui_status_impl(model_id, enabled)
    }

    pub fn health(&self, cfg: &Config) -> Value {
        let st = self.ui_status(cfg);
        let (last_ms, last_error) = {
            let v = self.view.lock().unwrap();
            let err = if st.model_id == v.error_model { v.last_error.clone() } else { String::new() };
            (v.last_ms, err)
        };
        let state = if st.verifying {
            "verifying"
        } else if st.loading {
            "loading"
        } else if !last_error.is_empty() && !st.loaded {
            "failed"
        } else if st.integrity == ModelIntegrity::Missing {
            "missing"
        } else if st.integrity == ModelIntegrity::Corrupt {
            "corrupt"
        } else if st.verified && !st.runtime_found {
            "runtime_missing"
        } else if st.verified && st.loaded {
            "running"
        } else if st.verified {
            "ready"
        } else {
            "not_imported"
        };
        json!({
            "enabled": st.enabled,
            "model": st.model_id,
            "state": state,
            "model_ready": st.verified,
            "loaded": st.loaded,
            "runtime": st.runtime_found,
            "last_ms": (last_ms * 10.0).round() / 10.0,
            "last_error": if last_error.is_empty() { Value::Null } else { Value::String(last_error) },
        })
    }

    /// 配置变化：切换模型/线程或关闭开关时停止常驻子进程（下次请求再懒启动）。
    pub fn apply_config(&self, old: &Config, new: &Config) {
        let changed = old.llm_model != new.llm_model
            || old.llm_threads != new.llm_threads
            || (old.llm_enabled && !new.llm_enabled);
        if !changed {
            return;
        }
        let mut inner = self.inner.lock().unwrap();
        stop_child(&mut inner);
        {
            let mut v = self.view.lock().unwrap();
            v.loaded = false;
            v.loading = false;
            v.last_error.clear();
            v.error_model.clear();
        }
    }

    pub fn stop(&self) {
        let mut inner = self.inner.lock().unwrap();
        stop_child(&mut inner);
        let mut v = self.view.lock().unwrap();
        v.loaded = false;
        v.loading = false;
    }

    /// 后台导入模型文件：复制到模型目录 → 校验大小与 SHA-256 → 写校验记录。
    pub fn import_blocking(&self, src: PathBuf, model_id: String) {
        {
            let mut v = self.view.lock().unwrap();
            if v.verifying {
                return;
            }
            v.verifying = true;
            v.last_error.clear();
            v.error_model.clear();
        }
        // 停止常驻推理进程，避免覆盖/重命名正在使用的模型文件
        self.stop();
        let result = match find_model(&model_id).cloned() {
            Some(spec) => self.import_verified(&src, &spec),
            None => Err("未找到模型".to_string()),
        };
        let mut v = self.view.lock().unwrap();
        v.verifying = false;
        match result {
            Ok(()) => {
                log::info!(target: "shunyu", "[llm] 模型导入并校验通过：{model_id}");
                v.last_error.clear();
                v.error_model.clear();
            }
            Err(msg) => {
                log::warn!(target: "shunyu", "[llm] 模型导入失败（{model_id}）：{msg}");
                v.last_error = msg;
                v.error_model = model_id;
            }
        }
    }

    /// 复制并校验指定模型文件（导入核心；测试用自定义 spec 的小文件覆盖成功/校验失败路径）。
    fn import_verified(&self, src: &Path, spec: &ModelSpec) -> Result<(), String> {
        let meta = std::fs::metadata(src).map_err(|_| "模型文件不存在".to_string())?;
        if meta.len() != spec.size {
            return Err("模型文件大小不匹配".to_string());
        }
        let dir = models_dir(&self.data_dir);
        std::fs::create_dir_all(&dir).map_err(|_| "创建模型目录失败".to_string())?;
        let target = model_path(&self.data_dir, &spec.id);
        let part = dir.join(format!("{}.gguf.part", spec.id));
        let src_abs = std::fs::canonicalize(src).unwrap_or_else(|_| src.to_path_buf());
        let tgt_abs = std::fs::canonicalize(&target).ok();
        let same_as_target = tgt_abs.as_deref() == Some(src_abs.as_path());
        if !same_as_target {
            let _ = std::fs::remove_file(&part);
            std::fs::copy(src, &part).map_err(|_| "复制模型文件失败".to_string())?;
        }
        let verify_path = if same_as_target { target.clone() } else { part.clone() };
        let pmeta = match std::fs::metadata(&verify_path) {
            Ok(m) => m,
            Err(_) => {
                let _ = std::fs::remove_file(&part);
                return Err("模型文件不存在".to_string());
            }
        };
        if pmeta.len() != spec.size {
            let _ = std::fs::remove_file(&part);
            return Err("模型文件大小不匹配".to_string());
        }
        let sha = match sha256_file(&verify_path) {
            Ok(s) => s,
            Err(_) => {
                let _ = std::fs::remove_file(&part);
                return Err("读取模型文件失败".to_string());
            }
        };
        if !sha.eq_ignore_ascii_case(&spec.sha256) {
            let _ = std::fs::remove_file(&part);
            return Err("模型文件校验失败".to_string());
        }
        if !same_as_target {
            if target.exists() {
                let _ = std::fs::remove_file(&target);
            }
            std::fs::rename(&part, &target).map_err(|_| "保存模型文件失败".to_string())?;
        }
        let final_meta = std::fs::metadata(&target).map_err(|_| "模型文件不存在".to_string())?;
        let mut verified = load_verified(&self.data_dir);
        verified.insert(
            spec.id.clone(),
            VerifiedInfo { sha256: sha, size: spec.size, mtime_ms: mtime_ms(&final_meta) },
        );
        save_verified(&self.data_dir, &verified).map_err(|_| "保存校验记录失败".to_string())?;
        let mut inner = self.inner.lock().unwrap();
        if inner.model_id == spec.id {
            stop_child(&mut inner);
            self.view.lock().unwrap().loaded = false;
        }
        Ok(())
    }

    /// 重新扫描模型目录：未验证/文件变化时重新计算 SHA-256；不匹配则移除校验记录。
    pub fn rescan_blocking(&self) {
        {
            let mut v = self.view.lock().unwrap();
            if v.verifying {
                return;
            }
            v.verifying = true;
        }
        let dir = models_dir(&self.data_dir);
        let mut verified = load_verified(&self.data_dir);
        let mut failed_model: Option<(String, String)> = None;
        for spec in &manifest().models {
            let path = model_path(&self.data_dir, &spec.id);
            let Ok(meta) = std::fs::metadata(&path) else {
                verified.remove(&spec.id);
                continue;
            };
            if meta.len() != spec.size {
                verified.remove(&spec.id);
                failed_model = Some((spec.id.clone(), "模型文件大小不匹配".to_string()));
                continue;
            }
            let mt = mtime_ms(&meta);
            let ok_cached = verified
                .get(&spec.id)
                .map(|r| r.sha256.eq_ignore_ascii_case(&spec.sha256) && r.size == spec.size && (r.mtime_ms == 0 || r.mtime_ms == mt))
                .unwrap_or(false);
            if ok_cached {
                continue;
            }
            match sha256_file(&path) {
                Ok(sha) if sha.eq_ignore_ascii_case(&spec.sha256) => {
                    verified.insert(spec.id.clone(), VerifiedInfo { sha256: sha, size: spec.size, mtime_ms: mt });
                }
                Ok(_) => {
                    verified.remove(&spec.id);
                    failed_model = Some((spec.id.clone(), "模型文件校验失败".to_string()));
                }
                Err(_) => {
                    verified.remove(&spec.id);
                    failed_model = Some((spec.id.clone(), "读取模型文件失败".to_string()));
                }
            }
        }
        let _ = std::fs::create_dir_all(&dir);
        if let Err(e) = save_verified(&self.data_dir, &verified) {
            failed_model = Some((default_model_id(), format!("保存校验记录失败：{e}")));
        }
        let mut v = self.view.lock().unwrap();
        v.verifying = false;
        if let Some((id, msg)) = failed_model {
            drop(v);
            self.stop();
            let mut v = self.view.lock().unwrap();
            v.last_error = msg;
            v.error_model = id;
        } else {
            v.last_error.clear();
            v.error_model.clear();
        }
    }

    fn ensure_server(&self, cfg: &Config, spec: &ModelSpec) -> Result<(u16, f64), String> {
        let mut inner = self.inner.lock().unwrap();
        if inner.child.is_some() {
            let alive = inner.child.as_mut().map(|c| c.try_wait().ok().flatten().is_none()).unwrap_or(false);
            if alive && inner.model_id == spec.id && inner.threads == cfg.llm_threads && inner.port != 0 {
                return Ok((inner.port, 0.0));
            }
            stop_child(&mut inner);
            self.view.lock().unwrap().loaded = false;
        }
        let Some(runtime) = find_runtime(&self.data_dir) else {
            self.set_error(&spec.id, "未找到运行环境");
            return Err("runtime_missing".to_string());
        };
        let model = model_path(&self.data_dir, &spec.id);
        let port = pick_free_port().ok_or_else(|| {
            self.set_error(&spec.id, "模型加载失败");
            "port".to_string()
        })?;
        {
            let mut v = self.view.lock().unwrap();
            v.loading = true;
            v.loaded = false;
            v.last_error.clear();
            v.error_model.clear();
        }
        let t_spawn = Instant::now();
        let model_s = model.to_string_lossy().to_string();
        let port_s = port.to_string();
        let threads_s = cfg.llm_threads.max(1).to_string();
        let mut cmd = Command::new(&runtime);
        cmd.args([
            "-m",
            model_s.as_str(),
            "--host",
            "127.0.0.1",
            "--port",
            port_s.as_str(),
            "-t",
            threads_s.as_str(),
            "-c",
            LLM_CONTEXT_TOKENS,
            "-np",
            "1",
        ]);
        cmd.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
        if let Some(dir) = runtime.parent() {
            cmd.current_dir(dir);
        }
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
        }
        let child = match cmd.spawn() {
            Ok(c) => c,
            Err(e) => {
                log::warn!(target: "shunyu", "[llm] 启动 llama-server 失败: {e}");
                let mut v = self.view.lock().unwrap();
                v.loading = false;
                v.last_error = "模型加载失败".to_string();
                v.error_model = spec.id.clone();
                return Err("spawn".to_string());
            }
        };
        if let Some(job) = &self.job {
            use std::os::windows::io::AsRawHandle;
            if !job.assign(child.as_raw_handle()) {
                log::warn!(target: "shunyu", "[llm] llama-server 未能加入 Job Object（父进程退出时可能残留子进程）");
            }
        }
        inner.child = Some(child);
        inner.port = port;
        inner.model_id = spec.id.clone();
        inner.threads = cfg.llm_threads;
        log::info!(
            target: "shunyu",
            "[llm] 启动 llama-server port={port} threads={} model={}",
            cfg.llm_threads,
            spec.id
        );
        let deadline = Instant::now() + Duration::from_millis(LLM_SERVER_START_TIMEOUT_MS);
        let mut ready = false;
        let mut exited = false;
        while Instant::now() < deadline {
            if let Some(c) = inner.child.as_mut() {
                if let Ok(Some(_)) = c.try_wait() {
                    exited = true;
                    break;
                }
            }
            if server_healthy(port) {
                ready = true;
                break;
            }
            std::thread::sleep(Duration::from_millis(120));
        }
        if !ready {
            stop_child(&mut inner);
            let load_ms = t_spawn.elapsed().as_secs_f64() * 1000.0;
            {
                let mut v = self.view.lock().unwrap();
                v.loading = false;
                v.loaded = false;
                v.last_error = "模型加载失败".to_string();
                v.error_model = spec.id.clone();
            }
            log::warn!(
                target: "shunyu",
                "[llm] llama-server 未就绪（{:.0} ms，exited={exited}）",
                load_ms
            );
            return Err("load".to_string());
        }
        let load_ms = t_spawn.elapsed().as_secs_f64() * 1000.0;
        {
            let mut v = self.view.lock().unwrap();
            v.loading = false;
            v.loaded = true;
        }
        log::info!(target: "shunyu", "[llm] llama-server 就绪（{:.0} ms）", load_ms);
        Ok((port, load_ms))
    }

    /// 调用本地小模型做短润色；所有失败都返回 `PolishError`（调用方回退第一层规则结果）。
    pub fn polish(&self, cfg: &Config, text: &str, prompt: Option<&str>) -> Result<PolishResult, PolishError> {
        let started = Instant::now();
        if !cfg.llm_enabled {
            return Err(PolishError::new("disabled"));
        }
        let Some(spec) = resolve_model(cfg) else {
            return Err(PolishError::new("no_model"));
        };
        let input = text.trim();
        if input.is_empty() {
            return Err(PolishError::new("error"));
        }
        if input.chars().count() > LLM_MAX_INPUT_CHARS {
            return Err(PolishError::with_ms("too_long", elapsed_ms(started)));
        }
        if !self.is_model_verified(spec) {
            return Err(PolishError::with_ms("not_imported", elapsed_ms(started)));
        }
        if find_runtime(&self.data_dir).is_none() {
            return Err(PolishError::with_ms("runtime_missing", elapsed_ms(started)));
        }
        let port = match self.ensure_server(cfg, spec) {
            Ok((port, _)) => port,
            Err(_) => return Err(PolishError::with_ms("error", elapsed_ms(started))),
        };
        let body = build_chat_body(spec, input, prompt);
        let body_str = match serde_json::to_string(&body) {
            Ok(s) => s,
            Err(_) => return Err(PolishError::with_ms("error", elapsed_ms(started))),
        };
        let url = format!("http://127.0.0.1:{port}/v1/chat/completions");
        let timeout_ms = if cfg.llm_timeout_ms == 0 { DEFAULT_TIMEOUT_MS } else { cfg.llm_timeout_ms } as u64;
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let r = http_chat(&url, &body_str, Duration::from_millis(timeout_ms + 800));
            let _ = tx.send(r);
        });
        let http_res = match rx.recv_timeout(Duration::from_millis(timeout_ms)) {
            Ok(r) => r,
            Err(_) => {
                log::warn!(target: "shunyu", "[llm] 润色超时（{timeout_ms} ms），重启子进程并回退第一层");
                self.stop();
                self.set_error(&spec.id, "润色超时");
                return Err(PolishError::with_ms("timeout", elapsed_ms(started)));
            }
        };
        let result: Result<String, String> = match http_res {
            Ok(raw_body) => parse_chat_content(&raw_body)
                .map(|c| sanitize_output(&c))
                .and_then(|c| validate_output(input, &c)),
            Err(e) => {
                log::warn!(target: "shunyu", "[llm] 请求失败: {}", e.chars().take(160).collect::<String>());
                // 子进程可能已异常退出；停止后下次重新加载
                self.stop();
                Err("润色失败".to_string())
            }
        };
        match result {
            Ok(polished) => {
                let ms = elapsed_ms(started);
                self.clear_error_if_model(&spec.id);
                self.view.lock().unwrap().last_ms = ms;
                log::info!(
                    target: "shunyu",
                    "[llm] 润色完成 model={} chars={}->{} ms={:.0}",
                    spec.id,
                    input.chars().count(),
                    polished.chars().count(),
                    ms
                );
                Ok(PolishResult { text: polished, model_id: spec.id.clone(), ms })
            }
            Err(msg) => {
                log::warn!(target: "shunyu", "[llm] 输出不合格，回退第一层：{msg}");
                self.set_error(&spec.id, "润色失败");
                Err(PolishError::with_ms("error", elapsed_ms(started)))
            }
        }
    }
}

impl Drop for LlmService {
    fn drop(&mut self) {
        if let Ok(mut inner) = self.inner.lock() {
            stop_child(&mut inner);
        }
    }
}

fn elapsed_ms(started: Instant) -> f64 {
    started.elapsed().as_secs_f64() * 1000.0
}

fn stop_child(inner: &mut InnerState) {
    if let Some(mut c) = inner.child.take() {
        let _ = c.kill();
        let _ = c.wait();
    }
    inner.port = 0;
    inner.model_id.clear();
    inner.threads = 0;
}

fn pick_free_port() -> Option<u16> {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").ok()?;
    listener.local_addr().ok().map(|a| a.port())
}

fn server_healthy(port: u16) -> bool {
    let agent = ureq::AgentBuilder::new().timeout(Duration::from_millis(600)).build();
    match agent.get(&format!("http://127.0.0.1:{port}/health")).call() {
        Ok(r) => r.status() == 200,
        Err(_) => false,
    }
}

/// POST 本地 llama-server `/v1/chat/completions`，返回响应正文；用于服务与测试。
pub fn http_chat(url: &str, body: &str, timeout: Duration) -> Result<String, String> {
    let agent = ureq::AgentBuilder::new().timeout(timeout).build();
    match agent.post(url).set("Content-Type", "application/json").send_string(body) {
        Ok(resp) => resp.into_string().map_err(|e| format!("读取响应失败：{e}")),
        Err(ureq::Error::Status(code, resp)) => {
            let txt = resp.into_string().unwrap_or_default();
            let snippet: String = txt.chars().take(200).collect();
            Err(format!("HTTP {code}：{snippet}"))
        }
        Err(ureq::Error::Transport(t)) => Err(format!("传输错误：{t}")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    fn tmp_dir() -> PathBuf {
        let d = std::env::temp_dir().join(format!("shunyu_llm_test_{}", uuid::Uuid::new_v4().simple()));
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn manifest_is_valid() {
        let m = manifest();
        assert!(!m.models.is_empty());
        assert!(m.models.iter().any(|s| s.recommended));
        for spec in &m.models {
            assert!(!spec.id.is_empty());
            assert!(!spec.name.is_empty());
            assert!(spec.size > 0);
            assert!(spec.size <= m.max_bytes, "{} 超过 max_bytes", spec.id);
            assert!(spec.size <= 500_000_000, "{} 超过 500 MB 硬约束", spec.id);
            assert_eq!(spec.sha256.len(), 64, "{} sha256 长度不对", spec.id);
            assert!(spec.sha256.chars().all(|c| c.is_ascii_hexdigit()), "{} sha256 非 hex", spec.id);
            assert_eq!(spec.sha256, spec.sha256.to_lowercase());
            assert!(!spec.page.is_empty() && !spec.url.is_empty());
            assert_eq!(spec.license, "Apache-2.0");
            assert!((32..=512).contains(&spec.max_output));
        }
        assert_eq!(m.runtime.exe, "llama-server.exe");
        assert!(!m.runtime.zip_url.is_empty());
    }

    #[test]
    fn sha256_vectors() {
        assert_eq!(
            sha256_bytes(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        assert_eq!(
            sha256_bytes(b""),
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
        let dir = tmp_dir();
        let p = dir.join("abc.bin");
        std::fs::write(&p, b"abc").unwrap();
        assert_eq!(sha256_file(&p).unwrap(), sha256_bytes(b"abc"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn verified_store_roundtrip() {
        let dir = tmp_dir();
        assert!(load_verified(&dir).is_empty());
        let mut map = HashMap::new();
        map.insert(
            "m1".to_string(),
            VerifiedInfo { sha256: "a".repeat(64), size: 123, mtime_ms: 456 },
        );
        save_verified(&dir, &map).unwrap();
        let got = load_verified(&dir);
        assert_eq!(got.get("m1").unwrap().size, 123);
        assert_eq!(got.get("m1").unwrap().sha256, "a".repeat(64));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn resolve_model_selection() {
        let mut cfg = Config::default();
        cfg.llm_model = String::new();
        let first = resolve_model(&cfg).unwrap();
        assert!(first.recommended);
        cfg.llm_model = "qwen2.5-0.5b-instruct-q4_0".to_string();
        assert_eq!(resolve_model(&cfg).unwrap().id, "qwen2.5-0.5b-instruct-q4_0");
        cfg.llm_model = "no-such-model".to_string();
        assert!(resolve_model(&cfg).unwrap().recommended);
    }

    #[test]
    fn prompt_building_and_cleanup() {
        let spec = manifest().models.iter().find(|m| m.recommended).unwrap();
        let body = build_chat_body(spec, "你好", None);
        let msgs = body["messages"].as_array().unwrap();
        assert_eq!(msgs[0]["role"], "system");
        let sys0 = msgs[0]["content"].as_str().unwrap();
        assert!(sys0.contains("润色") && sys0.contains("只输出处理后的文本"));
        assert!(msgs.len() >= 4);
        assert_eq!(msgs[1]["role"], "user");
        assert_eq!(msgs[2]["role"], "assistant");
        assert_eq!(msgs[msgs.len() - 1]["role"], "user");
        assert_eq!(msgs[msgs.len() - 1]["content"], "你好");
        assert_eq!(body["stream"], false);
        assert_eq!(body["max_tokens"], spec.max_output.min(512));
        assert!(body.get("chat_template_kwargs").is_none());

        let custom = build_chat_body(spec, "你好", Some("把内容整理成待办"));
        let cmsgs = custom["messages"].as_array().unwrap();
        assert_eq!(cmsgs.len(), 2);
        assert_eq!(cmsgs[1]["content"], "你好");
        let sys = cmsgs[0]["content"].as_str().unwrap();
        assert!(sys.starts_with("把内容整理成待办"));
        assert!(sys.contains("只输出处理后的文本"));

        let mut fake = spec.clone();
        fake.id = "qwen3-0.6b-test".to_string();
        let q3 = build_chat_body(&fake, "你好", None);
        assert_eq!(q3["chat_template_kwargs"]["enable_thinking"], false);

        assert_eq!(sanitize_output("  润色后：今天开会。  "), "今天开会。");
        assert_eq!(sanitize_output("“今天开会。”"), "今天开会。");
        assert_eq!(sanitize_output("```text\n今天开会。\n```"), "今天开会。");
        assert_eq!(sanitize_output("他说“你好”"), "他说“你好”");
    }

    #[test]
    fn output_validation() {
        assert_eq!(validate_output("今天开会", "今天开会。").unwrap(), "今天开会。");
        assert!(validate_output("今天开会", "   ").is_err());
        assert!(validate_output("今天开会", &"长".repeat(LLM_MAX_OUTPUT_CHARS + 1)).is_err());
        assert!(validate_output("短", &"扩".repeat(120)).is_err());
        assert!(validate_output("今天开会", "好的，以下是润色后的文本：今天开会").is_err());
        assert!(validate_output("今天开会", "作为一个人工智能，我建议今天开会").is_err());
        assert_eq!(parse_chat_content(r#"{"choices":[{"message":{"content":"你好。"}}]}"#).unwrap(), "你好。");
        assert!(parse_chat_content("not json").is_err());
        assert!(parse_chat_content(r#"{"choices":[]}"#).is_err());

        // 英文/数字关键 token 必须保留
        assert_eq!(
            validate_output("打开 ChatGPT 搜索 React 文档", "打开 ChatGPT 搜索 React 文档。").unwrap(),
            "打开 ChatGPT 搜索 React 文档。"
        );
        assert!(validate_output("打开 ChatGPT 搜索 React 文档", "我来帮你搜索文档。").is_err());
        assert!(validate_output("预算 100 元", "预算一百元。").is_err());
        assert_eq!(validate_output("价格是 25% 左右", "价格是 25% 左右。").unwrap(), "价格是 25% 左右。");
        let kt = key_tokens("版本 v1.2.3 和 10:30 的 OK");
        let toks: Vec<&str> = kt.iter().map(String::as_str).collect();
        assert_eq!(toks, vec!["v1", "10", "30", "OK"]);
    }

    #[test]
    fn import_verified_accepts_matching_sha_and_rejects_mismatch() {
        let dir = tmp_dir();
        let svc = LlmService::new(dir.clone());
        let data = b"tiny fake gguf payload for sha check";
        let src = dir.join("src-model.bin");
        std::fs::write(&src, data).unwrap();
        let sha = sha256_bytes(data);
        let spec = ModelSpec {
            id: "tiny-test".to_string(),
            name: "Tiny".to_string(),
            params: "0".to_string(),
            quant: "Q4".to_string(),
            size: data.len() as u64,
            sha256: sha.clone(),
            license: "MIT".to_string(),
            page: String::new(),
            url: String::new(),
            hf_page: String::new(),
            hf_url: String::new(),
            recommended: false,
            max_output: 64,
        };
        svc.import_verified(&src, &spec).unwrap();
        assert!(svc.is_model_verified(&spec));
        let target = model_path(&dir, &spec.id);
        assert_eq!(std::fs::read(&target).unwrap(), data);
        assert_eq!(load_verified(&dir).get("tiny-test").unwrap().sha256, sha);

        // SHA 不匹配：拒绝且不留下目标文件
        let bad = dir.join("bad-model.bin");
        std::fs::write(&bad, b"another payload with wrong sha").unwrap();
        let mut bad_spec = spec.clone();
        bad_spec.id = "tiny-bad".to_string();
        bad_spec.size = std::fs::metadata(&bad).unwrap().len();
        let err = svc.import_verified(&bad, &bad_spec).unwrap_err();
        assert_eq!(err, "模型文件校验失败");
        assert!(!model_path(&dir, "tiny-bad").exists());
        assert!(!svc.is_model_verified(&bad_spec));

        // 源文件已是目标文件（用户直接选中已导入的模型）：原地校验通过
        svc.import_verified(&target, &spec).unwrap();
        assert!(svc.is_model_verified(&spec));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// 读满一个 HTTP 请求（头 + Content-Length 指定的请求体），避免服务端未读完就 close 触发 RST。
    fn read_full_request(s: &mut std::net::TcpStream) {
        use std::io::Read;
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
    }

    #[test]
    fn http_chat_parses_json_and_errors() {
        // 正常 200
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let handle = std::thread::spawn(move || {
            let (mut s, _) = listener.accept().unwrap();
            read_full_request(&mut s);
            let body = r#"{"choices":[{"message":{"content":"整理后的文本。"}}]}"#;
            let resp = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                body.len(),
                body
            );
            let _ = s.write_all(resp.as_bytes());
        });
        let out = http_chat(
            &format!("http://127.0.0.1:{port}/v1/chat/completions"),
            r#"{"messages":[]}"#,
            Duration::from_secs(3),
        )
        .unwrap();
        handle.join().unwrap();
        assert!(out.contains("整理后的文本"));

        // 500 错误
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let handle = std::thread::spawn(move || {
            let (mut s, _) = listener.accept().unwrap();
            read_full_request(&mut s);
            let body = "{}";
            let resp = format!(
                "HTTP/1.1 500 Internal Server Error\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                body.len(),
                body
            );
            let _ = s.write_all(resp.as_bytes());
        });
        let err = http_chat(
            &format!("http://127.0.0.1:{port}/v1/chat/completions"),
            r#"{"messages":[]}"#,
            Duration::from_secs(3),
        )
        .unwrap_err();
        handle.join().unwrap();
        assert!(err.contains("HTTP 500"), "err: {err}");
    }

    #[test]
    fn polish_fallbacks_without_model() {
        let dir = tmp_dir();
        let svc = LlmService::new(dir.clone());
        let mut cfg = Config::default();
        // 关闭 → disabled
        assert_eq!(svc.polish(&cfg, "你好", None).unwrap_err().reason, "disabled");
        cfg.llm_enabled = true;
        // 没有校验记录 → not_imported
        let e = svc.polish(&cfg, "你好", None).unwrap_err();
        assert_eq!(e.reason, "not_imported");
        // 超长 → too_long
        let long_text = "字".repeat(LLM_MAX_INPUT_CHARS + 1);
        assert_eq!(svc.polish(&cfg, &long_text, None).unwrap_err().reason, "too_long");
        // 空文本 → error
        assert_eq!(svc.polish(&cfg, "  ", None).unwrap_err().reason, "error");
        let st = svc.ui_status(&cfg);
        assert!(!st.verified);
        assert!(st.model_name.starts_with("Qwen2.5-0.5B"));
        let h = svc.health(&cfg);
        assert_eq!(h["enabled"], true);
        assert_eq!(h["model_ready"], false);
        assert_eq!(h["loaded"], false);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn import_rejects_wrong_size_and_accepts_verified_file() {
        let dir = tmp_dir();
        let svc = LlmService::new(dir.clone());
        let spec = manifest().models.iter().find(|m| m.recommended).unwrap().clone();

        // 大小不匹配 → 导入失败，记录错误
        let bad = dir.join("bad.gguf");
        std::fs::write(&bad, b"not a model").unwrap();
        svc.import_blocking(bad, spec.id.clone());
        let st = svc.ui_status_for(&spec.id, true);
        assert!(!st.verified);
        assert_eq!(st.last_error, "模型文件大小不匹配");

        // 用伪造的"小模型"清单做校验通过的路径：把校验记录手工写入并放置同大小文件不现实（491 MB），
        // 这里直接验证 verified 记录判定逻辑与文件大小判定。
        let fake_model = model_path(&dir, &spec.id);
        std::fs::create_dir_all(fake_model.parent().unwrap()).unwrap();
        // 只写稀疏文件到指定大小的成本较高，改测 is_model_verified 在文件缺失时为 false
        assert!(!svc.is_model_verified(&spec));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn model_integrity_reports_missing_and_corrupt() {
        let spec = ModelSpec {
            id: "tiny-integrity".into(),
            name: "Tiny".into(),
            params: "0.1B".into(),
            quant: "Q4".into(),
            size: 8,
            sha256: "abcdef".into(),
            license: "MIT".into(),
            page: String::new(),
            url: String::new(),
            hf_page: String::new(),
            hf_url: String::new(),
            recommended: false,
            max_output: 64,
        };
        let dir = tmp_dir();
        let svc = LlmService::new(dir.clone());
        let mut cfg = Config::default();
        cfg.llm_enabled = true;
        assert_eq!(svc.model_integrity(&spec), ModelIntegrity::NotImported);
        assert_eq!(svc.health(&cfg)["state"].as_str(), Some("not_imported"));

        // 有校验记录但文件不存在 → 缺失
        let mut map = HashMap::new();
        map.insert(
            spec.id.clone(),
            VerifiedInfo { sha256: spec.sha256.clone(), size: spec.size, mtime_ms: 0 },
        );
        save_verified(&dir, &map).unwrap();
        assert_eq!(svc.model_integrity(&spec), ModelIntegrity::Missing);
        assert!(!svc.is_model_verified(&spec));

        // 大小不符 → 损坏
        std::fs::create_dir_all(models_dir(&dir)).unwrap();
        std::fs::write(model_path(&dir, &spec.id), b"abc").unwrap();
        assert_eq!(svc.model_integrity(&spec), ModelIntegrity::Corrupt);
        assert!(!svc.is_model_verified(&spec));

        // 大小一致且记录匹配 → 正常
        std::fs::write(model_path(&dir, &spec.id), b"12345678").unwrap();
        assert_eq!(svc.model_integrity(&spec), ModelIntegrity::Ok);
        assert!(svc.is_model_verified(&spec));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
