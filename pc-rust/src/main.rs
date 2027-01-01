//! 瞬语 — Rust 原生 Windows 客户端（0.4.0-native）
//! 入口：日志 → 单实例 → 配置 → Runtime（后台加载模型）→ HTTP 服务 → 原生界面 + 托盘。
#![cfg_attr(not(test), windows_subsystem = "windows")]

mod asr;
mod autostart;
mod config;
mod diag;
mod discovery;
mod firewall;
mod inbox;
mod inject;
mod llm;
mod logger;
mod notify;
mod online;
mod rules;
mod runtime;
mod server;
mod single_instance;
mod store;
mod text;
mod theme;
mod tray;
mod ui;

use std::sync::atomic::Ordering;
use std::sync::Arc;

fn main() {
    logger::init();
    logger::install_panic_hook();
    let args: Vec<String> = std::env::args().collect();
    let minimized = args.iter().any(|a| a == "--minimized");
    log::info!(target: "shunyu", "========== 瞬语 {} 启动（Rust 原生） ==========", config::VERSION);

    let instance = match single_instance::acquire() {
        Some(g) => g,
        None => {
            log::info!(target: "shunyu", "已有实例在运行，唤起已有窗口");
            single_instance::focus_existing();
            return;
        }
    };

    autostart::refresh_if_enabled();

    let data_dir = config::data_dir();
    let cfg_path = data_dir.join("config.json");
    let cfg = config::load_config(&cfg_path);
    log::info!(
        target: "shunyu",
        "配置 {} · 监听 {}:{} · 模型目录 {} · 线程 {} · 预热 {} · 粘贴 {}",
        cfg_path.display(), cfg.host, cfg.port, cfg.model_dir, cfg.num_threads, cfg.warmup, cfg.paste_method
    );

    // Runtime 先创建并在后台线程加载模型；HTTP 服务立即启动（health 可用，识别请求会等待模型就绪）
    let shared = Arc::new(tray::SharedUi::new());
    let runtime = runtime::Runtime::new(cfg.clone(), cfg_path, data_dir.clone(), None, true);
    {
        // 手机成功投递文本/语音/文件时，把提醒事件交给托盘线程（气泡 + 提示音 + 任务栏闪烁 + toast）
        let sh = shared.clone();
        runtime.set_receive_listener(move |ev| sh.push_notice(ev));
    }
    let t_http = std::time::Instant::now();
    server::spawn_http(runtime.clone(), cfg.host.clone(), cfg.port);
    log::info!(target: "shunyu", "HTTP 启动请求已提交（{:.1} ms）", t_http.elapsed().as_secs_f64() * 1000.0);

    let result = ui::run(runtime.clone(), shared.clone(), minimized);
    runtime.shutdown();
    shared.exiting.store(true, Ordering::SeqCst);
    drop(instance);
    log::info!(target: "shunyu", "========== 瞬语 退出 ==========");
    if let Err(e) = result {
        log::error!(target: "shunyu", "界面运行失败: {e}");
    }
}
