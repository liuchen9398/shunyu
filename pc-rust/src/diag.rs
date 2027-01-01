//! 诊断日志导出（zip：脱敏 summary.txt + logs/，不含 Token/历史文本/设备 ID/词典原文）。

use crate::config::{self, VERSION};
use crate::inject;
use crate::online;
use crate::runtime::Runtime;
use std::io::Write;
use std::path::{Path, PathBuf};
use winreg::enums::HKEY_CURRENT_USER;
use winreg::RegKey;

fn expand_env(raw: &str) -> String {
    let mut out = String::new();
    let mut rest = raw;
    while let Some(start) = rest.find('%') {
        out.push_str(&rest[..start]);
        let after = &rest[start + 1..];
        if let Some(end) = after.find('%') {
            let name = &after[..end];
            if let Ok(v) = std::env::var(name) {
                out.push_str(&v);
            } else {
                out.push('%');
                out.push_str(name);
                out.push('%');
            }
            rest = &after[end + 1..];
        } else {
            out.push_str(&rest[start..]);
            rest = "";
        }
    }
    out.push_str(rest);
    out
}

pub fn desktop_dir() -> PathBuf {
    if let Ok(key) = RegKey::predef(HKEY_CURRENT_USER)
        .open_subkey(r"Software\Microsoft\Windows\CurrentVersion\Explorer\User Shell Folders")
    {
        if let Ok(raw) = key.get_value::<String, _>("Desktop") {
            let p = PathBuf::from(expand_env(&raw));
            if p.is_dir() {
                return p;
            }
        }
    }
    let home = std::env::var("USERPROFILE").map(PathBuf::from).unwrap_or_else(|_| PathBuf::from("."));
    for c in [home.join("Desktop"), home.join("OneDrive").join("Desktop")] {
        if c.is_dir() {
            return c;
        }
    }
    home
}

fn log_file_for(runtime: &Runtime) -> PathBuf {
    runtime.data_dir.join("logs").join("shunyu.log")
}

fn summary(runtime: &Runtime, cfg: &config::Config, lp: &Path) -> String {
    let mut s = String::new();
    let add = |s: &mut String, line: String| {
        s.push_str(&line);
        s.push('\n');
    };
    add(&mut s, "瞬语 诊断摘要（自动生成；不含配对 Token、历史文本原文、设备 ID 与音频）".to_string());
    add(&mut s, "=".repeat(62));
    add(&mut s, format!("生成时间    : {}", chrono::Local::now().format("%Y-%m-%d %H:%M:%S")));
    add(&mut s, format!("客户端版本  : {VERSION}（Rust 原生）"));
    add(&mut s, format!("系统        : {} {}", std::env::consts::OS, std::env::consts::ARCH));
    add(&mut s, format!("主机名      : {}", cfg.pc_name));
    add(&mut s, String::new());
    add(&mut s, "[服务]".to_string());
    add(&mut s, format!("监听        : {}:{}", cfg.host, cfg.port));
    let (started, err) = runtime
        .server_state
        .lock()
        .map(|st| (st.started, st.error.clone()))
        .unwrap_or((false, None));
    add(&mut s, format!("运行状态    : paused={} dry_run={} server_started={} server_error={:?}", runtime.paused(), cfg.dry_run, started, err));
    add(&mut s, format!("配对 Token  : 已隐藏（长度 {}）", cfg.token.chars().count()));
    add(&mut s, format!("全局热键    : {}（Ctrl+Alt+Space）", if cfg.hotkey_enabled { "开启" } else { "关闭" }));
    add(&mut s, String::new());
    add(&mut s, "[模型]".to_string());
    let (load_ms, warmup_ms) = runtime.model_metrics();
    add(&mut s, format!("模型目录    : {}", cfg.model_dir));
    add(&mut s, format!("目录存在    : {}", Path::new(&cfg.model_dir).is_dir()));
    add(&mut s, format!("线程数      : {}", cfg.num_threads));
    add(&mut s, format!("加载耗时    : {load_ms:.1} ms"));
    add(&mut s, format!("预热耗时    : {warmup_ms:.1} ms  (warmup={})", cfg.warmup));
    add(&mut s, format!("模型就绪    : {}  错误={:?}", runtime.model_ready(), runtime.model_error()));
    let llm_st = runtime.llm.ui_status(cfg);
    add(&mut s, format!(
        "本地润色    : enabled={} model={} threads={} verified={} loaded={} runtime={} error={:?}",
        cfg.llm_enabled, llm_st.model_id, cfg.llm_threads, llm_st.verified, llm_st.loaded, llm_st.runtime_found, llm_st.last_error
    ));
    let online_st = runtime.online.health(cfg);
    add(&mut s, format!(
        "在线整理    : enabled={} provider={} model={} state={} today={}/{} tokens={} cost_yuan={:.6}",
        cfg.online_enabled,
        online::provider(cfg),
        online::model(cfg),
        online_st["state"].as_str().unwrap_or("-"),
        online_st["today"]["calls"].as_u64().unwrap_or(0),
        online_st["daily_limit"].as_u64().unwrap_or(0),
        online_st["today"]["prompt_tokens"].as_u64().unwrap_or(0)
            + online_st["today"]["completion_tokens"].as_u64().unwrap_or(0),
        online_st["today"]["cost_yuan"].as_f64().unwrap_or(0.0),
    ));
    add(&mut s, format!("局域网发现  : mDNS={} service={}", if runtime.mdns_fullname().is_some() { "已广播" } else { "未广播" }, crate::discovery::SERVICE_TYPE));
    add(&mut s, String::new());
    add(&mut s, "[粘贴]".to_string());
    add(&mut s, format!("方式        : {}", cfg.paste_method));
    add(&mut s, format!("恢复剪贴板  : restore={}  smart={}  delay={}ms", cfg.restore_clipboard, cfg.clipboard_smart_restore, cfg.restore_delay_ms));
    add(&mut s, "粘贴保护    : 密码框/敏感程序/管理员窗口/无焦点 跳过自动粘贴".to_string());
    add(&mut s, format!("当前用户管理员: {}", inject::is_self_elevated()));
    add(&mut s, String::new());
    add(&mut s, "[规则与数据]".to_string());
    add(&mut s, format!("规则文件    : {}  (存在={})", runtime.rules_file.display(), runtime.rules_file.exists()));
    let engine = runtime.effective_rules();
    let templates: Vec<&str> = engine.templates.iter().map(|t| t.id.as_str()).collect();
    add(&mut s, format!(
        "规则摘要    : fillers={} dictionary={} templates={:?} commands={} max_chars={}",
        engine.filler_words.len(), engine.dictionary.len(), templates, engine.command_map.len(), engine.max_chars
    ));
    add(&mut s, format!("历史条数    : {}  (keep_history={})", runtime.history_list().len(), cfg.keep_history));
    add(&mut s, format!("收件箱条数  : {}", runtime.inbox_count()));
    add(&mut s, format!("已配对设备数: {}", runtime.device_count()));
    add(&mut s, String::new());
    add(&mut s, "[网络与防火墙]".to_string());
    for it in config::list_local_ips() {
        add(&mut s, format!("本机 IP     : {}  ({}{})", it.ip, it.adapter, if it.is_default_route { " · 当前上网" } else { "" }));
    }
    add(&mut s, format!("防火墙规则  : exists={}  (TCP {})", crate::firewall::firewall_rule_exists(cfg.port), cfg.port));
    add(&mut s, String::new());
    add(&mut s, "[日志文件]".to_string());
    add(&mut s, format!("日志路径    : {}", lp.display()));
    if let Ok(m) = std::fs::metadata(lp) {
        add(&mut s, format!("日志大小    : {} bytes", m.len()));
    }
    s
}

pub fn export_diagnostics(runtime: &Runtime, dest_dir: Option<&Path>) -> Result<PathBuf, String> {
    let dest = dest_dir.map(|p| p.to_path_buf()).unwrap_or_else(desktop_dir);
    std::fs::create_dir_all(&dest).map_err(|e| e.to_string())?;
    let cfg = runtime.config();
    let stamp = chrono::Local::now().format("%Y%m%d-%H%M%S").to_string();
    let zip_path = dest.join(format!("shunyu-diag-{stamp}.zip"));
    let lp = log_file_for(runtime);
    let text = summary(runtime, &cfg, &lp);
    let file = std::fs::File::create(&zip_path).map_err(|e| e.to_string())?;
    let mut zw = zip::ZipWriter::new(file);
    let opts = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
    zw.start_file("summary.txt", opts).map_err(|e| e.to_string())?;
    zw.write_all(text.as_bytes()).map_err(|e| e.to_string())?;
    let mut log_files: Vec<(String, PathBuf)> = Vec::new();
    if lp.exists() {
        log_files.push((format!("logs/{}", lp.file_name().unwrap_or_default().to_string_lossy()), lp.clone()));
        for i in 1..=3 {
            let name = format!("{}.{i}", lp.file_name().unwrap_or_default().to_string_lossy());
            let p = lp.with_file_name(&name);
            if p.exists() {
                log_files.push((format!("logs/{name}"), p));
            }
        }
    }
    for (arc, src) in &log_files {
        if let Ok(data) = std::fs::read(src) {
            zw.start_file(arc.as_str(), opts).map_err(|e| e.to_string())?;
            zw.write_all(&data).map_err(|e| e.to_string())?;
        }
    }
    zw.finish().map_err(|e| e.to_string())?;
    log::info!(target: "shunyu", "[diag] 诊断包已导出：{}（{} 个日志文件）", zip_path.display(), log_files.len());
    Ok(zip_path)
}
