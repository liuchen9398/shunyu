//! 原生系统托盘（tray-icon + muda），独立线程运行 Win32 消息循环；
//! 关闭主窗口后仍可由托盘操作；状态点图标（绿=服务中 / 灰=已暂停 / 琥珀=加载模型 / 红=异常）。

use crate::autostart;
use crate::config::VERSION;
use crate::diag::export_diagnostics;
use crate::notify::ReceiveEvent;
use crate::runtime::Runtime;
use crate::store::now_ts;
use eframe::egui;
use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tray_icon::menu::{CheckMenuItem, Menu, MenuEvent, MenuItem, PredefinedMenuItem};
use tray_icon::{MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent};

const ICON_PNG: &[u8] = include_bytes!("../../design/assets/app-icon.png");
pub const WINDOW_TITLE: &str = "瞬语";

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Pane {
    Overview,
    Pairing,
    Dictionary,
    History,
    Settings,
}

pub struct SharedUi {
    pub seen_ts: Mutex<f64>,
    pub requested_pane: Mutex<Option<Pane>>,
    pub exiting: AtomicBool,
    pub tray_ready: AtomicBool,
    pub toast: Mutex<Option<(String, Instant)>>,
    /// HTTP 线程写入、托盘线程消费的手机内容到达提醒队列。
    pub notices: Mutex<VecDeque<ReceiveEvent>>,
}

impl SharedUi {
    pub fn new() -> Self {
        Self {
            seen_ts: Mutex::new(now_ts()),
            requested_pane: Mutex::new(None),
            exiting: AtomicBool::new(false),
            tray_ready: AtomicBool::new(false),
            toast: Mutex::new(None),
            notices: Mutex::new(VecDeque::new()),
        }
    }

    pub fn set_toast(&self, msg: impl Into<String>) {
        if let Ok(mut t) = self.toast.lock() {
            *t = Some((msg.into(), Instant::now()));
        }
    }

    pub fn push_notice(&self, ev: ReceiveEvent) {
        if let Ok(mut q) = self.notices.lock() {
            q.push_back(ev);
            while q.len() > 16 {
                q.pop_front();
            }
        }
    }

    pub fn open_pane(&self, pane: Pane) {
        if let Ok(mut p) = self.requested_pane.lock() {
            *p = Some(pane);
        }
        if pane == Pane::History {
            if let Ok(mut s) = self.seen_ts.lock() {
                *s = now_ts();
            }
        }
    }
}

pub fn window_icon_rgba(size: u32) -> (Vec<u8>, u32, u32) {
    let img = image::load_from_memory_with_format(ICON_PNG, image::ImageFormat::Png)
        .map(|i| i.to_rgba8())
        .unwrap_or_else(|_| image::RgbaImage::new(size, size));
    let resized = image::imageops::resize(&img, size, size, image::imageops::FilterType::Lanczos3);
    (resized.into_raw(), size, size)
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum TrayState {
    Loading,
    Active,
    Paused,
    Error,
}

fn state_of(rt: &Runtime) -> TrayState {
    if rt.model_error().is_some() {
        return TrayState::Error;
    }
    let server_err = rt.server_state.lock().map(|s| s.error.is_some()).unwrap_or(false);
    if server_err {
        return TrayState::Error;
    }
    if rt.paused() {
        return TrayState::Paused;
    }
    if rt.model_loading() {
        return TrayState::Loading;
    }
    if !rt.model_ready() {
        return TrayState::Error;
    }
    TrayState::Active
}

fn tooltip_for(rt: &Runtime) -> String {
    let port = rt.config().port;
    if let Some(st) = rt.server_state.lock().ok() {
        if st.error.is_some() {
            return format!("瞬语 — 服务启动失败 :{port}");
        }
    }
    if rt.model_error().is_some() {
        return format!("瞬语 — 模型加载失败 :{port}");
    }
    if rt.paused() {
        return format!("瞬语 — 已暂停 :{port}");
    }
    if rt.model_loading() {
        return format!("瞬语 — 正在加载模型… :{port}");
    }
    format!("瞬语 — 服务中 :{port}")
}

fn dot_color(state: TrayState) -> (u8, u8, u8) {
    match state {
        TrayState::Active => (99, 213, 154),
        TrayState::Paused => (150, 150, 150),
        TrayState::Loading => (255, 155, 61),
        TrayState::Error => (255, 93, 80),
    }
}

fn tray_icon_for(state: TrayState) -> Result<tray_icon::Icon, String> {
    let size = 64u32;
    let img = image::load_from_memory_with_format(ICON_PNG, image::ImageFormat::Png)
        .map(|i| i.to_rgba8())
        .unwrap_or_else(|_| image::RgbaImage::new(size, size));
    let mut img = image::imageops::resize(&img, size, size, image::imageops::FilterType::Lanczos3);
    let (cr, cg, cb) = dot_color(state);
    let cx = size as i32 - 11;
    let cy = size as i32 - 11;
    let (ring, r) = (11.0f32, 8.5f32);
    for y in 0..size as i32 {
        for x in 0..size as i32 {
            let dx = (x - cx) as f32;
            let dy = (y - cy) as f32;
            let d = (dx * dx + dy * dy).sqrt();
            if d <= ring {
                let px = img.get_pixel_mut(x as u32, y as u32);
                if d <= r {
                    *px = image::Rgba([cr, cg, cb, 255]);
                } else {
                    *px = image::Rgba([15, 21, 18, 255]);
                }
            }
        }
    }
    tray_icon::Icon::from_rgba(img.into_raw(), size, size).map_err(|e| e.to_string())
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

/// 显示并置前主窗口（窗口被隐藏到托盘后也能用）。
pub fn show_window(ctx: &egui::Context) {
    ctx.send_viewport_cmd(egui::ViewportCommand::Visible(true));
    let hwnd = unsafe {
        windows_sys::Win32::UI::WindowsAndMessaging::FindWindowW(
            std::ptr::null(),
            wide(WINDOW_TITLE).as_ptr(),
        )
    };
    if !hwnd.is_null() {
        unsafe {
            use windows_sys::Win32::UI::WindowsAndMessaging::{
                SetForegroundWindow, ShowWindow, SW_SHOW, SW_SHOWNORMAL,
            };
            ShowWindow(hwnd, SW_SHOWNORMAL);
            ShowWindow(hwnd, SW_SHOW);
            SetForegroundWindow(hwnd);
        }
    }
    ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
    ctx.request_repaint();
}

fn pump_messages() {
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        DispatchMessageW, PeekMessageW, TranslateMessage, MSG, PM_REMOVE,
    };
    unsafe {
        let mut msg: MSG = std::mem::zeroed();
        while PeekMessageW(&mut msg, std::ptr::null_mut(), 0, 0, PM_REMOVE) > 0 {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
}

pub fn spawn_tray(runtime: Arc<Runtime>, shared: Arc<SharedUi>, ctx: egui::Context) -> std::thread::JoinHandle<()> {
    std::thread::Builder::new()
        .name("shunyu-tray".to_string())
        .spawn(move || tray_thread(runtime, shared, ctx))
        .unwrap_or_else(|e| {
            log::error!(target: "shunyu", "[tray] 无法启动托盘线程: {e}");
            std::thread::spawn(|| {})
        })
}

fn tray_thread(runtime: Arc<Runtime>, shared: Arc<SharedUi>, ctx: egui::Context) {
    let menu = Menu::new();
    let show_item = MenuItem::with_id("show", "打开主窗口", true, None);
    let sep1 = PredefinedMenuItem::separator();
    let pause_item = CheckMenuItem::with_id("pause", "暂停接收（Ctrl+Alt+Space）", true, runtime.paused(), None);
    let sep2 = PredefinedMenuItem::separator();
    let history_item = MenuItem::with_id("history", "记录", true, None);
    let pair_item = MenuItem::with_id("pair", "配对新设备", true, None);
    let dict_item = MenuItem::with_id("dict", "词典与热词", true, None);
    let settings_item = MenuItem::with_id("settings", "设置", true, None);
    let sep3 = PredefinedMenuItem::separator();
    let diag_item = MenuItem::with_id("diag", "导出诊断日志", true, None);
    let logs_item = MenuItem::with_id("logs", "打开日志目录", true, None);
    let sep4 = PredefinedMenuItem::separator();
    let autostart_item = CheckMenuItem::with_id("autostart", "开机自动启动", true, autostart::is_enabled(), None);
    let quit_item = MenuItem::with_id("quit", "退出", true, None);
    let items_ok = menu
        .append(&show_item)
        .and_then(|_| menu.append(&sep1))
        .and_then(|_| menu.append(&pause_item))
        .and_then(|_| menu.append(&sep2))
        .and_then(|_| menu.append(&history_item))
        .and_then(|_| menu.append(&pair_item))
        .and_then(|_| menu.append(&dict_item))
        .and_then(|_| menu.append(&settings_item))
        .and_then(|_| menu.append(&sep3))
        .and_then(|_| menu.append(&diag_item))
        .and_then(|_| menu.append(&logs_item))
        .and_then(|_| menu.append(&sep4))
        .and_then(|_| menu.append(&autostart_item))
        .and_then(|_| menu.append(&quit_item));
    if let Err(e) = items_ok {
        log::error!(target: "shunyu", "[tray] 构建托盘菜单失败: {e}");
        return;
    }

    let initial_state = state_of(&runtime);
    let initial_tooltip = tooltip_for(&runtime);
    let icon = match tray_icon_for(initial_state) {
        Ok(i) => i,
        Err(e) => {
            log::error!(target: "shunyu", "[tray] 生成托盘图标失败: {e}");
            return;
        }
    };
    let tray: TrayIcon = match TrayIconBuilder::new()
        .with_menu(Box::new(menu))
        .with_tooltip(initial_tooltip.clone())
        .with_icon(icon)
        .with_menu_on_left_click(false)
        .build()
    {
        Ok(t) => t,
        Err(e) => {
            log::error!(target: "shunyu", "[tray] 添加托盘图标失败: {e}");
            return;
        }
    };
    shared.tray_ready.store(true, Ordering::SeqCst);
    log::info!(target: "shunyu", "[tray] 托盘图标已添加（{VERSION}）");
    // 手机内容到达提醒：复用托盘图标显示气泡（tray-icon 0.29 进程内首个图标 uID=1，先探测确认，失败回退 1）
    let tray_hwnd = tray.window_handle() as isize;
    let tray_uid = match crate::notify::probe_tray_icon_id(tray_hwnd) {
        Some(uid) => {
            log::info!(target: "shunyu", "[notify] 托盘图标 uID 探测={uid}");
            uid
        }
        None => {
            log::warn!(target: "shunyu", "[notify] 托盘图标 uID 探测失败，回退 1");
            1
        }
    };

    // 右下角置顶桌面通知浮层（不依赖系统通知设置；点击打开主窗口，5 秒自动隐藏）
    let mut notice = crate::notify::NoticeWindow::new();
    if notice.is_some() {
        log::info!(target: "shunyu", "[notify] 桌面通知浮层已就绪");
    } else {
        log::warn!(target: "shunyu", "[notify] 桌面通知浮层创建失败");
    }

    let mut last_state = initial_state;
    let mut last_tooltip = initial_tooltip;
    let mut last_paused = runtime.paused();
    let mut last_autostart = autostart::is_enabled();
    let mut last_history_label = String::new();

    while !shared.exiting.load(Ordering::SeqCst) {
        pump_messages();

        // 桌面通知浮层：到期隐藏；点击则打开主窗口
        if let Some(n) = notice.as_mut() {
            if n.tick() {
                show_window(&ctx);
            }
        }

        while let Ok(ev) = MenuEvent::receiver().try_recv() {
            match ev.id.as_ref() {
                "show" => show_window(&ctx),
                "pause" => {
                    runtime.toggle_paused();
                    ctx.request_repaint();
                }
                "history" => {
                    shared.open_pane(Pane::History);
                    show_window(&ctx);
                }
                "pair" => {
                    shared.open_pane(Pane::Pairing);
                    show_window(&ctx);
                }
                "dict" => {
                    shared.open_pane(Pane::Dictionary);
                    show_window(&ctx);
                }
                "settings" => {
                    shared.open_pane(Pane::Settings);
                    show_window(&ctx);
                }
                "diag" => match export_diagnostics(&runtime, None) {
                    Ok(path) => {
                        shared.set_toast(format!("诊断日志已导出：{}", path.display()));
                        let _ = std::process::Command::new("explorer")
                            .arg(format!("/select,{}", path.display()))
                            .spawn();
                    }
                    Err(e) => {
                        log::error!(target: "shunyu", "[diag] 导出失败: {e}");
                    }
                },
                "logs" => {
                    let dir = runtime.data_dir.join("logs");
                    let _ = std::fs::create_dir_all(&dir);
                    let _ = std::process::Command::new("explorer").arg(&dir).spawn();
                }
                "autostart" => {
                    autostart::set_enabled(!autostart::is_enabled());
                    ctx.request_repaint();
                }
                "quit" => {
                    shared.exiting.store(true, Ordering::SeqCst);
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                }
                _ => {}
            }
        }

        while let Ok(ev) = TrayIconEvent::receiver().try_recv() {
            match ev {
                TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. }
                | TrayIconEvent::DoubleClick { button: MouseButton::Left, .. } => show_window(&ctx),
                _ => {}
            }
        }

        // 手机内容到达提醒：系统气泡 + 提示音 + 任务栏闪烁（+ 窗口可见时应用内 toast）
        let notices: Vec<ReceiveEvent> = {
            let mut q = shared.notices.lock().unwrap();
            q.drain(..).collect()
        };
        if !notices.is_empty() {
            let cfg = runtime.config();
            let main_hwnd = crate::notify::find_window(WINDOW_TITLE);
            let shown = crate::notify::window_shown(main_hwnd);
            for ev in notices {
                let toast = if cfg.notify_toast && shown {
                    shared.set_toast(ev.toast_text());
                    true
                } else {
                    false
                };
                let popup = if cfg.notify_popup {
                    if let Some(n) = notice.as_mut() {
                        n.show(ev.kind.title(), &ev.detail);
                        true
                    } else {
                        false
                    }
                } else {
                    false
                };
                let balloon = if cfg.notify_balloon && tray_hwnd != 0 {
                    Some(crate::notify::show_balloon(tray_hwnd, tray_uid, ev.kind.title(), &ev.detail))
                } else {
                    None
                };
                let sound = if cfg.notify_sound { Some(crate::notify::play_notify_sound()) } else { None };
                let flash = if cfg.notify_flash && shown && !crate::notify::window_is_foreground(main_hwnd) {
                    crate::notify::flash_taskbar(main_hwnd)
                } else {
                    false
                };
                log::info!(
                    target: "shunyu",
                    "[notify] kind={} chars={} toast={} popup={} balloon={:?} sound={:?} flash={} shown={}",
                    ev.kind.key(),
                    ev.detail.chars().count(),
                    toast,
                    popup,
                    balloon,
                    sound,
                    flash,
                    shown
                );
            }
            ctx.request_repaint();
        }

        // 同步托盘状态（暂停/模型/未读/自启）
        let state = state_of(&runtime);
        if state != last_state {
            if let Ok(icon) = tray_icon_for(state) {
                let _ = tray.set_icon(Some(icon));
            }
            last_state = state;
        }
        let tooltip = tooltip_for(&runtime);
        if tooltip != last_tooltip {
            let _ = tray.set_tooltip(Some(&tooltip));
            last_tooltip = tooltip;
        }
        let paused = runtime.paused();
        if paused != last_paused {
            pause_item.set_checked(paused);
            last_paused = paused;
        }
        let auto = autostart::is_enabled();
        if auto != last_autostart {
            autostart_item.set_checked(auto);
            last_autostart = auto;
        }
        let unseen = {
            let seen = *shared.seen_ts.lock().unwrap();
            runtime.history_list().iter().filter(|h| h.ts > seen).count()
        };
        let label = if unseen > 0 { format!("记录（{unseen} 条新）") } else { "记录".to_string() };
        if label != last_history_label {
            history_item.set_text(&label);
            last_history_label = label;
        }

        std::thread::sleep(Duration::from_millis(80));
    }
    drop(tray); // 移除托盘图标
    shared.tray_ready.store(false, Ordering::SeqCst);
    log::info!(target: "shunyu", "[tray] 托盘已退出");
}
