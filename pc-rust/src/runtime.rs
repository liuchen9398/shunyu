//! 共享运行时：配置/规则/历史/设备/待发送队列/模型加载/暂停/注入/协议处理。

use crate::asr::{self, AsrEngine, AudioError, SherpaAsr, LONG_AUDIO_MAX_SECONDS};
use crate::config::{self, Config, VERSION};
use crate::inbox::{InboxItem, InboxStore};
use crate::inject;
use crate::llm;
use crate::notify::{ReceiveEvent, ReceiveKind};
use crate::online;
use crate::rules::{self, EngineRules};
use crate::store::{now_ts, Device, DeviceStore, HistoryItem, HistoryStore};
use crate::text::{clean_text, CleanResult};
use chrono::Local;
use serde_json::{json, Value};
use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex, RwLock};
use std::time::{Duration, Instant};

pub const PENDING_TTL: f64 = 120.0;
/// 手机文本投送的长度上限（字符）。
pub const TEXT_MAX_CHARS: usize = 10_000;
/// 手机图片/文件投送的大小上限（字节）。
pub const MEDIA_MAX_BYTES: usize = 20 * 1024 * 1024;
/// 语音请求体大小上限：300 秒 16kHz/16bit 单声道 WAV 约 9.6 MB，留 12 MB 余量。
pub const AUDIO_MAX_BYTES: usize = 12 * 1024 * 1024;

struct Pending {
    text: String,
    ts: f64,
    /// 来源类型（语音 / 文本）：待发送内容在真正提交成功后按原类型发提醒。
    kind: ReceiveKind,
}

/// 三层整理（light 模式）的结果与状态。
struct SmartOutcome {
    text: String,
    online: Value,
    llm: Value,
    online_ms: f64,
    llm_ms: f64,
}

struct ModelState {
    ready: bool,
    loading: bool,
    error: Option<String>,
    asr: Option<Arc<dyn AsrEngine>>,
    load_ms: f64,
    warmup_ms: f64,
}

#[derive(Default)]
pub struct ServerState {
    pub started: bool,
    pub error: Option<String>,
    pub host: String,
    pub port: u16,
}

#[derive(Debug, Clone)]
pub struct ApiError {
    pub status: u16,
    pub code: &'static str,
    pub message: String,
    pub timings: Option<Value>,
}

impl ApiError {
    pub fn new(status: u16, code: &'static str, message: impl Into<String>) -> Self {
        Self { status, code, message: message.into(), timings: None }
    }

    pub fn to_json(&self) -> Value {
        let mut v = json!({"ok": false, "error": self.code, "message": self.message});
        if let Some(t) = &self.timings {
            v["timings"] = t.clone();
        }
        v
    }
}

pub struct Runtime {
    pub config_file: PathBuf,
    pub data_dir: PathBuf,
    pub rules_file: PathBuf,
    config: RwLock<Config>,
    rules: RwLock<EngineRules>,
    history: Mutex<HistoryStore>,
    devices: Mutex<DeviceStore>,
    pending: Mutex<HashMap<String, Pending>>,
    last_text: Mutex<Option<String>>,
    process_lock: Mutex<()>,
    paused: AtomicBool,
    model: Mutex<ModelState>,
    model_cv: Condvar,
    /// 第二层：本地极小模型润色（可选，默认关闭；不可用时回退第一层规则结果）。
    pub llm: Arc<llm::LlmService>,
    /// 第三层：在线 API 大模型整理（可选，默认关闭；Key 存 Windows 凭据管理器）。
    pub online: online::OnlineService,
    /// 收件箱（手机投送的图片/PDF 索引，与历史记录统一展示）。
    inbox: Mutex<InboxStore>,
    /// 局域网 mDNS 广播（`_shunyu._tcp.local.`，仅名称/版本/端口）。
    mdns: Mutex<Option<crate::discovery::MdnsService>>,
    /// 手机内容成功到达时的提醒回调（托盘/界面线程设置；测试中为空）。
    receive_listener: Mutex<Option<Arc<dyn Fn(ReceiveEvent) + Send + Sync>>>,
    pub server_state: Mutex<ServerState>,
}

fn load_effective_rules(rules_file: &Path, inline: &Value) -> EngineRules {
    rules::ensure_rules_file(rules_file);
    let mut engine = match rules::load_rules_doc(rules_file, false) {
        Some(doc) => rules::rules_from_json(&doc),
        None => EngineRules::default(),
    };
    if inline.as_object().map(|o| !o.is_empty()).unwrap_or(false) {
        rules::apply_rules_json(&mut engine, inline, true);
    }
    engine
}

fn sanitize_media_name(raw: &str, kind: &str, ext: &str) -> String {
    let base = raw.rsplit(|c| c == '/' || c == '\\').next().unwrap_or("");
    let stem_raw = base.rsplit_once('.').map(|(s, _)| s).unwrap_or(base);
    let cleaned: String = stem_raw
        .chars()
        .map(|c| {
            if c.is_alphanumeric() || c == '-' || c == '_' || c == ' ' || c == '(' || c == ')' {
                c
            } else {
                '_'
            }
        })
        .collect();
    let mut stem: String = cleaned.trim().trim_matches('.').trim().chars().take(60).collect();
    if stem.is_empty() {
        stem = if kind == "image" { "image".to_string() } else { "file".to_string() };
    }
    format!("{stem}.{ext}")
}

fn unique_inbox_path(dir: &Path, name: &str) -> PathBuf {
    let p = dir.join(name);
    if !p.exists() {
        return p;
    }
    let (stem, ext) = match name.rsplit_once('.') {
        Some((s, e)) => (s, e),
        None => (name, ""),
    };
    for i in 1..10_000 {
        let candidate = if ext.is_empty() {
            dir.join(format!("{stem}-{i}"))
        } else {
            dir.join(format!("{stem}-{i}.{ext}"))
        };
        if !candidate.exists() {
            return candidate;
        }
    }
    dir.join(name)
}

impl Runtime {
    pub fn new(
        mut config: Config,
        config_file: PathBuf,
        data_dir: PathBuf,
        asr: Option<Arc<dyn AsrEngine>>,
        async_load: bool,
    ) -> Arc<Self> {
        config.sanitize();
        let _ = std::fs::create_dir_all(&data_dir);
        let rules_file = data_dir.join("rules.yaml");
        let history = HistoryStore::new(data_dir.join("history.json"), config.keep_history);
        let devices = DeviceStore::new(data_dir.join("devices.json"));
        let engine = load_effective_rules(&rules_file, &config.rules);
        let model = if let Some(a) = asr {
            ModelState { ready: true, loading: false, error: None, asr: Some(a), load_ms: 0.0, warmup_ms: 0.0 }
        } else {
            ModelState { ready: false, loading: async_load, error: None, asr: None, load_ms: 0.0, warmup_ms: 0.0 }
        };
        let paused = config.paused;
        let llm = Arc::new(llm::LlmService::new(data_dir.clone()));
        let online = online::OnlineService::new(data_dir.clone());
        let inbox_dir = data_dir.join("inbox");
        let inbox = InboxStore::new(data_dir.join("inbox.json"), inbox_dir);
        let rt = Arc::new(Self {
            config_file,
            data_dir,
            rules_file,
            config: RwLock::new(config),
            rules: RwLock::new(engine),
            history: Mutex::new(history),
            devices: Mutex::new(devices),
            pending: Mutex::new(HashMap::new()),
            last_text: Mutex::new(None),
            process_lock: Mutex::new(()),
            paused: AtomicBool::new(paused),
            model: Mutex::new(model),
            model_cv: Condvar::new(),
            llm,
            online,
            inbox: Mutex::new(inbox),
            mdns: Mutex::new(None),
            receive_listener: Mutex::new(None),
            server_state: Mutex::new(ServerState::default()),
        });
        if async_load {
            let need_load = {
                let m = rt.model.lock().unwrap();
                !m.ready && m.loading
            };
            if need_load {
                let rt2 = rt.clone();
                let _ = std::thread::Builder::new()
                    .name("shunyu-model".to_string())
                    .spawn(move || rt2.load_model_background());
            }
        }
        rt
    }

    /// 测试/特殊场景：用默认数据目录与配置路径构建。
    pub fn with_defaults(asr: Option<Arc<dyn AsrEngine>>, async_load: bool) -> Arc<Self> {
        let data_dir = config::data_dir();
        let config_file = config::config_path();
        let cfg = config::load_config(&config_file);
        Self::new(cfg, config_file, data_dir, asr, async_load)
    }

    fn load_model_background(self: Arc<Self>) {
        let (model_dir, threads, warmup) = {
            let cfg = self.config.read().unwrap();
            (cfg.model_dir.clone(), cfg.num_threads, cfg.warmup)
        };
        if !std::path::Path::new(&model_dir).is_dir() {
            let msg = format!("模型目录不存在：{}（请检查 config.json 的 model_dir）", model_dir);
            log::error!(target: "shunyu", "模型加载失败: {msg}");
            let mut st = self.model.lock().unwrap();
            st.ready = false;
            st.loading = false;
            st.error = Some(msg);
            self.model_cv.notify_all();
            return;
        }
        log::info!(target: "shunyu", "加载 SenseVoiceSmall 模型 ...");
        match SherpaAsr::new(&model_dir, threads) {
            Ok(mut asr) => {
                log::info!(target: "shunyu", "模型加载完成（{:.0} ms）", asr.load_ms);
                if warmup {
                    match std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| asr.warmup())) {
                        Ok(ms) => log::info!(target: "shunyu", "模型预热完成（{:.0} ms）", ms),
                        Err(_) => log::error!(target: "shunyu", "模型预热失败（不影响正常使用）"),
                    }
                }
                let load_ms = asr.load_ms;
                let warmup_ms = asr.warmup_ms;
                let mut st = self.model.lock().unwrap();
                st.asr = Some(Arc::new(asr));
                st.ready = true;
                st.loading = false;
                st.error = None;
                st.load_ms = load_ms;
                st.warmup_ms = warmup_ms;
                self.model_cv.notify_all();
            }
            Err(e) => {
                log::error!(target: "shunyu", "模型加载失败: {e}");
                let mut st = self.model.lock().unwrap();
                st.ready = false;
                st.loading = false;
                st.error = Some(e);
                self.model_cv.notify_all();
            }
        }
    }

    // ------------------------------------------------------------ 模型状态

    pub fn model_ready(&self) -> bool {
        self.model.lock().unwrap().ready
    }

    pub fn model_loading(&self) -> bool {
        self.model.lock().unwrap().loading
    }

    pub fn model_error(&self) -> Option<String> {
        self.model.lock().unwrap().error.clone()
    }

    pub fn model_metrics(&self) -> (f64, f64) {
        let st = self.model.lock().unwrap();
        (st.load_ms, st.warmup_ms)
    }

    pub fn wait_model_ready(&self, timeout: Duration) -> bool {
        let deadline = Instant::now() + timeout;
        let mut st = self.model.lock().unwrap();
        loop {
            if st.ready {
                return true;
            }
            if st.error.is_some() || (!st.loading && st.asr.is_none()) {
                return false;
            }
            let now = Instant::now();
            if now >= deadline {
                return false;
            }
            let (g, _) = self.model_cv.wait_timeout(st, deadline - now).unwrap();
            st = g;
        }
    }

    fn asr_engine(&self) -> Option<Arc<dyn AsrEngine>> {
        self.model.lock().unwrap().asr.clone()
    }

    // ------------------------------------------------------------ 配置

    pub fn config(&self) -> Config {
        self.config.read().unwrap().clone()
    }

    /// 应用 UI 修改的配置并保存；若保留历史开关变化，同步历史仓库。
    pub fn apply_config(&self, mut new_cfg: Config) -> Result<Config, String> {
        new_cfg.sanitize();
        let old = self.config.read().unwrap().clone();
        new_cfg.paused = old.paused;
        new_cfg.dry_run = old.dry_run;
        config::save_config(&new_cfg, &self.config_file)?;
        *self.config.write().unwrap() = new_cfg.clone();
        if old.keep_history != new_cfg.keep_history {
            self.history.lock().unwrap().set_keep(new_cfg.keep_history);
        }
        self.llm.apply_config(&old, &new_cfg);
        if old.online_enabled != new_cfg.online_enabled
            || old.online_provider != new_cfg.online_provider
            || old.online_base_url != new_cfg.online_base_url
            || old.online_model != new_cfg.online_model
            || old.online_daily_limit != new_cfg.online_daily_limit
        {
            self.online.clear_last();
        }
        Ok(new_cfg)
    }

    /// 退出前停止本地润色子进程（常驻 llama-server）与 mDNS 广播。
    pub fn shutdown(&self) {
        self.llm.stop();
        if let Ok(mut m) = self.mdns.lock() {
            let _ = m.take();
        }
    }

    // ------------------------------------------------------------ 局域网发现 / 收件箱

    /// 启动 HTTP 服务成功后广播 mDNS（失败只记日志，不影响其他功能）。
    pub fn start_mdns(&self, port: u16) {
        let already = self.mdns.lock().map(|s| s.is_some()).unwrap_or(false);
        if already {
            return;
        }
        let cfg = self.config();
        match crate::discovery::start(&cfg.pc_name, port, &cfg.host) {
            Ok(svc) => {
                log::info!(
                    target: "shunyu",
                    "[mdns] 已广播 {}（端口 {}）",
                    svc.fullname(),
                    port
                );
                if let Ok(mut slot) = self.mdns.lock() {
                    *slot = Some(svc);
                }
            }
            Err(e) => log::warn!(target: "shunyu", "[mdns] 广播不可用：{e}"),
        }
    }

    pub fn mdns_fullname(&self) -> Option<String> {
        self.mdns
            .lock()
            .ok()
            .and_then(|s| s.as_ref().map(|m| m.fullname().to_string()))
    }

    pub fn inbox_list(&self) -> Vec<InboxItem> {
        self.inbox.lock().unwrap().list()
    }

    pub fn inbox_dir(&self) -> PathBuf {
        self.data_dir.join("inbox")
    }

    pub fn inbox_count(&self) -> usize {
        self.inbox.lock().unwrap().count()
    }

    /// 清空收件箱（删除收件目录文件并清空索引）；返回清除数量。
    pub fn clear_inbox(&self) -> usize {
        self.inbox.lock().unwrap().clear()
    }

    /// 注册“收到手机内容”回调（系统提醒用）；仅在手机请求成功处理完成后触发。
    pub fn set_receive_listener(&self, f: impl Fn(ReceiveEvent) + Send + Sync + 'static) {
        if let Ok(mut g) = self.receive_listener.lock() {
            *g = Some(Arc::new(f));
        }
    }

    fn emit_received(&self, ev: ReceiveEvent) {
        let listener = self.receive_listener.lock().ok().and_then(|g| g.clone());
        if let Some(f) = listener {
            f(ev);
        }
    }

    /// 删除收件箱单条（文件 + 索引）；返回是否找到并删除。
    pub fn remove_inbox_item(&self, id: &str) -> bool {
        let removed = self.inbox.lock().unwrap().remove(id);
        if removed {
            log::info!(target: "shunyu", "[inbox] 已删除单条 id={id}");
        }
        removed
    }

    pub fn check_token(&self, token: &str) -> bool {
        let expected = self.config.read().unwrap().token.clone();
        if token.is_empty() || expected.is_empty() {
            return false;
        }
        let a = token.as_bytes();
        let b = expected.as_bytes();
        let mut diff = (a.len() != b.len()) as u8;
        let n = a.len().max(b.len());
        for i in 0..n {
            let x = *a.get(i).unwrap_or(&0);
            let y = *b.get(i).unwrap_or(&0);
            diff |= x ^ y;
        }
        diff == 0
    }

    pub fn touch_device(&self, device_id: Option<&str>, name: Option<&str>) {
        self.devices.lock().unwrap().touch(device_id, name);
    }

    pub fn reset_token(&self) -> Result<String, String> {
        let token = {
            let mut cfg = self.config.write().unwrap();
            cfg.token = config::new_token();
            config::save_config(&cfg, &self.config_file)?;
            cfg.token.clone()
        };
        self.devices.lock().unwrap().clear();
        log::info!(target: "shunyu", "[pair] token reset");
        Ok(token)
    }

    // ------------------------------------------------------------ 规则 / 模板

    pub fn reload_rules(&self) -> EngineRules {
        let inline = self.config.read().unwrap().rules.clone();
        let engine = load_effective_rules(&self.rules_file, &inline);
        *self.rules.write().unwrap() = engine.clone();
        log::info!(target: "shunyu", "[rules] 已重新加载 {}", self.rules_file.display());
        engine
    }

    pub fn effective_rules(&self) -> EngineRules {
        self.rules.read().unwrap().clone()
    }

    pub fn templates_public(&self) -> Vec<Value> {
        self.rules
            .read()
            .unwrap()
            .templates
            .iter()
            .map(|t| json!({"id": t.id, "name": t.name, "engine": t.engine}))
            .collect()
    }

    // ------------------------------------------------------------ 历史 / 设备

    pub fn history_list(&self) -> Vec<HistoryItem> {
        self.history.lock().unwrap().list()
    }

    pub fn clear_history(&self) {
        self.history.lock().unwrap().clear();
    }

    pub fn remove_history(&self, uid: &str) {
        self.history.lock().unwrap().remove(uid);
    }

    pub fn device_list(&self) -> Vec<Device> {
        self.devices.lock().unwrap().list()
    }

    pub fn remove_device(&self, id: &str) -> bool {
        self.devices.lock().unwrap().remove(id)
    }

    pub fn device_count(&self) -> usize {
        self.devices.lock().unwrap().list().len()
    }

    // ------------------------------------------------------------ 暂停

    pub fn paused(&self) -> bool {
        self.paused.load(Ordering::SeqCst)
    }

    pub fn set_paused(&self, paused: bool) {
        self.paused.store(paused, Ordering::SeqCst);
        log::info!(target: "shunyu", "[state] paused={paused}");
    }

    pub fn toggle_paused(&self) -> bool {
        let p = !self.paused();
        self.set_paused(p);
        p
    }

    // ------------------------------------------------------------ 待发送

    fn add_pending(&self, uid: &str, text: &str, kind: ReceiveKind) {
        let mut p = self.pending.lock().unwrap();
        p.insert(uid.to_string(), Pending { text: text.to_string(), ts: now_ts(), kind });
    }

    fn pop_pending(&self, uid: &str) -> Option<Pending> {
        self.pending.lock().unwrap().remove(uid)
    }

    fn gc_pending(&self) {
        let now = now_ts();
        let mut p = self.pending.lock().unwrap();
        p.retain(|_, v| now - v.ts <= PENDING_TTL);
    }

    pub fn pending_len(&self) -> usize {
        self.pending.lock().unwrap().len()
    }

    #[cfg(test)]
    pub fn process_lock_guard_for_test(&self) -> std::sync::MutexGuard<'_, ()> {
        self.process_lock.lock().unwrap()
    }

    // ------------------------------------------------------------ 注入

    pub fn do_inject(&self, text: &str) -> Value {
        let cfg = self.config.read().unwrap().clone();
        if cfg.dry_run {
            return json!({"ok": true, "method": "dry_run"});
        }
        let method = match cfg.paste_method.as_str() {
            "clipboard" => "clipboard",
            "direct" => "direct",
            _ => "clipboard",
        };
        let info = inject::inject_text(
            text,
            method,
            cfg.restore_clipboard,
            cfg.restore_delay_ms,
            cfg.clipboard_smart_restore,
        );
        if info.get("ok").and_then(|v| v.as_bool()) != Some(true) {
            log::warn!(
                target: "shunyu",
                "[inject] 失败 method={} error={} detail={} fg={}",
                info.get("method").and_then(|v| v.as_str()).unwrap_or(""),
                info.get("error").and_then(|v| v.as_str()).unwrap_or(""),
                info.get("detail").and_then(|v| v.as_str()).unwrap_or(""),
                info.get("foreground").cloned().unwrap_or(Value::Null)
            );
        }
        info
    }

    fn public_inject(info: &Value) -> Value {
        let keys = [
            "ok", "method", "error", "protection", "detail", "message", "fallback_reason",
            "restored_clipboard", "clipboard_restore_skipped", "clipboard_fallback", "foreground_elevated",
        ];
        let mut out = serde_json::Map::new();
        if let Some(obj) = info.as_object() {
            for k in keys {
                if let Some(v) = obj.get(k) {
                    out.insert(k.to_string(), v.clone());
                }
            }
        }
        Value::Object(out)
    }

    // ------------------------------------------------------------ 协议

    pub fn health(&self) -> Value {
        let cfg = self.config.read().unwrap().clone();
        let (load_ms, warmup_ms) = self.model_metrics();
        let (ready, error) = {
            let st = self.model.lock().unwrap();
            (st.ready, st.error.clone())
        };
        let llm_state = self.llm.health(&cfg);
        let online_state = self.online.health(&cfg);
        json!({
            "ok": true,
            "version": VERSION,
            "model": "sensevoice-small-int8",
            "model_load_ms": (load_ms * 10.0).round() / 10.0,
            "model_warmup_ms": (warmup_ms * 10.0).round() / 10.0,
            "model_ready": ready,
            "model_error": error,
            "paused": self.paused(),
            "pc_name": cfg.pc_name,
            "max_seconds": cfg.max_audio_seconds,
            "long_max_seconds": LONG_AUDIO_MAX_SECONDS,
            "default_mode": cfg.default_mode,
            "dry_run": cfg.dry_run,
            "features": ["text", "media", "long_audio", "edit_preview", "llm_local", "online_api", "mdns"],
            "llm": llm_state,
            "online": online_state,
            "text_max_chars": TEXT_MAX_CHARS,
            "media_max_bytes": MEDIA_MAX_BYTES,
            "audio_max_bytes": AUDIO_MAX_BYTES,
            "templates": self.templates_public(),
        })
    }

    /// 三层整理（仅 light 模式）：第三层在线 API（启用时优先）→ 失败回退第二层本地极小模型（启用时）
    /// → 失败/未启用回退第一层 `cleaned.text`（规则结果，已套模板 format）。`raw` 模式不调用。
    fn apply_smart_layer(
        &self,
        cfg: &Config,
        rules: &EngineRules,
        cleaned: &CleanResult,
        mode: &str,
        template: Option<&str>,
    ) -> SmartOutcome {
        if mode != "light" {
            return SmartOutcome {
                text: cleaned.text.clone(),
                online: json!({"used": false, "status": "disabled"}),
                llm: json!({"used": false, "status": "disabled"}),
                online_ms: 0.0,
                llm_ms: 0.0,
            };
        }
        let tpl = template.and_then(|tid| {
            rules.templates.iter().find(|t| t.id == tid && t.format.contains("{text}"))
        });
        let engine = tpl.map(|t| t.engine.as_str()).unwrap_or("rule");
        let prompt: Option<&str> = if engine == "llm" {
            tpl.map(|t| t.prompt.trim()).filter(|p| !p.is_empty())
        } else {
            None
        };
        let format_text = |txt: &str| -> String {
            match tpl {
                Some(t) => t.format.replace("{text}", txt),
                None => txt.to_string(),
            }
        };

        // 第三层：在线 API
        let mut online_info = json!({"used": false, "status": "disabled"});
        let mut online_ms = 0.0f64;
        if cfg.online_enabled {
            let provider = online::provider(cfg);
            let model = online::model(cfg);
            match self.online.polish(cfg, &cleaned.base, prompt) {
                Ok(p) => {
                    let text = format_text(&p.text);
                    online_ms = p.ms;
                    if !text.trim().is_empty() {
                        let mut info = json!({
                            "used": true,
                            "status": "ok",
                            "provider": p.provider,
                            "model": p.model,
                            "ms": Self::round1(p.ms),
                            "usage": {
                                "prompt_tokens": p.usage.prompt_tokens,
                                "completion_tokens": p.usage.completion_tokens,
                                "total_tokens": p.usage.total_tokens,
                                "cache_hit_tokens": p.usage.cache_hit_tokens,
                                "cache_miss_tokens": p.usage.cache_miss_tokens,
                                "cost_yuan": p.cost_yuan.map(|c| (c * 1_000_000.0).round() / 1_000_000.0),
                            }
                        });
                        if tpl.is_some() {
                            info["template_engine"] = json!(engine);
                        }
                        return SmartOutcome {
                            text,
                            online: info,
                            llm: json!({"used": false, "status": "skipped"}),
                            online_ms,
                            llm_ms: 0.0,
                        };
                    }
                    let mut info = json!({
                        "used": false, "status": "fallback", "reason": "invalid_output",
                        "provider": provider, "model": model, "ms": Self::round1(p.ms)
                    });
                    if tpl.is_some() {
                        info["template_engine"] = json!(engine);
                    }
                    online_info = info;
                }
                Err(e) => {
                    online_ms = e.ms;
                    let mut info = json!({
                        "used": false, "status": "fallback", "reason": e.reason,
                        "provider": provider, "model": model, "ms": Self::round1(e.ms)
                    });
                    if tpl.is_some() {
                        info["template_engine"] = json!(engine);
                    }
                    online_info = info;
                }
            }
        }

        // 第二层：本地极小模型
        let mut llm_info = json!({"used": false, "status": "disabled"});
        let mut llm_ms = 0.0f64;
        if cfg.llm_enabled {
            match self.llm.polish(cfg, &cleaned.base, prompt) {
                Ok(p) => {
                    let text = format_text(&p.text);
                    llm_ms = p.ms;
                    if !text.trim().is_empty() {
                        let mut info = json!({"used": true, "status": "ok", "model": p.model_id, "ms": Self::round1(p.ms)});
                        if tpl.is_some() {
                            info["template_engine"] = json!(engine);
                        }
                        return SmartOutcome { text, online: online_info, llm: info, online_ms, llm_ms };
                    }
                    let mut info = json!({"used": false, "status": "fallback", "reason": "output_invalid", "ms": Self::round1(p.ms)});
                    if tpl.is_some() {
                        info["template_engine"] = json!(engine);
                    }
                    llm_info = info;
                }
                Err(e) => {
                    llm_ms = e.ms;
                    let status = if e.reason == "disabled" || e.reason == "no_model" { "disabled" } else { "fallback" };
                    let mut info = json!({"used": false, "status": status, "reason": e.reason, "ms": Self::round1(e.ms)});
                    if tpl.is_some() {
                        info["template_engine"] = json!(engine);
                    }
                    llm_info = info;
                }
            }
        }

        SmartOutcome {
            text: cleaned.text.clone(),
            online: online_info,
            llm: llm_info,
            online_ms,
            llm_ms,
        }
    }

    fn remember_last(&self, text: &str) {
        if !text.is_empty() {
            if let Ok(mut last) = self.last_text.lock() {
                *last = Some(text.to_string());
            }
        }
    }

    /// 重贴最近一次准备发送的文本（不重新整理、不写历史）。供全局快捷键 Ctrl+Alt+R 使用。
    pub fn repaste_last(&self) -> Value {
        let Some(text) = self.last_text.lock().ok().and_then(|v| v.clone()) else {
            return json!({"ok": false, "status": "empty"});
        };
        let _guard = match self.process_lock.try_lock() {
            Ok(g) => g,
            Err(_) => return json!({"ok": false, "status": "busy", "message": "电脑正在处理上一条，请稍后重试"}),
        };
        let info = self.do_inject(&text);
        let ok = info.get("ok").and_then(|v| v.as_bool()) == Some(true);
        if ok {
            log::info!(
                target: "shunyu",
                "[repaste] ok method={}",
                info.get("method").and_then(|v| v.as_str()).unwrap_or("")
            );
            json!({"ok": true, "status": "ok", "inject": Self::public_inject(&info)})
        } else {
            let detail = info
                .get("detail")
                .or_else(|| info.get("message"))
                .and_then(|v| v.as_str())
                .unwrap_or("");
            let message = if detail.is_empty() { "粘贴失败".to_string() } else { format!("粘贴失败：{detail}") };
            log::warn!(target: "shunyu", "[repaste] failed: {message}");
            json!({"ok": false, "status": "failed", "message": message})
        }
    }

    fn round1(v: f64) -> f64 {
        (v * 10.0).round() / 10.0
    }

    fn round2(v: f64) -> f64 {
        (v * 100.0).round() / 100.0
    }

    pub fn process_utterance(
        &self,
        mode: &str,
        auto_send: bool,
        template: Option<&str>,
        body: &[u8],
    ) -> Result<Value, ApiError> {
        if body.is_empty() {
            return Err(ApiError::new(422, "invalid_audio", "未收到音频数据"));
        }
        if body.len() > AUDIO_MAX_BYTES {
            return Err(ApiError::new(
                413,
                "audio_too_large",
                format!("音频文件过大（上限 {} 字节）", AUDIO_MAX_BYTES),
            ));
        }
        let _guard = match self.process_lock.try_lock() {
            Ok(g) => g,
            Err(_) => return Err(ApiError::new(409, "busy", "电脑正在处理上一条，请稍后重试")),
        };
        let Some(asr) = self.asr_engine() else {
            return Err(ApiError::new(503, "model_failed", "电脑端语音模型不可用，请查看电脑端日志"));
        };
        let t_start = Instant::now();
        let (samples, duration_ms) = match asr::parse_wav(body, LONG_AUDIO_MAX_SECONDS) {
            Ok(v) => v,
            Err(AudioError(msg)) => return Err(ApiError::new(422, "invalid_audio", msg)),
        };
        // 长语音（>60 秒）：按静音切成 ≤28 秒的段逐段识别，再按序合并后统一走一次规则整理；
        // 短语音保持单段识别，行为不变。整条语音只生成一条历史记录。
        let mut segment_count = 1usize;
        let (raw_text, asr_ms_total) = if duration_ms > asr::SEGMENT_TRIGGER_MS {
            let segs = asr::split_segments(&samples);
            let mut parts: Vec<(String, f64)> = Vec::new();
            let mut total_asr = 0.0f64;
            for seg in &segs {
                let slice = &samples[seg.start.min(samples.len())..seg.end.min(samples.len())];
                if slice.is_empty() {
                    continue;
                }
                let wav = asr::encode_wav(slice, 16_000);
                let secs = ((slice.len() as f64 / 16_000.0).ceil() as u32).max(2) + 1;
                match asr.transcribe(&wav, secs) {
                    Ok(r) => {
                        total_asr += r.asr_ms;
                        parts.push((r.text.trim().to_string(), seg.gap_ms));
                    }
                    Err(AudioError(msg)) => return Err(ApiError::new(422, "invalid_audio", msg)),
                }
            }
            segment_count = segs.len().max(1);
            (asr::merge_segment_texts(&parts).trim().to_string(), total_asr)
        } else {
            match asr.transcribe(body, LONG_AUDIO_MAX_SECONDS) {
                Ok(r) => (r.text.trim().to_string(), r.asr_ms),
                Err(AudioError(msg)) => return Err(ApiError::new(422, "invalid_audio", msg)),
            }
        };
        let t_after_asr = Instant::now();
        let rules = self.effective_rules();
        let cfg = self.config();
        let cleaned = clean_text(&raw_text, mode, &rules, template);
        let clean_ms = t_after_asr.elapsed().as_secs_f64() * 1000.0;
        let SmartOutcome { text, online: online_info, llm: llm_info, online_ms, llm_ms } =
            self.apply_smart_layer(&cfg, &rules, &cleaned, mode, template);
        let total_ms = t_start.elapsed().as_secs_f64() * 1000.0;
        let timings = json!({
            "audio_ms": Self::round1(duration_ms),
            "asr_ms": Self::round1(asr_ms_total),
            "clean_ms": Self::round2(clean_ms),
            "online_ms": Self::round1(online_ms),
            "llm_ms": Self::round1(llm_ms),
            "total_ms": Self::round1(total_ms),
            "segments": segment_count,
        });
        if raw_text.is_empty() || text.is_empty() {
            let msg = if raw_text.is_empty() { "未识别到有效语音" } else { "整理后没有可发送的文本，请重说" };
            let mut err = ApiError::new(422, "empty_text", msg);
            err.timings = Some(timings);
            return Err(err);
        }
        let uid = format!(
            "u_{}_{}",
            Local::now().format("%Y%m%d_%H%M%S"),
            &uuid::Uuid::new_v4().simple().to_string()[..4]
        );
        self.remember_last(&text);
        let mut sent = false;
        let mut inject_info: Option<Value> = None;
        let mut message: Option<String> = None;
        if auto_send {
            let info = self.do_inject(&text);
            sent = info.get("ok").and_then(|v| v.as_bool()) == Some(true);
            if sent {
                self.history.lock().unwrap().add(&uid, &text, mode, true);
            } else {
                self.add_pending(&uid, &text, ReceiveKind::Voice);
                self.history.lock().unwrap().add(&uid, &text, mode, false);
                let detail = info
                    .get("detail")
                    .or_else(|| info.get("message"))
                    .and_then(|v| v.as_str())
                    .unwrap_or("");
                let mut m = if detail.is_empty() {
                    "自动粘贴失败，文本已暂存，可在手机上复制或重试".to_string()
                } else {
                    format!("自动粘贴失败：{detail}")
                };
                if info.get("clipboard_fallback").and_then(|v| v.as_bool()) == Some(true) {
                    m.push_str("（文本已保留在电脑剪贴板）");
                }
                message = Some(m);
            }
            inject_info = Some(info);
        } else {
            self.add_pending(&uid, &text, ReceiveKind::Voice);
            self.history.lock().unwrap().add(&uid, &text, mode, false);
        }
        self.gc_pending();

        let mut resp = json!({
            "ok": true,
            "id": uid,
            "raw_text": raw_text,
            "text": text,
            "mode": mode,
            "auto_send": auto_send,
            "sent": sent,
            "segments": segment_count,
            "timings": timings,
            "changes": cleaned.changes,
            "online": online_info,
            "llm": llm_info,
        });
        if !cleaned.template.is_empty() {
            resp["template"] = json!(cleaned.template);
        }
        if let Some(info) = &inject_info {
            resp["inject"] = Self::public_inject(info);
        }
        if let Some(m) = message {
            resp["message"] = json!(m);
        }
        log::info!(
            target: "shunyu",
            "[utt] id={} mode={} tpl={} auto_send={} audio={:.2}s segs={} asr={:.1}ms clean={:.2}ms online={} {:.0}ms llm={} {:.0}ms total={:.1}ms sent={} | fg={:?}",
            resp["id"].as_str().unwrap_or(""),
            mode,
            if cleaned.template.is_empty() { "-" } else { cleaned.template.as_str() },
            auto_send,
            duration_ms / 1000.0,
            segment_count,
            asr_ms_total,
            clean_ms,
            resp["online"]["status"].as_str().unwrap_or("-"),
            online_ms,
            resp["llm"]["status"].as_str().unwrap_or("-"),
            llm_ms,
            total_ms,
            sent,
            inject::get_foreground_title()
        );
        if sent {
            self.emit_received(ReceiveEvent::voice(&text));
        }
        Ok(resp)
    }

    /// 手机文本投送：`raw` 仅裁剪首尾空白并原样发送；`light` 走规则整理；不走语音模型。
    pub fn process_text(
        &self,
        mode: &str,
        auto_send: bool,
        template: Option<&str>,
        raw_input: &str,
    ) -> Result<Value, ApiError> {
        let raw_text = raw_input.trim().to_string();
        if raw_text.is_empty() {
            return Err(ApiError::new(422, "empty_text", "没有可发送的文本"));
        }
        if raw_text.chars().count() > TEXT_MAX_CHARS {
            return Err(ApiError::new(413, "text_too_large", format!("文本过长，上限 {TEXT_MAX_CHARS} 字")));
        }
        let _guard = match self.process_lock.try_lock() {
            Ok(g) => g,
            Err(_) => return Err(ApiError::new(409, "busy", "电脑正在处理上一条，请稍后重试")),
        };
        let t_start = Instant::now();
        let rules = self.effective_rules();
        let cfg = self.config();
        let (text, changes, used_template, online_info, llm_info, online_ms, llm_ms, clean_ms) =
            if mode == "light" {
                let cleaned = clean_text(&raw_text, "light", &rules, template);
                let clean_ms = t_start.elapsed().as_secs_f64() * 1000.0;
                let SmartOutcome { text, online, llm, online_ms, llm_ms } =
                    self.apply_smart_layer(&cfg, &rules, &cleaned, "light", template);
                (text, cleaned.changes, cleaned.template, online, llm, online_ms, llm_ms, clean_ms)
            } else {
                let clean_ms = t_start.elapsed().as_secs_f64() * 1000.0;
                (
                    raw_text.clone(),
                    BTreeMap::new(),
                    String::new(),
                    json!({"used": false, "status": "disabled"}),
                    json!({"used": false, "status": "disabled"}),
                    0.0,
                    0.0,
                    clean_ms,
                )
            };
        if text.is_empty() {
            return Err(ApiError::new(422, "empty_text", "没有可发送的文本"));
        }
        let uid = format!(
            "t_{}_{}",
            Local::now().format("%Y%m%d_%H%M%S"),
            &uuid::Uuid::new_v4().simple().to_string()[..4]
        );
        self.remember_last(&text);
        let mut sent = false;
        let mut inject_info: Option<Value> = None;
        let mut message: Option<String> = None;
        if auto_send {
            let info = self.do_inject(&text);
            sent = info.get("ok").and_then(|v| v.as_bool()) == Some(true);
            if sent {
                self.history.lock().unwrap().add(&uid, &text, mode, true);
            } else {
                self.add_pending(&uid, &text, ReceiveKind::Text);
                self.history.lock().unwrap().add(&uid, &text, mode, false);
                let detail = info
                    .get("detail")
                    .or_else(|| info.get("message"))
                    .and_then(|v| v.as_str())
                    .unwrap_or("");
                let mut m = if detail.is_empty() {
                    "自动粘贴失败，文本已暂存，可在手机上复制或重试".to_string()
                } else {
                    format!("自动粘贴失败：{detail}")
                };
                if info.get("clipboard_fallback").and_then(|v| v.as_bool()) == Some(true) {
                    m.push_str("（文本已保留在电脑剪贴板）");
                }
                message = Some(m);
            }
            inject_info = Some(info);
        } else {
            self.add_pending(&uid, &text, ReceiveKind::Text);
            self.history.lock().unwrap().add(&uid, &text, mode, false);
        }
        self.gc_pending();
        let total_ms = t_start.elapsed().as_secs_f64() * 1000.0;
        let timings = json!({
            "clean_ms": Self::round2(clean_ms),
            "online_ms": Self::round1(online_ms),
            "llm_ms": Self::round1(llm_ms),
            "total_ms": Self::round1(total_ms),
        });
        let mut resp = json!({
            "ok": true,
            "id": uid,
            "raw_text": raw_text,
            "text": text,
            "mode": mode,
            "auto_send": auto_send,
            "sent": sent,
            "timings": timings,
            "changes": changes,
            "online": online_info,
            "llm": llm_info,
        });
        if !used_template.is_empty() {
            resp["template"] = json!(used_template);
        }
        if let Some(info) = &inject_info {
            resp["inject"] = Self::public_inject(info);
        }
        if let Some(m) = message {
            resp["message"] = json!(m);
        }
        log::info!(
            target: "shunyu",
            "[text] id={} mode={} tpl={} auto_send={} chars={} clean={:.2}ms online={} {:.0}ms llm={} {:.0}ms total={:.1}ms sent={} | fg={:?}",
            resp["id"].as_str().unwrap_or(""),
            mode,
            if used_template.is_empty() { "-" } else { used_template.as_str() },
            auto_send,
            resp["text"].as_str().map(|s| s.chars().count()).unwrap_or(0),
            clean_ms,
            resp["online"]["status"].as_str().unwrap_or("-"),
            online_ms,
            resp["llm"]["status"].as_str().unwrap_or("-"),
            llm_ms,
            total_ms,
            sent,
            inject::get_foreground_title()
        );
        if sent {
            self.emit_received(ReceiveEvent::text(&text));
        }
        Ok(resp)
    }

    /// 手机图片/文件投送：只接受 PNG 与 PDF（≤20 MB），保存到 `%APPDATA%\shunyu\inbox`；
    /// 图片且 `paste=true` 时写入剪贴板（CF_DIB）供直接 Ctrl+V，不恢复旧剪贴板。
    pub fn process_media(
        &self,
        content_type: &str,
        file_name_raw: &str,
        paste: bool,
        body: &[u8],
    ) -> Result<Value, ApiError> {
        let ct = content_type.split(';').next().unwrap_or("").trim().to_lowercase();
        let (kind, ext) = match ct.as_str() {
            "image/png" => ("image", "png"),
            "application/pdf" => ("pdf", "pdf"),
            _ => return Err(ApiError::new(415, "unsupported_media_type", "不支持的文件类型")),
        };
        if body.is_empty() {
            return Err(ApiError::new(422, "invalid_media", "未收到文件数据"));
        }
        if body.len() > MEDIA_MAX_BYTES {
            return Err(ApiError::new(
                413,
                "media_too_large",
                format!("文件过大（上限 {} MB）", MEDIA_MAX_BYTES / (1024 * 1024)),
            ));
        }
        let inbox = self.data_dir.join("inbox");
        if let Err(e) = std::fs::create_dir_all(&inbox) {
            log::error!(target: "shunyu", "[media] 创建收件目录失败: {e}");
            return Err(ApiError::new(500, "save_failed", "保存文件失败"));
        }
        let base = sanitize_media_name(file_name_raw, kind, ext);
        let target = unique_inbox_path(&inbox, &base);
        if let Err(e) = std::fs::write(&target, body) {
            log::error!(target: "shunyu", "[media] 保存失败 {}: {e}", target.display());
            return Err(ApiError::new(500, "save_failed", "保存文件失败"));
        }
        let final_name = target.file_name().map(|s| s.to_string_lossy().to_string()).unwrap_or(base);
        let mut pasted = false;
        if paste && kind == "image" && !self.config.read().unwrap().dry_run {
            pasted = inject::set_clipboard_image_png(body);
        }
        let uid = format!(
            "m_{}_{}",
            Local::now().format("%Y%m%d_%H%M%S"),
            &uuid::Uuid::new_v4().simple().to_string()[..4]
        );
        self.inbox.lock().unwrap().add(InboxItem {
            id: uid.clone(),
            kind: kind.to_string(),
            name: final_name.clone(),
            file: final_name.clone(),
            size: body.len() as u64,
            ts: now_ts(),
            pasted,
        });
        log::info!(
            target: "shunyu",
            "[media] id={} kind={} name={} bytes={} pasted={} | fg={:?}",
            uid,
            kind,
            final_name,
            body.len(),
            pasted,
            inject::get_foreground_title()
        );
        self.emit_received(ReceiveEvent::media(kind, &final_name));
        Ok(json!({
            "ok": true,
            "id": uid,
            "kind": kind,
            "name": final_name,
            "path": target.to_string_lossy(),
            "size": body.len(),
            "pasted": pasted,
        }))
    }

    /// 提交待发送文本；`edited` 为手机预览里编辑后的文本（可选，缺省用原文）。
    /// 编辑后文本会更新待发送内容、历史记录与“重贴最近一条”；旧请求（不带 text）行为不变。
    pub fn process_commit(&self, id: &str, edited: Option<&str>) -> Result<Value, ApiError> {
        let edited_trim: Option<String> = match edited {
            Some(t) => {
                let t = t.trim();
                if t.is_empty() {
                    return Err(ApiError::new(422, "empty_text", "没有可发送的文本"));
                }
                if t.chars().count() > TEXT_MAX_CHARS {
                    return Err(ApiError::new(413, "text_too_large", format!("文本过长，上限 {TEXT_MAX_CHARS} 字")));
                }
                Some(t.to_string())
            }
            None => None,
        };
        let _guard = match self.process_lock.try_lock() {
            Ok(g) => g,
            Err(_) => return Err(ApiError::new(409, "busy", "电脑正在处理上一条，请稍后重试")),
        };
        self.gc_pending();
        let Some(pending) = self.pop_pending(id) else {
            return Err(ApiError::new(410, "expired", "待发送内容已过期或不存在"));
        };
        let kind = pending.kind;
        let was_edited = edited_trim.is_some();
        let text = edited_trim.unwrap_or(pending.text);
        self.remember_last(&text);
        let info = self.do_inject(&text);
        let sent = info.get("ok").and_then(|v| v.as_bool()) == Some(true);
        if sent {
            self.history.lock().unwrap().mark_sent(id, true);
        } else {
            self.add_pending(id, &text, kind);
        }
        // 历史记录保留用户最终发送的文本（原文或编辑后文本）
        self.history.lock().unwrap().update_text(id, &text);
        let mut resp = json!({
            "ok": true, "id": id, "sent": sent, "text": text, "inject": Self::public_inject(&info)
        });
        if !sent {
            let detail = info
                .get("detail")
                .or_else(|| info.get("message"))
                .and_then(|v| v.as_str())
                .unwrap_or("请检查焦点窗口或手动 Ctrl+V");
            resp["message"] = json!(format!("粘贴失败：{detail}（内容已暂存，可重试）"));
        }
        log::info!(
            target: "shunyu",
            "[commit] id={} sent={} edited={} method={}",
            id,
            sent,
            was_edited,
            info.get("method").and_then(|v| v.as_str()).unwrap_or("")
        );
        if sent {
            let notice = match kind {
                ReceiveKind::Voice => ReceiveEvent::voice(&text),
                _ => ReceiveEvent::text(&text),
            };
            self.emit_received(notice);
        }
        Ok(resp)
    }

    pub fn process_cancel(&self, id: &str) -> Value {
        let found = self.pop_pending(id).is_some();
        self.history.lock().unwrap().remove(id);
        json!({"ok": true, "id": id, "cancelled": true, "found": found})
    }
}
