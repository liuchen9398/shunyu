//! 配置与数据路径（%APPDATA%\shunyu，与 Python 版 M2 完全兼容）。

use serde_json::{json, Map, Value};
use std::path::{Path, PathBuf};

pub const APP_NAME: &str = "shunyu";
pub const VERSION: &str = env!("SHUNYU_VERSION");
pub const MODEL_NAME: &str = "sherpa-onnx-sense-voice-zh-en-ja-ko-yue-2024-07-17";
pub const PASTE_METHODS: [&str; 3] = ["auto", "clipboard", "direct"];
pub const MODES: [&str; 2] = ["light", "raw"];
pub const ONLINE_PROVIDERS: [&str; 2] = ["deepseek", "custom"];
pub const DEEPSEEK_BASE_URL: &str = "https://api.deepseek.com";
pub const DEEPSEEK_MODEL: &str = "deepseek-flash";
pub const ONLINE_DAILY_LIMIT_DEFAULT: u32 = 100;
pub const ONLINE_DAILY_LIMIT_MAX: u32 = 10_000;

pub fn data_dir() -> PathBuf {
    if let Ok(v) = std::env::var("SHUNYU_APP_DIR") {
        if !v.trim().is_empty() {
            return PathBuf::from(v);
        }
    }
    if let Ok(appdata) = std::env::var("APPDATA") {
        if !appdata.trim().is_empty() {
            return PathBuf::from(appdata).join(APP_NAME);
        }
    }
    let home = std::env::var("USERPROFILE").unwrap_or_else(|_| ".".to_string());
    PathBuf::from(home).join(".shunyu")
}

pub fn config_path() -> PathBuf {
    data_dir().join("config.json")
}

pub fn rules_path() -> PathBuf {
    data_dir().join("rules.yaml")
}

pub fn log_path() -> PathBuf {
    data_dir().join("logs").join("shunyu.log")
}

fn project_pc_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("pc")
}

fn default_model_dir() -> String {
    let mut candidates: Vec<PathBuf> = Vec::new();
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            candidates.push(dir.join("models").join(MODEL_NAME));
            if let Some(p) = dir.parent() {
                candidates.push(p.join("models").join(MODEL_NAME));
                if let Some(pp) = p.parent() {
                    candidates.push(pp.join("models").join(MODEL_NAME));
                }
            }
        }
    }
    candidates.push(project_pc_dir().join("models").join(MODEL_NAME));
    for c in &candidates {
        if c.is_dir() {
            return c.to_string_lossy().to_string();
        }
    }
    candidates
        .last()
        .map(|p| p.to_string_lossy().to_string())
        .unwrap_or_default()
}

fn default_pc_name() -> String {
    hostname::get()
        .ok()
        .and_then(|s| s.into_string().ok())
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| "PC".to_string())
}

pub fn new_token() -> String {
    uuid::Uuid::new_v4().simple().to_string()
}

#[derive(Clone, Debug, serde::Serialize)]
pub struct Config {
    pub host: String,
    pub port: u16,
    pub token: String,
    pub pc_name: String,
    pub model_dir: String,
    pub num_threads: u32,
    pub paste_method: String,
    pub restore_clipboard: bool,
    pub clipboard_smart_restore: bool,
    pub restore_delay_ms: u32,
    pub default_mode: String,
    pub keep_history: bool,
    pub warmup: bool,
    pub hotkey_enabled: bool,
    /// 收到手机文本/语音/文件时的提醒开关：
    /// `notify_balloon` Windows 系统通知（托盘气泡/通知中心）、`notify_popup` 右下角桌面浮层、
    /// `notify_sound` 提示音、`notify_flash` 任务栏闪烁、`notify_toast` 窗口内提示。
    pub notify_balloon: bool,
    pub notify_popup: bool,
    pub notify_sound: bool,
    pub notify_flash: bool,
    pub notify_toast: bool,
    pub llm_enabled: bool,
    pub llm_model: String,
    pub llm_threads: u32,
    pub llm_timeout_ms: u32,
    /// 第三层：在线 API 整理（可选，默认关闭）。API Key 不入配置，存 Windows 凭据管理器。
    pub online_enabled: bool,
    pub online_provider: String,
    pub online_base_url: String,
    pub online_model: String,
    pub online_daily_limit: u32,
    pub max_audio_seconds: u32,
    pub max_audio_bytes: usize,
    pub rules: Value,
    #[serde(skip)]
    pub paused: bool,
    #[serde(skip)]
    pub dry_run: bool,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            host: "0.0.0.0".to_string(),
            port: 17890,
            token: String::new(),
            pc_name: default_pc_name(),
            model_dir: default_model_dir(),
            num_threads: 4,
            paste_method: "auto".to_string(),
            restore_clipboard: true,
            clipboard_smart_restore: true,
            restore_delay_ms: 250,
            default_mode: "light".to_string(),
            keep_history: true,
            warmup: true,
            hotkey_enabled: true,
            notify_balloon: true,
            notify_popup: true,
            notify_sound: true,
            notify_flash: true,
            notify_toast: true,
            llm_enabled: false,
            llm_model: String::new(),
            llm_threads: 4,
            llm_timeout_ms: 9000,
            online_enabled: false,
            online_provider: "deepseek".to_string(),
            online_base_url: DEEPSEEK_BASE_URL.to_string(),
            online_model: DEEPSEEK_MODEL.to_string(),
            online_daily_limit: ONLINE_DAILY_LIMIT_DEFAULT,
            max_audio_seconds: 60,
            max_audio_bytes: 2 * 1024 * 1024,
            rules: json!({}),
            paused: false,
            dry_run: false,
        }
    }
}

fn j_str(v: &Value) -> Option<String> {
    v.as_str().map(|s| s.to_string())
}

fn j_bool(v: &Value, key: &str, default: bool) -> bool {
    v.get(key).and_then(|x| x.as_bool()).unwrap_or(default)
}

fn j_int(v: &Value, key: &str) -> Option<i64> {
    let x = v.get(key)?;
    if let Some(i) = x.as_i64() {
        return Some(i);
    }
    if let Some(u) = x.as_u64() {
        return Some(u as i64);
    }
    if let Some(f) = x.as_f64() {
        return Some(f as i64);
    }
    if let Some(s) = x.as_str() {
        return s.trim().parse::<i64>().ok();
    }
    None
}

impl Config {
    /// 宽松解析（与 Python 版 _sanitize 一致）：坏字段回退默认，不丢 token 等好字段。
    pub fn from_json_value(v: &Value) -> Self {
        let mut cfg = Config::default();
        let Some(obj) = v.as_object() else {
            cfg.sanitize();
            return cfg;
        };
        if let Some(h) = obj.get("host").and_then(j_str) {
            if !h.trim().is_empty() {
                cfg.host = h.trim().to_string();
            }
        }
        if let Some(p) = j_int(v, "port") {
            if (1..=65535).contains(&p) {
                cfg.port = p as u16;
            }
        }
        if let Some(t) = obj.get("token").and_then(j_str) {
            if !t.trim().is_empty() {
                cfg.token = t.trim().to_string();
            }
        }
        if let Some(n) = obj.get("pc_name").and_then(j_str) {
            if !n.trim().is_empty() {
                cfg.pc_name = n.trim().to_string();
            }
        }
        if let Some(m) = obj.get("model_dir").and_then(j_str) {
            if !m.trim().is_empty() {
                cfg.model_dir = m;
            }
        }
        if let Some(n) = j_int(v, "num_threads") {
            cfg.num_threads = n.clamp(1, 16) as u32;
        }
        if let Some(p) = obj.get("paste_method").and_then(j_str) {
            if PASTE_METHODS.contains(&p.as_str()) {
                cfg.paste_method = p;
            }
        }
        cfg.restore_clipboard = j_bool(v, "restore_clipboard", cfg.restore_clipboard);
        cfg.clipboard_smart_restore = j_bool(v, "clipboard_smart_restore", cfg.clipboard_smart_restore);
        if let Some(d) = j_int(v, "restore_delay_ms") {
            cfg.restore_delay_ms = d.clamp(0, 5000) as u32;
        }
        if let Some(m) = obj.get("default_mode").and_then(j_str) {
            if MODES.contains(&m.as_str()) {
                cfg.default_mode = m;
            }
        }
        cfg.keep_history = j_bool(v, "keep_history", cfg.keep_history);
        cfg.warmup = j_bool(v, "warmup", cfg.warmup);
        cfg.hotkey_enabled = j_bool(v, "hotkey_enabled", cfg.hotkey_enabled);
        cfg.notify_balloon = j_bool(v, "notify_balloon", cfg.notify_balloon);
        cfg.notify_popup = j_bool(v, "notify_popup", cfg.notify_popup);
        cfg.notify_sound = j_bool(v, "notify_sound", cfg.notify_sound);
        cfg.notify_flash = j_bool(v, "notify_flash", cfg.notify_flash);
        cfg.notify_toast = j_bool(v, "notify_toast", cfg.notify_toast);
        cfg.llm_enabled = j_bool(v, "llm_enabled", cfg.llm_enabled);
        if let Some(m) = obj.get("llm_model").and_then(j_str) {
            cfg.llm_model = m.trim().to_string();
        }
        if let Some(t) = j_int(v, "llm_threads") {
            cfg.llm_threads = t.clamp(1, 16) as u32;
        }
        if let Some(t) = j_int(v, "llm_timeout_ms") {
            cfg.llm_timeout_ms = t.clamp(1500, 20000) as u32;
        }
        cfg.online_enabled = j_bool(v, "online_enabled", cfg.online_enabled);
        if let Some(p) = obj.get("online_provider").and_then(j_str) {
            let p = p.trim().to_ascii_lowercase();
            if ONLINE_PROVIDERS.contains(&p.as_str()) {
                cfg.online_provider = p;
            }
        }
        if let Some(b) = obj.get("online_base_url").and_then(j_str) {
            cfg.online_base_url = b.trim().to_string();
        }
        if let Some(m) = obj.get("online_model").and_then(j_str) {
            cfg.online_model = m.trim().to_string();
        }
        if let Some(n) = j_int(v, "online_daily_limit") {
            cfg.online_daily_limit = n.clamp(1, ONLINE_DAILY_LIMIT_MAX as i64) as u32;
        }
        if let Some(s) = j_int(v, "max_audio_seconds") {
            cfg.max_audio_seconds = s.clamp(1, 60) as u32;
        }
        if let Some(b) = j_int(v, "max_audio_bytes") {
            cfg.max_audio_bytes = b.max(1024) as usize;
        }
        if let Some(r) = obj.get("rules") {
            if r.is_object() {
                cfg.rules = r.clone();
            }
        }
        cfg.sanitize();
        cfg
    }

    pub fn sanitize(&mut self) {
        let d = Config::default();
        if self.host.trim().is_empty() {
            self.host = d.host;
        }
        if self.port == 0 {
            self.port = d.port;
        }
        if self.token.trim().is_empty() {
            self.token = new_token();
        }
        self.token = self.token.trim().to_string();
        if self.pc_name.trim().is_empty() {
            self.pc_name = d.pc_name;
        }
        if !PASTE_METHODS.contains(&self.paste_method.as_str()) {
            self.paste_method = "auto".to_string();
        }
        if !MODES.contains(&self.default_mode.as_str()) {
            self.default_mode = "light".to_string();
        }
        self.num_threads = self.num_threads.clamp(1, 16);
        self.llm_model = self.llm_model.trim().to_string();
        self.llm_threads = self.llm_threads.clamp(1, 16);
        if self.llm_timeout_ms == 0 {
            self.llm_timeout_ms = 9000;
        }
        self.llm_timeout_ms = self.llm_timeout_ms.clamp(1500, 20000);
        if !ONLINE_PROVIDERS.contains(&self.online_provider.as_str()) {
            self.online_provider = "deepseek".to_string();
        }
        self.online_base_url = self.online_base_url.trim().to_string();
        self.online_model = self.online_model.trim().to_string();
        if self.online_provider == "deepseek" {
            self.online_base_url = DEEPSEEK_BASE_URL.to_string();
            self.online_model = DEEPSEEK_MODEL.to_string();
        } else {
            if self.online_base_url.is_empty() {
                self.online_base_url = DEEPSEEK_BASE_URL.to_string();
            }
            if self.online_model.is_empty() {
                self.online_model = DEEPSEEK_MODEL.to_string();
            }
        }
        if self.online_daily_limit == 0 {
            self.online_daily_limit = ONLINE_DAILY_LIMIT_DEFAULT;
        }
        self.online_daily_limit = self.online_daily_limit.clamp(1, ONLINE_DAILY_LIMIT_MAX);
        self.restore_delay_ms = self.restore_delay_ms.min(5000);
        self.max_audio_seconds = self.max_audio_seconds.clamp(1, 60);
        if self.max_audio_bytes < 1024 {
            self.max_audio_bytes = 1024;
        }
        if !self.rules.is_object() {
            self.rules = json!({});
        }
    }

    pub fn to_json_value(&self) -> Value {
        let mut v = serde_json::to_value(self).unwrap_or_else(|_| json!({}));
        if let Some(obj) = v.as_object_mut() {
            // 清理可能带出的运行时字段
            obj.remove("paused");
            obj.remove("dry_run");
        }
        v
    }
}

pub fn save_config(cfg: &Config, path: &Path) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let text = serde_json::to_string_pretty(&cfg.to_json_value()).map_err(|e| e.to_string())?;
    let tmp = path.with_extension("json.tmp");
    std::fs::write(&tmp, text).map_err(|e| e.to_string())?;
    std::fs::rename(&tmp, path).map_err(|e| e.to_string())?;
    Ok(())
}

fn read_json_file(path: &Path) -> Option<Value> {
    let text = std::fs::read_to_string(path).ok()?;
    // 兼容 Windows PowerShell 写出的 UTF-8 BOM 文件
    let text = text.trim_start_matches('\u{feff}');
    serde_json::from_str::<Value>(text).ok()
}

/// 读取 config.json；不存在则尝试迁移旧 pc\config.json，否则生成默认（含随机 token）并写回。
pub fn load_config(path: &Path) -> Config {
    let mut cfg = if let Some(v) = read_json_file(path) {
        Config::from_json_value(&v)
    } else {
        let legacy = project_pc_dir().join("config.json");
        if let Some(v) = read_json_file(&legacy) {
            log::info!(target: "shunyu", "[config] 已从旧配置迁移: {} -> {}", legacy.display(), path.display());
            Config::from_json_value(&v)
        } else {
            let mut c = Config::default();
            c.sanitize();
            c
        }
    };
    cfg.sanitize();
    if let Err(e) = save_config(&cfg, path) {
        log::warn!(target: "shunyu", "[config] 保存失败: {e}");
    }
    cfg
}

pub fn reset_token(cfg: &mut Config, path: &Path) -> String {
    cfg.token = new_token();
    let _ = save_config(cfg, path);
    cfg.token.clone()
}

/// 把配置对象转换为给前端/同步用的 JSON 对象（保留以后扩展用）。
pub fn config_summary(cfg: &Config) -> Value {
    let mut m = Map::new();
    m.insert("version".into(), json!(VERSION));
    m.insert("host".into(), json!(cfg.host));
    m.insert("port".into(), json!(cfg.port));
    m.insert("pc_name".into(), json!(cfg.pc_name));
    Value::Object(m)
}

// ---------------------------------------------------------------- 本机 IP（配对窗口 / 诊断）

#[derive(Clone, Debug)]
pub struct LocalIp {
    pub ip: String,
    pub adapter: String,
    pub bucket: u8,
    pub is_default_route: bool,
}

const VIRTUAL_HINTS: &[&str] = &[
    "vmware", "virtualbox", "vbox", "hyper-v", "vethernet", "wsl", "docker", "loopback", "tailscale",
    "zerotier", "wireguard", "wintun", "tap-", "tun", "utun", "npcap", "bluetooth", "clash", "mihomo",
    "meta", "nodebabylink", "wghub", "vpn", "teredo", "isatap", "pseudo", "wan miniport", "sangfor",
    "easyconnect",
];
const WIFI_HINTS: &[&str] = &["wlan", "wi-fi", "wifi", "wireless", "无线"];
const WIRED_HINTS: &[&str] = &["以太网", "ethernet", "eth", "lan", "本地连接"];

fn is_virtual_adapter(adapter: &str) -> bool {
    let low = adapter.to_lowercase();
    VIRTUAL_HINTS.iter().any(|h| low.contains(h))
}

fn bucket_of(adapter: &str) -> u8 {
    let low = adapter.to_lowercase();
    if WIFI_HINTS.iter().any(|h| low.contains(h)) {
        10
    } else if WIRED_HINTS.iter().any(|h| low.contains(h)) {
        20
    } else {
        30
    }
}

fn is_private_ipv4(ip: &std::net::Ipv4Addr) -> bool {
    let o = ip.octets();
    if o[0] == 127 || (o[0] == 169 && o[1] == 254) || (o[0] == 100 && (64..=127).contains(&o[1])) {
        return false;
    }
    o[0] == 10 || (o[0] == 172 && (16..=31).contains(&o[1])) || (o[0] == 192 && o[1] == 168)
}

fn default_route_ip() -> Option<String> {
    let sock = std::net::UdpSocket::bind("0.0.0.0:0").ok()?;
    sock.connect("8.8.8.8:80").ok()?;
    let ip = sock.local_addr().ok()?.ip();
    if ip.is_loopback() {
        None
    } else {
        Some(ip.to_string())
    }
}

/// 把 get_if_addrs 返回的网卡 GUID 名称映射为 Windows 友好名称（如“以太网 / WLAN”）。
fn adapter_friendly_names() -> &'static std::collections::HashMap<String, String> {
    static CACHE: std::sync::OnceLock<std::collections::HashMap<String, String>> = std::sync::OnceLock::new();
    CACHE.get_or_init(|| {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x08000000;
        let mut map = std::collections::HashMap::new();
        let out = std::process::Command::new("powershell.exe")
            .args([
                "-NoProfile",
                "-Command",
                r#"[Console]::OutputEncoding=[System.Text.Encoding]::UTF8; Get-NetAdapter -ErrorAction SilentlyContinue | ForEach-Object { "$($_.Name)|$($_.InterfaceGuid)" }"#,
            ])
            .creation_flags(CREATE_NO_WINDOW)
            .output();
        if let Ok(o) = out {
            for line in String::from_utf8_lossy(&o.stdout).lines() {
                if let Some((name, guid)) = line.split_once('|') {
                    let g = guid.trim().trim_matches(|c| c == '{' || c == '}').to_lowercase();
                    let n = name.trim();
                    if !g.is_empty() && !n.is_empty() {
                        map.insert(g, n.to_string());
                    }
                }
            }
        }
        map
    })
}

fn resolve_adapter_name(raw: &str) -> String {
    let key = raw.trim().trim_matches(|c| c == '{' || c == '}').to_lowercase();
    adapter_friendly_names().get(&key).cloned().unwrap_or_else(|| raw.to_string())
}

/// 列出本机候选 IPv4（给配对窗口用）：过滤虚拟网卡、按 Wi‑Fi → 有线 → 其他排序，推荐项在前。
pub fn list_local_ips() -> Vec<LocalIp> {
    let default_ip = default_route_ip();
    let mut candidates: Vec<(LocalIp, bool)> = Vec::new();
    if let Ok(ifaces) = get_if_addrs::get_if_addrs() {
        for iface in ifaces {
            if let get_if_addrs::IfAddr::V4(v4) = iface.addr {
                if !is_private_ipv4(&v4.ip) {
                    continue;
                }
                let ip = v4.ip.to_string();
                let adapter = resolve_adapter_name(&iface.name);
                let virt = is_virtual_adapter(&adapter);
                candidates.push((
                    LocalIp {
                        ip: ip.clone(),
                        adapter: adapter.clone(),
                        bucket: bucket_of(&adapter),
                        is_default_route: default_ip.as_deref() == Some(ip.as_str()),
                    },
                    virt,
                ));
            }
        }
    }
    let real: Vec<(LocalIp, bool)> = candidates.iter().filter(|(_, v)| !*v).cloned().collect();
    let chosen: Vec<LocalIp> = if real.is_empty() {
        candidates.into_iter().map(|(c, _)| c).collect()
    } else {
        real.into_iter().map(|(c, _)| c).collect()
    };
    let mut uniq: Vec<LocalIp> = Vec::new();
    for c in chosen {
        if !uniq.iter().any(|x| x.ip == c.ip) {
            uniq.push(c);
        }
    }
    if uniq.is_empty() {
        if let Some(ip) = default_ip {
            uniq.push(LocalIp {
                ip,
                adapter: hostname::get().ok().and_then(|s| s.into_string().ok()).unwrap_or_default(),
                bucket: 30,
                is_default_route: true,
            });
        }
    }
    uniq.sort_by(|a, b| {
        (a.bucket, !a.is_default_route, &a.ip).cmp(&(b.bucket, !b.is_default_route, &b.ip))
    });
    uniq
}
