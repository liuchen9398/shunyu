//! 原生桌面界面（egui/eframe，Win11 Fluent 风格）：单窗口 + 左侧导航，跟随系统深浅色与强调色。

use crate::autostart;
use crate::config::{self, Config, VERSION};
use crate::diag::export_diagnostics;
use crate::inbox::InboxItem;
use crate::llm;
use crate::online;
use crate::rules::{self, DictItem};
use crate::runtime::Runtime;
use crate::store::{HistoryItem, now_ts};
use crate::theme::{self, Palette};
use crate::tray::{Pane, SharedUi};
use eframe::egui::text::{LayoutJob, TextFormat};
use eframe::egui::{
    self, Align, Align2, Color32, CornerRadius, FontFamily, FontId, Frame, Label, Layout, Margin,
    RichText, ScrollArea, Sense, Stroke, TextEdit, TextureHandle, TextureOptions, Ui, Vec2,
};
use global_hotkey::hotkey::{Code, HotKey, Modifiers};
use global_hotkey::{GlobalHotKeyEvent, GlobalHotKeyManager, HotKeyState};
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::sync::mpsc::{Receiver, Sender};
use std::time::{Duration, Instant};

enum BgMsg {
    FwExists(bool),
    FwBlocked(Vec<String>),
    FwAdd(bool),
}

/// 后台检查防火墙：端口允许规则是否存在 + 是否存在针对当前程序 exe 的入站阻止规则。
fn spawn_firewall_check(tx: Sender<BgMsg>, port: u16, retry: bool) {
    std::thread::spawn(move || {
        // 启动瞬间系统可能仍在初始化网络/防火墙，首检失败时稍后重试一次
        let mut ok = crate::firewall::firewall_rule_exists(port);
        if retry && !ok {
            std::thread::sleep(Duration::from_millis(1200));
            ok = crate::firewall::firewall_rule_exists(port);
        }
        let blocked = crate::firewall::blocking_rules_for_current_exe();
        match &blocked {
            Some(list) if !list.is_empty() => {
                log::warn!(
                    target: "shunyu",
                    "[firewall] 入站允许规则 port={port} ok={ok} · 检测到程序级阻止规则 {list:?}（可在配对页/设置页点“修复防火墙规则…”清理）"
                );
            }
            Some(_) => {
                log::info!(target: "shunyu", "[firewall] 入站允许规则 port={port} ok={ok} · 无程序级阻止规则");
            }
            None => {
                log::warn!(target: "shunyu", "[firewall] 入站允许规则 port={port} ok={ok} · 阻止规则检测失败（netsh 无输出）");
            }
        }
        let _ = tx.send(BgMsg::FwExists(ok));
        if let Some(list) = blocked {
            let _ = tx.send(BgMsg::FwBlocked(list));
        }
    });
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Confirm {
    ResetToken,
    ClearHistory,
    ClearInbox,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum SettingsTab {
    General,
    Intelligence,
    Service,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum RecordFilter {
    All,
    Voice,
    Text,
    Image,
    Pdf,
}

impl RecordFilter {
    fn label(self) -> &'static str {
        match self {
            Self::All => "全部",
            Self::Voice => "语音",
            Self::Text => "文本",
            Self::Image => "图片",
            Self::Pdf => "PDF",
        }
    }

    fn matches(self, row: &RecordRow) -> bool {
        match (self, row) {
            (Self::All, _) => true,
            (Self::Voice, RecordRow::History(h)) => !h.id.starts_with("t_"),
            (Self::Text, RecordRow::History(h)) => h.id.starts_with("t_"),
            (Self::Image, RecordRow::Media(m)) => m.kind == "image",
            (Self::Pdf, RecordRow::Media(m)) => m.kind != "image",
            _ => false,
        }
    }
}

enum RecordRow {
    History(HistoryItem),
    Media(InboxItem),
}

/// 收件箱（图片/PDF）与历史记录（语音/文本）按时间合并。
fn merged_records(rt: &Runtime) -> Vec<RecordRow> {
    let mut rows: Vec<(f64, RecordRow)> = rt
        .history_list()
        .into_iter()
        .map(|h| (h.ts, RecordRow::History(h)))
        .collect();
    rows.extend(rt.inbox_list().into_iter().map(|m| (m.ts, RecordRow::Media(m))));
    rows.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap_or(std::cmp::Ordering::Equal));
    rows.into_iter().map(|(_, r)| r).collect()
}

#[derive(Clone)]
struct SettingsForm {
    hosts: Vec<(String, String)>,
    host_idx: usize,
    port: String,
    paste_method: String,
    restore_clipboard: bool,
    smart_restore: bool,
    restore_delay: String,
    default_mode: String,
    keep_history: bool,
    num_threads: String,
    warmup: bool,
    hotkey_enabled: bool,
    notify_balloon: bool,
    notify_popup: bool,
    notify_sound: bool,
    notify_flash: bool,
    notify_toast: bool,
    autostart: bool,
    llm_enabled: bool,
    llm_model: String,
    llm_threads: String,
    online_enabled: bool,
    online_provider: String,
    online_base_url: String,
    online_model: String,
    online_daily_limit: String,
    online_key_input: String,
}

impl SettingsForm {
    /// 不枚举网卡的占位表单（启动时避免阻塞；打开设置页时再调用 load 刷新）。
    fn placeholder(cfg: &Config) -> Self {
        let mut hosts = vec![("0.0.0.0（全部网卡，推荐）".to_string(), "0.0.0.0".to_string())];
        if cfg.host != "0.0.0.0" {
            hosts.push((format!("{}（当前）", cfg.host), cfg.host.clone()));
        }
        let host_idx = hosts.iter().position(|(_, v)| *v == cfg.host).unwrap_or(0);
        Self {
            hosts,
            host_idx,
            port: cfg.port.to_string(),
            paste_method: cfg.paste_method.clone(),
            restore_clipboard: cfg.restore_clipboard,
            smart_restore: cfg.clipboard_smart_restore,
            restore_delay: cfg.restore_delay_ms.to_string(),
            default_mode: cfg.default_mode.clone(),
            keep_history: cfg.keep_history,
            num_threads: cfg.num_threads.to_string(),
            warmup: cfg.warmup,
            hotkey_enabled: cfg.hotkey_enabled,
            notify_balloon: cfg.notify_balloon,
            notify_popup: cfg.notify_popup,
            notify_sound: cfg.notify_sound,
            notify_flash: cfg.notify_flash,
            notify_toast: cfg.notify_toast,
            autostart: autostart::is_enabled(),
            llm_enabled: cfg.llm_enabled,
            llm_model: llm::resolve_model_id(cfg),
            llm_threads: cfg.llm_threads.to_string(),
            online_enabled: cfg.online_enabled,
            online_provider: cfg.online_provider.clone(),
            online_base_url: cfg.online_base_url.clone(),
            online_model: cfg.online_model.clone(),
            online_daily_limit: cfg.online_daily_limit.to_string(),
            online_key_input: String::new(),
        }
    }

    fn load(cfg: &Config) -> Self {
        let mut hosts: Vec<(String, String)> = vec![("0.0.0.0（全部网卡，推荐）".to_string(), "0.0.0.0".to_string())];
        for it in config::list_local_ips() {
            hosts.push((format!("{}（{}）", it.ip, it.adapter), it.ip));
        }
        if !hosts.iter().any(|(_, v)| *v == cfg.host) {
            hosts.push((format!("{}（当前）", cfg.host), cfg.host.clone()));
        }
        let host_idx = hosts.iter().position(|(_, v)| *v == cfg.host).unwrap_or(0);
        Self {
            hosts,
            host_idx,
            port: cfg.port.to_string(),
            paste_method: cfg.paste_method.clone(),
            restore_clipboard: cfg.restore_clipboard,
            smart_restore: cfg.clipboard_smart_restore,
            restore_delay: cfg.restore_delay_ms.to_string(),
            default_mode: cfg.default_mode.clone(),
            keep_history: cfg.keep_history,
            num_threads: cfg.num_threads.to_string(),
            warmup: cfg.warmup,
            hotkey_enabled: cfg.hotkey_enabled,
            notify_balloon: cfg.notify_balloon,
            notify_popup: cfg.notify_popup,
            notify_sound: cfg.notify_sound,
            notify_flash: cfg.notify_flash,
            notify_toast: cfg.notify_toast,
            autostart: autostart::is_enabled(),
            llm_enabled: cfg.llm_enabled,
            llm_model: llm::resolve_model_id(cfg),
            llm_threads: cfg.llm_threads.to_string(),
            online_enabled: cfg.online_enabled,
            online_provider: cfg.online_provider.clone(),
            online_base_url: cfg.online_base_url.clone(),
            online_model: cfg.online_model.clone(),
            online_daily_limit: cfg.online_daily_limit.to_string(),
            online_key_input: String::new(),
        }
    }

    fn current_host(&self) -> &str {
        self.hosts
            .get(self.host_idx)
            .map(|(_, v)| v.as_str())
            .unwrap_or("0.0.0.0")
    }

    /// 表单是否有未保存改动（用于“有未保存更改”提示）。
    fn differs_from(&self, other: &SettingsForm) -> bool {
        self.current_host() != other.current_host()
            || self.port.trim() != other.port.trim()
            || self.paste_method != other.paste_method
            || self.restore_clipboard != other.restore_clipboard
            || self.smart_restore != other.smart_restore
            || self.restore_delay.trim() != other.restore_delay.trim()
            || self.default_mode != other.default_mode
            || self.keep_history != other.keep_history
            || self.num_threads.trim() != other.num_threads.trim()
            || self.warmup != other.warmup
            || self.hotkey_enabled != other.hotkey_enabled
            || self.notify_balloon != other.notify_balloon
            || self.notify_popup != other.notify_popup
            || self.notify_sound != other.notify_sound
            || self.notify_flash != other.notify_flash
            || self.notify_toast != other.notify_toast
            || self.autostart != other.autostart
            || self.llm_enabled != other.llm_enabled
            || self.llm_model.trim() != other.llm_model.trim()
            || self.llm_threads.trim() != other.llm_threads.trim()
            || self.online_enabled != other.online_enabled
            || self.online_provider != other.online_provider
            || self.online_base_url.trim() != other.online_base_url.trim()
            || self.online_model.trim() != other.online_model.trim()
            || self.online_daily_limit.trim() != other.online_daily_limit.trim()
            || !self.online_key_input.is_empty()
    }

    fn build(&self, base: &Config) -> Result<Config, String> {
        let port: u16 = self
            .port
            .trim()
            .parse()
            .ok()
            .filter(|p| (1..=65535).contains(p))
            .ok_or("端口需为 1–65535 的整数")?;
        let delay: u32 = self
            .restore_delay
            .trim()
            .parse()
            .ok()
            .filter(|d| *d <= 5000)
            .ok_or("恢复延迟需为 0–5000 的整数（毫秒）")?;
        let threads: u32 = self
            .num_threads
            .trim()
            .parse()
            .ok()
            .filter(|t| (1..=16).contains(t))
            .ok_or("识别线程数需为 1–16 的整数")?;
        let llm_threads: u32 = self
            .llm_threads
            .trim()
            .parse()
            .ok()
            .filter(|t| (1..=16).contains(t))
            .ok_or("润色线程数需为 1–16 的整数")?;
        let daily_limit: u32 = self
            .online_daily_limit
            .trim()
            .parse()
            .ok()
            .filter(|n| (1..=config::ONLINE_DAILY_LIMIT_MAX).contains(n))
            .ok_or("每日上限需为 1–10000 的整数")?;
        let provider = if self.online_provider.trim() == "custom" { "custom" } else { "deepseek" };
        let (online_base_url, online_model) = if provider == "deepseek" {
            (config::DEEPSEEK_BASE_URL.to_string(), config::DEEPSEEK_MODEL.to_string())
        } else {
            let b = self.online_base_url.trim().to_string();
            if !(b.starts_with("http://") || b.starts_with("https://")) {
                return Err("接口地址需以 http:// 或 https:// 开头".to_string());
            }
            let m = self.online_model.trim().to_string();
            if m.is_empty() {
                return Err("模型名不能为空".to_string());
            }
            (b, m)
        };
        let mut cfg = base.clone();
        cfg.host = self.hosts.get(self.host_idx).map(|(_, v)| v.clone()).unwrap_or_else(|| "0.0.0.0".to_string());
        cfg.port = port;
        cfg.paste_method = self.paste_method.clone();
        cfg.restore_clipboard = self.restore_clipboard;
        cfg.clipboard_smart_restore = self.smart_restore;
        cfg.restore_delay_ms = delay;
        cfg.default_mode = self.default_mode.clone();
        cfg.keep_history = self.keep_history;
        cfg.num_threads = threads;
        cfg.warmup = self.warmup;
        cfg.hotkey_enabled = self.hotkey_enabled;
        cfg.notify_balloon = self.notify_balloon;
        cfg.notify_popup = self.notify_popup;
        cfg.notify_sound = self.notify_sound;
        cfg.notify_flash = self.notify_flash;
        cfg.notify_toast = self.notify_toast;
        cfg.llm_enabled = self.llm_enabled;
        cfg.llm_model = self.llm_model.trim().to_string();
        cfg.llm_threads = llm_threads;
        cfg.online_enabled = self.online_enabled;
        cfg.online_provider = provider.to_string();
        cfg.online_base_url = online_base_url;
        cfg.online_model = online_model;
        cfg.online_daily_limit = daily_limit;
        Ok(cfg)
    }
}

fn fmt_ts(ts: f64) -> String {
    if ts <= 0.0 {
        return "—".to_string();
    }
    chrono::DateTime::from_timestamp(ts as i64, 0)
        .map(|d| d.with_timezone(&chrono::Local).format("%m-%d %H:%M:%S").to_string())
        .unwrap_or_else(|| "—".to_string())
}

fn shell_open(path: &Path) {
    shell_open_target(&path.to_string_lossy());
}

fn shell_open_target(target: &str) {
    let target = target.trim();
    if target.is_empty() {
        return;
    }
    let op: Vec<u16> = "open".encode_utf16().chain(std::iter::once(0)).collect();
    let file: Vec<u16> = target.encode_utf16().chain(std::iter::once(0)).collect();
    unsafe {
        windows_sys::Win32::UI::Shell::ShellExecuteW(
            std::ptr::null_mut(),
            op.as_ptr(),
            file.as_ptr(),
            std::ptr::null(),
            std::ptr::null(),
            windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL,
        );
    }
}

/// 弹出系统文件选择框，返回选中的 GGUF 模型路径（取消返回 None）。
fn pick_gguf_file(owner: isize) -> Option<std::path::PathBuf> {
    use windows_sys::Win32::UI::Controls::Dialogs::{
        GetOpenFileNameW, OFN_EXPLORER, OFN_FILEMUSTEXIST, OFN_NOCHANGEDIR, OFN_PATHMUSTEXIST, OPENFILENAMEW,
    };
    let mut buf = vec![0u16; 4096];
    let filter: Vec<u16> = "GGUF 模型 (*.gguf)\0*.gguf\0所有文件 (*.*)\0*.*\0\0".encode_utf16().collect();
    let title: Vec<u16> = "选择模型文件".encode_utf16().chain(std::iter::once(0)).collect();
    let mut ofn: OPENFILENAMEW = unsafe { std::mem::zeroed() };
    ofn.lStructSize = std::mem::size_of::<OPENFILENAMEW>() as u32;
    ofn.hwndOwner = owner as *mut core::ffi::c_void;
    ofn.lpstrFilter = filter.as_ptr();
    ofn.nFilterIndex = 1;
    ofn.lpstrFile = buf.as_mut_ptr();
    ofn.nMaxFile = buf.len() as u32;
    ofn.lpstrTitle = title.as_ptr();
    ofn.Flags = OFN_EXPLORER | OFN_FILEMUSTEXIST | OFN_PATHMUSTEXIST | OFN_NOCHANGEDIR;
    let ok = unsafe { GetOpenFileNameW(&mut ofn) };
    if ok == 0 {
        return None;
    }
    let len = buf.iter().position(|&c| c == 0).unwrap_or(0);
    if len == 0 {
        return None;
    }
    Some(std::path::PathBuf::from(String::from_utf16_lossy(&buf[..len])))
}

// ---------------------------------------------------------------- 图标（Segoe MDL2 Assets）

const ICON_HOME: &str = "\u{E80F}";
const ICON_QR: &str = "\u{E1D0}";
const ICON_BOOK: &str = "\u{E82D}";
const ICON_HISTORY: &str = "\u{E81C}";
const ICON_SETTINGS: &str = "\u{E713}";
const ICON_GLOBE: &str = "\u{E774}";
const ICON_CHIP: &str = "\u{E964}";
const ICON_BOLT: &str = "\u{E945}";
const ICON_PLAY: &str = "\u{E768}";
const ICON_PAUSE: &str = "\u{E769}";
const ICON_SAVE: &str = "\u{E74E}";
const ICON_REFRESH: &str = "\u{E72C}";
const ICON_ADD: &str = "\u{E710}";
const ICON_DELETE: &str = "\u{E74D}";
const ICON_COPY: &str = "\u{E8C8}";
const ICON_OPEN: &str = "\u{E8A7}";
const ICON_FOLDER_OPEN: &str = "\u{E838}";
const ICON_FOLDER: &str = "\u{E8B7}";
const ICON_DOWNLOAD: &str = "\u{E896}";
const ICON_POWER: &str = "\u{E7E8}";
const ICON_IMPORT: &str = "\u{E8E5}";
const ICON_WARNING: &str = "\u{E7BA}";
const ICON_COMPLETE: &str = "\u{E930}";
const ICON_TOOLS: &str = "\u{E90F}";
const ICON_INFO: &str = "\u{E946}";
const ICON_CHEVRON_DOWN: &str = "\u{E70D}";

fn icon_font(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("icons".into()))
}

/// 图标 + 文本混排（图标用 icons 字体，文本用界面字体）。
fn icon_job(icon: &str, text: &str, color: Color32, size: f32) -> LayoutJob {
    let mut job = LayoutJob::default();
    job.append(
        icon,
        0.0,
        TextFormat {
            font_id: icon_font(size + 1.0),
            color,
            ..Default::default()
        },
    );
    job.append(
        text,
        (size * 0.42).max(4.0),
        TextFormat {
            font_id: FontId::proportional(size),
            color,
            ..Default::default()
        },
    );
    job
}

// ---------------------------------------------------------------- 通用控件

fn card<R>(ui: &mut Ui, pal: &Palette, add: impl FnOnce(&mut Ui, &Palette) -> R) -> R {
    Frame::new()
        .fill(pal.card)
        .stroke(Stroke::new(1.0, pal.border))
        .corner_radius(CornerRadius::same(8))
        .inner_margin(Margin::same(16))
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            add(ui, pal)
        })
        .inner
}

fn section_label(ui: &mut Ui, pal: &Palette, title: &str) {
    ui.label(RichText::new(title).color(pal.muted).size(12.5).strong());
    ui.add_space(2.0);
}

fn heading(ui: &mut Ui, pal: &Palette, title: &str) {
    ui.label(RichText::new(title).color(pal.text).size(25.0).strong());
    ui.add_space(10.0);
}

fn pill(ui: &mut Ui, text: &str, color: Color32) {
    Frame::new()
        .fill(color.gamma_multiply(0.16))
        .stroke(Stroke::new(1.0, color.gamma_multiply(0.45)))
        .corner_radius(CornerRadius::same(10))
        .inner_margin(Margin::symmetric(8, 2))
        .show(ui, |ui| {
            ui.label(RichText::new(text).color(color).size(11.5).strong());
        });
}

fn secondary_button(ui: &mut Ui, pal: &Palette, text: &str) -> egui::Response {
    ui.scope(|ui| {
        let v = ui.visuals_mut();
        v.widgets.inactive.weak_bg_fill = pal.control;
        v.widgets.inactive.bg_fill = pal.control;
        v.widgets.inactive.bg_stroke = Stroke::new(1.0, pal.border);
        ui.add(egui::Button::new(RichText::new(text).color(pal.text).size(13.5)))
    })
    .inner
}

fn primary_icon_button(ui: &mut Ui, pal: &Palette, icon: &str, text: &str) -> egui::Response {
    ui.scope(|ui| {
        let v = ui.visuals_mut();
        v.widgets.inactive.weak_bg_fill = pal.accent;
        v.widgets.inactive.bg_fill = pal.accent;
        v.widgets.inactive.bg_stroke = Stroke::NONE;
        v.widgets.hovered.weak_bg_fill = pal.accent_hover;
        v.widgets.hovered.bg_fill = pal.accent_hover;
        v.widgets.hovered.bg_stroke = Stroke::NONE;
        v.widgets.active.weak_bg_fill = pal.accent_hover;
        v.widgets.active.bg_fill = pal.accent_hover;
        v.widgets.active.bg_stroke = Stroke::NONE;
        ui.add(
            egui::Button::new(icon_job(icon, text, pal.on_accent, 14.0))
                .wrap_mode(egui::TextWrapMode::Extend),
        )
    })
    .inner
}

fn secondary_icon_button(ui: &mut Ui, pal: &Palette, icon: &str, text: &str) -> egui::Response {
    ui.scope(|ui| {
        let v = ui.visuals_mut();
        v.widgets.inactive.weak_bg_fill = pal.control;
        v.widgets.inactive.bg_fill = pal.control;
        v.widgets.inactive.bg_stroke = Stroke::new(1.0, pal.border);
        ui.add(
            egui::Button::new(icon_job(icon, text, pal.text, 13.5))
                .wrap_mode(egui::TextWrapMode::Extend),
        )
    })
    .inner
}

fn danger_icon_button(ui: &mut Ui, pal: &Palette, icon: &str, text: &str) -> egui::Response {
    ui.scope(|ui| {
        let bg = pal.red.gamma_multiply(0.14);
        let bg_h = pal.red.gamma_multiply(0.24);
        let v = ui.visuals_mut();
        v.widgets.inactive.weak_bg_fill = bg;
        v.widgets.inactive.bg_fill = bg;
        v.widgets.inactive.bg_stroke = Stroke::new(1.0, pal.red.gamma_multiply(0.45));
        v.widgets.hovered.weak_bg_fill = bg_h;
        v.widgets.hovered.bg_fill = bg_h;
        v.widgets.hovered.bg_stroke = Stroke::new(1.0, pal.red.gamma_multiply(0.7));
        v.widgets.active.weak_bg_fill = bg_h;
        v.widgets.active.bg_fill = bg_h;
        v.widgets.active.bg_stroke = Stroke::new(1.0, pal.red);
        ui.add(
            egui::Button::new(icon_job(icon, text, pal.red, 13.5))
                .wrap_mode(egui::TextWrapMode::Extend),
        )
    })
    .inner
}

fn toggle_row(ui: &mut Ui, pal: &Palette, label: &str, value: &mut bool) -> bool {
    ui.checkbox(value, RichText::new(label).color(pal.text).size(14.0))
        .changed()
}

// ---------------------------------------------------------------- 应用

pub struct ShunyuApp {
    rt: Arc<Runtime>,
    shared: Arc<SharedUi>,
    tray_thread: Option<std::thread::JoinHandle<()>>,
    hwnd: isize,
    pane: Pane,
    palette: Palette,
    theme_checked: Instant,
    confirm: Option<Confirm>,
    hotkey_manager: Option<GlobalHotKeyManager>,
    hotkey: HotKey,
    hotkey_repaste: HotKey,
    hotkey_registered: bool,
    repaste_registered: bool,
    hotkey_last_want: Option<bool>,
    // 配对
    ips: Vec<config::LocalIp>,
    ip_idx: usize,
    qr_cache: Option<(String, TextureHandle)>,
    token_shown: bool,
    // 词典
    dict_loaded: bool,
    dict_items: Vec<DictItem>,
    dict_from: String,
    dict_to: String,
    dict_selected: Option<usize>,
    dict_msg: Option<(String, bool)>,
    // 设置
    settings: SettingsForm,
    settings_baseline: SettingsForm,
    settings_loaded: bool,
    settings_msg: Option<(String, bool)>,
    settings_tab: SettingsTab,
    // 记录筛选
    history_filter: RecordFilter,
    history_query: String,
    history_limit: usize,
    // 后台任务
    bg_tx: Sender<BgMsg>,
    bg_rx: Receiver<BgMsg>,
    fw_exists: Option<bool>,
    fw_blocked: Vec<String>,
    fw_busy: bool,
    fw_port: u16,
    // 退出
    exiting: bool,
}

impl ShunyuApp {
    pub fn new(cc: &eframe::CreationContext<'_>, rt: Arc<Runtime>, shared: Arc<SharedUi>) -> Self {
        let palette = Palette::detect();
        theme::install_fonts(&cc.egui_ctx);
        theme::apply(&cc.egui_ctx, &palette);
        let mut hwnd = 0isize;
        if let Ok(handle) = cc.window_handle() {
            if let RawWindowHandle::Win32(w) = handle.as_raw() {
                hwnd = w.hwnd.get();
                theme::apply_titlebar(hwnd, palette.light);
            }
        }
        // 托盘线程（独立 Win32 消息循环；窗口隐藏后仍可操作）
        let tray_thread = Some(crate::tray::spawn_tray(rt.clone(), shared.clone(), cc.egui_ctx.clone()));

        // 全局快捷键：Ctrl+Alt+Space 暂停/恢复；Ctrl+Alt+R 重贴最近一条
        let hotkey_manager = GlobalHotKeyManager::new().ok();
        let hotkey = HotKey::new(Some(Modifiers::CONTROL | Modifiers::ALT), Code::Space);
        let hotkey_repaste = HotKey::new(Some(Modifiers::CONTROL | Modifiers::ALT), Code::KeyR);
        let mut hotkey_registered = false;
        let mut repaste_registered = false;
        let hotkey_enabled_initial = rt.config().hotkey_enabled;
        if hotkey_enabled_initial {
            if let Some(m) = &hotkey_manager {
                if m.register(hotkey).is_ok() {
                    hotkey_registered = true;
                    log::info!(target: "shunyu", "[hotkey] 全局快捷键已注册：Ctrl+Alt+Space");
                } else {
                    log::warn!(target: "shunyu", "[hotkey] 全局快捷键注册失败（可能被占用）：Ctrl+Alt+Space");
                }
                if m.register(hotkey_repaste).is_ok() {
                    repaste_registered = true;
                    log::info!(target: "shunyu", "[hotkey] 全局快捷键已注册：Ctrl+Alt+R");
                } else {
                    log::warn!(target: "shunyu", "[hotkey] 全局快捷键注册失败（可能被占用）：Ctrl+Alt+R");
                }
            }
        }
        // 防火墙检查（允许规则 + 程序级阻止规则）
        let (bg_tx, bg_rx) = std::sync::mpsc::channel();
        let fw_port = rt.config().port;
        spawn_firewall_check(bg_tx.clone(), fw_port, true);
        let cfg = rt.config();
        let settings = SettingsForm::placeholder(&cfg);
        let settings_baseline = settings.clone();
        Self {
            rt,
            shared,
            tray_thread,
            hwnd,
            pane: Pane::Overview,
            palette,
            theme_checked: Instant::now(),
            confirm: None,
            hotkey_manager,
            hotkey,
            hotkey_repaste,
            hotkey_registered,
            repaste_registered,
            hotkey_last_want: Some(hotkey_enabled_initial),
            ips: Vec::new(),
            ip_idx: 0,
            qr_cache: None,
            token_shown: false,
            dict_loaded: false,
            dict_items: Vec::new(),
            dict_from: String::new(),
            dict_to: String::new(),
            dict_selected: None,
            dict_msg: None,
            settings,
            settings_baseline,
            settings_loaded: false,
            settings_msg: None,
            settings_tab: SettingsTab::General,
            history_filter: RecordFilter::All,
            history_query: String::new(),
            history_limit: 40,
            bg_tx,
            bg_rx,
            fw_exists: None,
            fw_blocked: Vec::new(),
            fw_busy: false,
            fw_port,
            exiting: false,
        }
    }

    fn notify(&self, msg: impl Into<String>) {
        self.shared.set_toast(msg);
    }

    fn set_pane(&mut self, pane: Pane) {
        self.pane = pane;
        if pane == Pane::History {
            if let Ok(mut s) = self.shared.seen_ts.lock() {
                *s = now_ts();
            }
        }
        if pane == Pane::Pairing && self.ips.is_empty() {
            self.refresh_ips();
        }
        if pane == Pane::Pairing {
            // 进入配对页时重新检查防火墙（启动瞬间的检测可能失败，或系统之后为程序生成了阻止规则）
            let port = self.rt.config().port;
            self.fw_port = port;
            if !self.fw_busy {
                spawn_firewall_check(self.bg_tx.clone(), port, false);
            }
        }
        if pane == Pane::Settings {
            if let Ok(cfg) = Ok::<_, ()>(self.rt.config()) {
                if !self.settings_loaded {
                    self.settings = SettingsForm::load(&cfg);
                    self.settings_baseline = self.settings.clone();
                    self.settings_loaded = true;
                }
            }
        }
    }

    fn refresh_ips(&mut self) {
        self.ips = config::list_local_ips();
        if self.ip_idx >= self.ips.len() {
            self.ip_idx = 0;
        }
        self.qr_cache = None;
    }

    fn pair_uri(&self, cfg: &Config) -> String {
        let Some(ip) = self.ips.get(self.ip_idx).map(|x| x.ip.as_str()) else {
            return String::new();
        };
        use percent_encoding::{AsciiSet, NON_ALPHANUMERIC};
        const QUERY: &AsciiSet = &NON_ALPHANUMERIC.remove(b'-').remove(b'_').remove(b'.').remove(b'~');
        let enc = |s: &str| percent_encoding::utf8_percent_encode(s, QUERY).to_string();
        format!(
            "shunyu://pair?host={}&port={}&token={}&name={}",
            enc(ip),
            cfg.port,
            enc(&cfg.token),
            enc(&cfg.pc_name)
        )
    }

    fn ensure_qr(&mut self, ctx: &egui::Context, uri: &str) {
        if uri.is_empty() {
            self.qr_cache = None;
            return;
        }
        if let Some((key, _)) = &self.qr_cache {
            if key == uri {
                return;
            }
        }
        let Ok(code) = qrcode::QrCode::new(uri.as_bytes()) else {
            self.qr_cache = None;
            return;
        };
        let w = code.width();
        let colors = code.to_colors();
        let scale = 4usize;
        let dim = w * scale;
        let bg = [251u8, 247, 234];
        let fg = [28u8, 28, 28];
        let mut rgb = vec![0u8; dim * dim * 3];
        for y in 0..w {
            for x in 0..w {
                let dark = colors[y * w + x] == qrcode::Color::Dark;
                let c = if dark { &fg } else { &bg };
                for dy in 0..scale {
                    for dx in 0..scale {
                        let px = (y * scale + dy) * dim + (x * scale + dx);
                        rgb[px * 3..px * 3 + 3].copy_from_slice(c);
                    }
                }
            }
        }
        let img = egui::ColorImage::from_rgb([dim, dim], &rgb);
        let tex = ctx.load_texture(format!("qr-{}", uri.len()), img, TextureOptions::NEAREST);
        self.qr_cache = Some((uri.to_string(), tex));
    }

    fn load_dictionary(&mut self) {
        self.dict_items = rules::read_dictionary(&self.rt.rules_file);
        self.dict_selected = None;
        self.dict_loaded = true;
    }

    fn dict_add_or_update(&mut self) {
        let src = self.dict_from.trim().to_string();
        let dst = self.dict_to.trim().to_string();
        if src.is_empty() {
            self.dict_msg = Some(("请填写“原词”".to_string(), false));
            return;
        }
        if dst.is_empty() {
            self.dict_msg = Some(("请填写“替换为”的写法".to_string(), false));
            return;
        }
        if let Some(it) = self.dict_items.iter_mut().find(|it| it.from == src) {
            it.to = dst;
        } else {
            self.dict_items.push(DictItem { from: src.clone(), to: dst });
        }
        self.dict_selected = self.dict_items.iter().position(|it| it.from == src);
        self.dict_msg = Some((format!("已加入列表（{} 条）", self.dict_items.len()), true));
    }

    fn dict_delete(&mut self) {
        let Some(idx) = self.dict_selected else {
            self.dict_msg = Some(("请先在列表里选择一条词条".to_string(), false));
            return;
        };
        if idx < self.dict_items.len() {
            let removed = self.dict_items.remove(idx);
            self.dict_selected = None;
            self.dict_from.clear();
            self.dict_to.clear();
            self.dict_msg = Some((format!("已从列表移除「{}」", removed.from), false));
        }
    }

    fn dict_save(&mut self) {
        match rules::update_dictionary(&self.rt.rules_file, &self.dict_items) {
            Ok(clean) => {
                self.dict_items = clean;
                self.rt.reload_rules();
                self.dict_selected = None;
                self.dict_msg = Some((format!("已保存并生效（{} 条）", self.dict_items.len()), true));
            }
            Err(e) => {
                self.dict_msg = Some((format!("保存失败：{e}"), false));
            }
        }
    }

    fn settings_save(&mut self) {
        let base = self.rt.config();
        let old_host = base.host.clone();
        let old_port = base.port;
        let old_threads = base.num_threads;
        let old_warmup = base.warmup;
        let want_autostart = self.settings.autostart;
        let key_input = self.settings.online_key_input.trim().to_string();
        let mut cfg = match self.settings.build(&base) {
            Err(e) => {
                self.settings_msg = Some((e.to_string(), false));
                return;
            }
            Ok(c) => c,
        };
        // 设置页未改动「保留历史」时，以记录页等其它入口的最新值为准，避免旧表单覆盖。
        if self.settings.keep_history == self.settings_baseline.keep_history {
            cfg.keep_history = base.keep_history;
        }
        if !key_input.is_empty() {
            if let Err(e) = online::save_api_key(&key_input) {
                self.settings_msg = Some((format!("保存 Key 失败：{e}"), false));
                return;
            }
            self.settings.online_key_input.clear();
        }
        match self.rt.apply_config(cfg.clone()) {
            Err(e) => self.settings_msg = Some((format!("保存失败：{e}"), false)),
            Ok(_) => {
                self.settings.keep_history = cfg.keep_history;
                self.settings_baseline = self.settings.clone();
                autostart::set_enabled(want_autostart);
                let mut notes: Vec<&str> = Vec::new();
                if cfg.host != old_host || cfg.port != old_port {
                    notes.push("监听地址/端口修改需重启客户端后生效");
                }
                if cfg.num_threads != old_threads || cfg.warmup != old_warmup {
                    notes.push("线程/预热修改需重启客户端后生效");
                }
                if notes.is_empty() {
                    self.settings_msg = Some(("设置已保存".to_string(), true));
                } else {
                    self.settings_msg = Some((format!("设置已保存；{}", notes.join("；")), false));
                }
            }
        }
    }

    fn start_add_firewall(&mut self) {
        if self.fw_busy {
            return;
        }
        self.fw_busy = true;
        let tx = self.bg_tx.clone();
        let port = self.fw_port;
        std::thread::spawn(move || {
            let ok = crate::firewall::add_firewall_rule(port);
            let _ = tx.send(BgMsg::FwAdd(ok));
            let _ = tx.send(BgMsg::FwExists(crate::firewall::firewall_rule_exists(port)));
            let blocked = crate::firewall::blocking_rules_for_current_exe();
            match &blocked {
                Some(list) if list.is_empty() => {
                    log::info!(target: "shunyu", "[firewall] 修复完成 port={port} ok={ok}：无程序级阻止规则");
                }
                Some(list) => {
                    log::warn!(target: "shunyu", "[firewall] 修复后仍检测到程序级阻止规则 {list:?}");
                }
                None => {}
            }
            if let Some(list) = blocked {
                let _ = tx.send(BgMsg::FwBlocked(list));
            }
        });
    }

    fn export_diag(&self) {
        match export_diagnostics(&self.rt, None) {
            Ok(path) => {
                self.notify(format!("诊断日志已导出：{}", path.display()));
                let _ = std::process::Command::new("explorer")
                    .arg(format!("/select,{}", path.display()))
                    .spawn();
            }
            Err(e) => self.notify(format!("导出失败：{e}")),
        }
    }

    fn open_logs(&self) {
        let dir = self.rt.data_dir.join("logs");
        let _ = std::fs::create_dir_all(&dir);
        shell_open(&dir);
    }

    // ------------------------------------------------------------ 后台事件 / 快捷键 / 主题

    fn poll_background(&mut self, ctx: &egui::Context) {
        while let Ok(msg) = self.bg_rx.try_recv() {
            match msg {
                BgMsg::FwExists(v) => self.fw_exists = Some(v),
                BgMsg::FwBlocked(v) => self.fw_blocked = v,
                BgMsg::FwAdd(ok) => {
                    self.fw_busy = false;
                    if ok {
                        self.notify("防火墙规则已就绪");
                    } else {
                        self.notify("未添加成功（可能取消了管理员确认）");
                    }
                }
            }
        }
        // 全局快捷键
        while let Ok(ev) = GlobalHotKeyEvent::receiver().try_recv() {
            if ev.state() == HotKeyState::Pressed && self.rt.config().hotkey_enabled {
                if ev.id() == self.hotkey.id() {
                    self.rt.toggle_paused();
                    self.notify(if self.rt.paused() { "已暂停接收（Ctrl+Alt+Space 恢复）" } else { "已恢复接收" });
                    ctx.request_repaint();
                } else if ev.id() == self.hotkey_repaste.id() {
                    let res = self.rt.repaste_last();
                    match res.get("status").and_then(|v| v.as_str()) {
                        Some("ok") => self.notify("已重贴最近一条"),
                        Some("empty") => self.notify("没有可重贴的内容"),
                        _ => {
                            let msg = res
                                .get("message")
                                .and_then(|v| v.as_str())
                                .unwrap_or("没有可重贴的内容")
                                .to_string();
                            self.notify(msg);
                        }
                    }
                    ctx.request_repaint();
                }
            }
        }
        let want_hotkey = self.rt.config().hotkey_enabled;
        if self.hotkey_last_want != Some(want_hotkey) {
            self.hotkey_last_want = Some(want_hotkey);
            if let Some(m) = &self.hotkey_manager {
                if want_hotkey {
                    let ok_space = m.register(self.hotkey).is_ok();
                    if ok_space {
                        log::info!(target: "shunyu", "[hotkey] 全局快捷键已注册：Ctrl+Alt+Space");
                    } else {
                        log::warn!(target: "shunyu", "[hotkey] 全局快捷键注册失败（可能被占用）：Ctrl+Alt+Space");
                    }
                    let ok_r = m.register(self.hotkey_repaste).is_ok();
                    if ok_r {
                        log::info!(target: "shunyu", "[hotkey] 全局快捷键已注册：Ctrl+Alt+R");
                    } else {
                        log::warn!(target: "shunyu", "[hotkey] 全局快捷键注册失败（可能被占用）：Ctrl+Alt+R");
                    }
                    self.hotkey_registered = ok_space;
                    self.repaste_registered = ok_r;
                } else {
                    let _ = m.unregister(self.hotkey);
                    let _ = m.unregister(self.hotkey_repaste);
                    self.hotkey_registered = false;
                    self.repaste_registered = false;
                    log::info!(target: "shunyu", "[hotkey] 全局快捷键已注销");
                }
            }
        }
        // 托盘请求切换页面
        let requested = self.shared.requested_pane.lock().ok().and_then(|mut p| p.take());
        if let Some(pane) = requested {
            self.set_pane(pane);
            if pane == Pane::Pairing && self.rt.config().port != self.fw_port {
                self.fw_port = self.rt.config().port;
            }
        }
        // 主题跟随系统（每 1.5 秒检查一次）
        if self.theme_checked.elapsed() > Duration::from_millis(1500) {
            self.theme_checked = Instant::now();
            let pal = Palette::detect();
            if pal != self.palette {
                self.palette = pal;
                theme::apply(ctx, &self.palette);
                theme::apply_titlebar(self.hwnd, self.palette.light);
            }
        }
        // 关闭窗口 → 隐藏到托盘（托盘退出时 exiting=true 才真正关闭）
        if ctx.input(|i| i.viewport().close_requested()) && !self.exiting {
            if self.shared.tray_ready.load(Ordering::SeqCst) {
                ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
                ctx.send_viewport_cmd(egui::ViewportCommand::Visible(false));
            } else {
                self.exiting = true;
            }
        }
    }

    // ------------------------------------------------------------ 侧栏

    fn ui_sidebar(&mut self, ui: &mut Ui) {
        let pal = self.palette.clone();
        ui.add_space(4.0);
        ui.label(RichText::new("瞬语").color(pal.text).size(22.0).strong());
        ui.add_space(18.0);
        let items = [
            (Pane::Overview, ICON_HOME, "概览"),
            (Pane::Pairing, ICON_QR, "配对新设备"),
            (Pane::Dictionary, ICON_BOOK, "词典与热词"),
            (Pane::History, ICON_HISTORY, "记录"),
            (Pane::Settings, ICON_SETTINGS, "设置"),
        ];
        let mut clicked: Option<Pane> = None;
        for (pane, icon, label) in items {
            let selected = self.pane == pane;
            let (rect, resp) = ui.allocate_exact_size(Vec2::new(176.0, 38.0), Sense::click());
            let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
            resp.widget_info(|| {
                egui::WidgetInfo::selected(egui::WidgetType::SelectableLabel, true, selected, label)
            });
            let hovered = resp.hovered();
            let fill = if selected {
                pal.accent.gamma_multiply(0.22)
            } else if hovered {
                pal.control_hover
            } else {
                Color32::TRANSPARENT
            };
            if fill != Color32::TRANSPARENT {
                ui.painter().rect_filled(rect, CornerRadius::same(6), fill);
            }
            if selected {
                let bar = egui::Rect::from_min_size(rect.min + Vec2::new(0.0, 8.0), Vec2::new(3.0, rect.height() - 16.0));
                ui.painter().rect_filled(bar, CornerRadius::same(2), pal.accent);
            }
            let color = if selected { pal.accent } else { pal.text };
            let icon_color = if selected { pal.accent } else { pal.text.gamma_multiply(0.82) };
            ui.painter().text(
                rect.min + Vec2::new(15.0, rect.height() / 2.0),
                Align2::LEFT_CENTER,
                icon,
                icon_font(16.0),
                icon_color,
            );
            ui.painter().text(
                rect.min + Vec2::new(41.0, rect.height() / 2.0),
                Align2::LEFT_CENTER,
                label,
                FontId::proportional(15.0),
                color,
            );
            if resp.clicked() {
                clicked = Some(pane);
            }
            ui.add_space(2.0);
        }
        if let Some(p) = clicked {
            self.set_pane(p);
        }
        ui.with_layout(Layout::bottom_up(Align::LEFT), |ui| {
            ui.add_space(6.0);
            let (color, text) = self.service_status();
            ui.horizontal(|ui| {
                let (rect, _) = ui.allocate_exact_size(Vec2::splat(9.0), Sense::hover());
                ui.painter().circle_filled(rect.center(), 4.0, color);
                ui.label(RichText::new(text).color(pal.text).size(12.5));
            });
            ui.add_space(6.0);
        });
    }

    fn service_status(&self) -> (Color32, String) {
        let pal = &self.palette;
        let port = self.rt.config().port;
        if let Ok(st) = self.rt.server_state.lock() {
            if st.error.is_some() {
                return (pal.red, "服务启动失败".to_string());
            }
        }
        if self.rt.model_error().is_some() {
            return (pal.red, "模型加载失败".to_string());
        }
        if self.rt.paused() {
            return (pal.amber, "已暂停接收".to_string());
        }
        if self.rt.model_loading() {
            return (pal.amber, "正在加载模型…".to_string());
        }
        if !self.rt.model_ready() {
            return (pal.red, "模型不可用".to_string());
        }
        (pal.green, format!("服务中 :{port}"))
    }

    // ------------------------------------------------------------ 页面：概览

    fn ui_overview(&mut self, ui: &mut Ui) {
        let pal = self.palette.clone();
        heading(ui, &pal, "概览");
        let (status_color, status_text) = self.service_status();
        let (load_ms, warmup_ms) = self.rt.model_metrics();
        let model_ready = self.rt.model_ready();
        let model_err = self.rt.model_error();
        let (model_title, model_detail, model_color) = if let Some(e) = model_err {
            ("加载失败", e, pal.red)
        } else if self.rt.model_loading() {
            ("正在加载…", String::new(), pal.amber)
        } else if model_ready {
            ("就绪", format!("加载 {load_ms:.0} ms · 预热 {warmup_ms:.0} ms"), pal.green)
        } else {
            ("不可用", "请查看日志".to_string(), pal.red)
        };
        let server_detail = match self.rt.server_state.lock() {
            Ok(st) if st.started => format!("监听 {}:{}", st.host, st.port),
            Ok(st) if st.error.is_some() => st.error.clone().unwrap_or_default(),
            _ => "正在启动 HTTP 服务…".to_string(),
        };
        let cfg = self.rt.config();
        let (llm_on, online_on) = (cfg.llm_enabled, cfg.online_enabled);
        let arrange_title = if online_on {
            "在线整理"
        } else if llm_on {
            "本地润色"
        } else {
            "规则整理"
        };
        let arrange_detail = format!(
            "本地润色{} · 在线整理{}",
            if llm_on { "开启" } else { "关闭" },
            if online_on { "开启" } else { "关闭" }
        );
        let arrange_color = if online_on {
            pal.accent
        } else if llm_on {
            pal.green
        } else {
            pal.muted
        };
        ui.columns(3, |cols| {
            stat_card(&mut cols[0], &pal, ICON_GLOBE, "连接状态", status_text.as_str(), &server_detail, status_color);
            stat_card(&mut cols[1], &pal, ICON_CHIP, "语音模型", model_title, &model_detail, model_color);
            stat_card(&mut cols[2], &pal, ICON_BOLT, "智能整理", arrange_title, &arrange_detail, arrange_color);
        });
        ui.add_space(10.0);
        card(ui, &pal, |ui, pal| {
            section_label(ui, pal, "快捷操作");
            ui.horizontal_wrapped(|ui| {
                let pause_label = if self.rt.paused() { "恢复接收" } else { "暂停接收" };
                let pause_icon = if self.rt.paused() { ICON_PLAY } else { ICON_PAUSE };
                if primary_icon_button(ui, pal, pause_icon, pause_label).clicked() {
                    self.rt.toggle_paused();
                }
                if secondary_icon_button(ui, pal, ICON_QR, "配对新设备").clicked() {
                    self.set_pane(Pane::Pairing);
                }
                if secondary_icon_button(ui, pal, ICON_BOOK, "词典与热词").clicked() {
                    self.set_pane(Pane::Dictionary);
                }
                if secondary_icon_button(ui, pal, ICON_HISTORY, "记录").clicked() {
                    self.set_pane(Pane::History);
                }
            });
        });
        ui.add_space(10.0);
        card(ui, &pal, |ui, pal| {
            section_label(ui, pal, "最近记录");
            let rows = merged_records(&self.rt);
            if rows.is_empty() {
                ui.label(RichText::new("暂无记录").color(pal.muted).size(13.5));
            } else {
                let shown = rows.len().min(5);
                for (i, row) in rows.iter().take(5).enumerate() {
                    let more = i + 1 < shown;
                    match row {
                        RecordRow::History(it) => self.history_row(ui, pal, it, true, more),
                        RecordRow::Media(m) => self.inbox_row(ui, pal, m, true, more),
                    }
                }
            }
        });
    }

    fn history_row(&mut self, ui: &mut Ui, pal: &Palette, it: &HistoryItem, compact: bool, separator: bool) {
        ui.horizontal(|ui| {
            pill(ui, if it.sent { "已发送" } else { "预览" }, if it.sent { pal.green } else { pal.amber });
            pill(ui, if it.id.starts_with("t_") { "文本" } else { "语音" }, pal.muted);
            ui.label(RichText::new(if it.mode == "raw" { "原样" } else { "轻整理" }).color(pal.muted).size(12.0));
            ui.label(RichText::new(fmt_ts(it.ts)).color(pal.muted).size(12.0));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if danger_icon_button(ui, pal, ICON_DELETE, "删除").clicked() {
                    self.rt.remove_history(&it.id);
                    self.notify("已删除");
                }
                if secondary_icon_button(ui, pal, ICON_COPY, "复制").clicked() {
                    if crate::inject::set_clipboard_text(&it.text) {
                        self.notify("已复制到剪贴板");
                    } else {
                        self.notify("复制失败");
                    }
                }
            });
        });
        let max_chars = if compact { 100 } else { 200 };
        let shown = if it.text.chars().count() > max_chars {
            let s: String = it.text.chars().take(max_chars).collect();
            format!("{s}…")
        } else {
            it.text.clone()
        };
        ui.add(Label::new(RichText::new(shown.replace('\n', " ⏎ ")).color(pal.text).size(14.0)).wrap());
        ui.add_space(4.0);
        if separator {
            ui.separator();
        }
    }

    fn inbox_row(&mut self, ui: &mut Ui, pal: &Palette, it: &InboxItem, compact: bool, separator: bool) {
        ui.horizontal(|ui| {
            pill(ui, if it.kind == "image" { "图片" } else { "PDF" }, pal.accent);
            if it.pasted {
                pill(ui, "已复制", pal.green);
            }
            ui.label(RichText::new(format!("{} KB", (it.size + 1023) / 1024)).color(pal.muted).size(12.0));
            ui.label(RichText::new(fmt_ts(it.ts)).color(pal.muted).size(12.0));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if danger_icon_button(ui, pal, ICON_DELETE, "删除").clicked() {
                    if self.rt.remove_inbox_item(&it.id) {
                        self.notify("已删除");
                    }
                }
                if secondary_icon_button(ui, pal, ICON_OPEN, "打开").clicked() {
                    let path = self.rt.inbox_dir().join(&it.file);
                    if path.is_file() {
                        shell_open(&path);
                    } else {
                        self.notify("文件不存在");
                    }
                }
            });
        });
        let shown = if compact && it.name.chars().count() > 120 {
            let s: String = it.name.chars().take(120).collect();
            format!("{s}…")
        } else {
            it.name.clone()
        };
        ui.add(Label::new(RichText::new(shown).color(pal.text).size(14.0)).wrap());
        ui.add_space(4.0);
        if separator {
            ui.separator();
        }
    }

    // ------------------------------------------------------------ 页面：配对

    fn firewall_widget(&mut self, ui: &mut Ui, pal: &Palette, port: u16) {
        // 程序级阻止规则优先于端口允许规则：存在时即使允许规则在也会被拦截，优先提示并可一键修复
        if !self.fw_blocked.is_empty() {
            ui.label(icon_job(
                ICON_WARNING,
                &format!("检测到阻止规则（{} 条），手机可能连不上", self.fw_blocked.len()),
                pal.amber,
                13.5,
            ));
            ui.add_space(4.0);
            if self.fw_busy {
                ui.label(RichText::new("等待管理员确认…").color(pal.muted));
            } else if secondary_icon_button(ui, pal, ICON_ADD, "修复防火墙规则…").clicked() {
                self.start_add_firewall();
            }
            return;
        }
        match self.fw_exists {
            Some(true) => {
                ui.label(icon_job(
                    ICON_COMPLETE,
                    &format!("已放行入站端口 {port}（Windows 防火墙）"),
                    pal.green,
                    13.5,
                ));
            }
            Some(false) => {
                ui.label(icon_job(
                    ICON_WARNING,
                    &format!("未检测到入站规则（TCP {port}），手机可能连不上"),
                    pal.amber,
                    13.5,
                ));
                ui.add_space(4.0);
                if self.fw_busy {
                    ui.label(RichText::new("等待管理员确认…").color(pal.muted));
                } else if secondary_icon_button(ui, pal, ICON_ADD, "添加防火墙规则…").clicked() {
                    self.start_add_firewall();
                }
            }
            None => {
                ui.label(RichText::new("正在检查防火墙规则…").color(pal.muted));
            }
        }
    }

    fn ui_pairing(&mut self, ui: &mut Ui) {
        let pal = self.palette.clone();
        heading(ui, &pal, "配对新设备");
        if self.ips.is_empty() {
            self.refresh_ips();
        }
        let cfg = self.rt.config();
        let uri = self.pair_uri(&cfg);
        self.ensure_qr(ui.ctx(), &uri);
        let selected_ip = self.ips.get(self.ip_idx).map(|x| x.ip.clone()).unwrap_or_default();
        ScrollArea::vertical().show(ui, |ui| {
            ui.horizontal_top(|ui| {
                ui.vertical(|ui| {
                    ui.set_width(404.0);
                    card(ui, &pal, |ui, pal| {
                        section_label(ui, pal, "电脑网络");
                        ui.horizontal(|ui| {
                            let selected = self
                                .ips
                                .get(self.ip_idx)
                                .map(|x| format!("{}  ({})", x.ip, x.adapter))
                                .unwrap_or_else(|| "未检测到局域网 IP".to_string());
                            egui::ComboBox::from_id_salt("pair_ip")
                                .width(276.0)
                                .selected_text(RichText::new(selected).color(pal.text))
                                .show_ui(ui, |ui| {
                                    for (i, it) in self.ips.iter().enumerate() {
                                        let tag = if i == 0 { " · 推荐" } else if it.is_default_route { " · 当前上网" } else { "" };
                                        let label = format!("{}  ({}{})", it.ip, it.adapter, tag);
                                        if ui.selectable_label(i == self.ip_idx, label).clicked() {
                                            self.ip_idx = i;
                                        }
                                    }
                                });
                            if secondary_icon_button(ui, pal, ICON_REFRESH, "刷新").clicked() {
                                self.refresh_ips();
                            }
                        });
                        ui.add_space(8.0);
                        if let Some((_, tex)) = &self.qr_cache {
                            ui.vertical_centered(|ui| {
                                Frame::new()
                                    .fill(Color32::from_rgb(251, 247, 234))
                                    .corner_radius(CornerRadius::same(8))
                                    .inner_margin(Margin::same(10))
                                    .show(ui, |ui| {
                                        ui.add(egui::Image::new(egui::load::SizedTexture::new(
                                            tex.id(),
                                            Vec2::splat(220.0),
                                        )));
                                    });
                            });
                        } else {
                            ui.label(RichText::new("未检测到可用局域网 IP，请检查网络后点“刷新”。").color(pal.amber));
                        }
                        ui.add_space(4.0);
                        if !selected_ip.is_empty() {
                            ui.label(RichText::new(format!("地址：{selected_ip} : {}", cfg.port)).color(pal.text).size(14.0).strong());
                        }
                        ui.horizontal(|ui| {
                            ui.label(RichText::new("Token：").color(pal.muted).size(13.0));
                            let token_text = if self.token_shown { cfg.token.clone() } else { "•".repeat(32) };
                            ui.label(RichText::new(token_text).color(pal.text).size(12.5));
                        });
                        ui.add_space(4.0);
                        ui.horizontal_wrapped(|ui| {
                            if secondary_button(ui, pal, if self.token_shown { "隐藏 Token" } else { "显示 Token" }).clicked() {
                                self.token_shown = !self.token_shown;
                            }
                            if secondary_icon_button(ui, pal, ICON_COPY, "复制 Token").clicked() {
                                if crate::inject::set_clipboard_text(&cfg.token) {
                                    self.notify("已复制 Token");
                                } else {
                                    self.notify("复制失败");
                                }
                            }
                            if secondary_icon_button(ui, pal, ICON_COPY, "复制配对链接").clicked() {
                                if !uri.is_empty() && crate::inject::set_clipboard_text(&uri) {
                                    self.notify("已复制配对链接");
                                } else {
                                    self.notify("暂无可用 IP");
                                }
                            }
                        });
                        ui.add_space(6.0);
                        if danger_icon_button(ui, pal, ICON_DELETE, "重置 Token…").clicked() {
                            self.confirm = Some(Confirm::ResetToken);
                        }
                    });
                });
                ui.add_space(10.0);
                ui.vertical(|ui| {
                    card(ui, &pal, |ui, pal| {
                        section_label(ui, pal, "已配对设备");
                        let devs = self.rt.device_list();
                        if devs.is_empty() {
                            ui.label(RichText::new("暂无设备").color(pal.muted).size(13.0));
                        }
                        let mut remove_id: Option<String> = None;
                        for d in &devs {
                            ui.horizontal(|ui| {
                                ui.label(RichText::new(&d.name).color(pal.text).size(14.0).strong());
                                ui.label(RichText::new(format!("最后连接 {}", fmt_ts(d.last_seen))).color(pal.muted).size(12.0));
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    if secondary_icon_button(ui, pal, ICON_DELETE, "移除").clicked() {
                                        remove_id = Some(d.id.clone());
                                    }
                                });
                            });
                            ui.separator();
                        }
                        if let Some(id) = remove_id {
                            self.rt.remove_device(&id);
                            self.notify("已移除设备");
                        }
                    });
                    ui.add_space(10.0);
                    card(ui, &pal, |ui, pal| {
                        section_label(ui, pal, "防火墙");
                        self.firewall_widget(ui, pal, cfg.port);
                    });
                });
            });
            ui.add_space(16.0);
        });
    }

    // ------------------------------------------------------------ 页面：词典

    fn ui_dictionary(&mut self, ui: &mut Ui) {
        let pal = self.palette.clone();
        heading(ui, &pal, "词典与热词");
        if !self.dict_loaded {
            self.load_dictionary();
        }
        ScrollArea::vertical().show(ui, |ui| {
            card(ui, &pal, |ui, pal| {
                section_label(ui, pal, &format!("词条（{}）", self.dict_items.len()));
                Frame::new()
                    .fill(pal.input_bg)
                    .stroke(Stroke::new(1.0, pal.border))
                    .corner_radius(CornerRadius::same(6))
                    .inner_margin(Margin::same(4))
                    .show(ui, |ui| {
                        ScrollArea::vertical().max_height(270.0).auto_shrink([false, false]).show(ui, |ui| {
                            if self.dict_items.is_empty() {
                                ui.add_space(26.0);
                                ui.horizontal(|ui| {
                                    ui.add_space(12.0);
                                    ui.label(RichText::new("暂无词条").color(pal.muted));
                                });
                                ui.add_space(26.0);
                            }
                            let mut clicked: Option<usize> = None;
                            for (i, it) in self.dict_items.iter().enumerate() {
                                let selected = self.dict_selected == Some(i);
                                let fill = if selected { pal.accent.gamma_multiply(0.22) } else { Color32::TRANSPARENT };
                                let resp = Frame::new()
                                    .fill(fill)
                                    .corner_radius(CornerRadius::same(5))
                                    .inner_margin(Margin::symmetric(10, 6))
                                    .show(ui, |ui| {
                                        ui.horizontal(|ui| {
                                            ui.add_sized(
                                                [230.0, 20.0],
                                                Label::new(RichText::new(&it.from).color(pal.text).size(14.0)),
                                            );
                                            ui.label(RichText::new("→").color(pal.muted));
                                            ui.label(RichText::new(&it.to).color(pal.text).size(14.0));
                                        });
                                    })
                                    .response
                                    .interact(Sense::click());
                                if resp.clicked() {
                                    clicked = Some(i);
                                }
                            }
                            if let Some(i) = clicked {
                                self.dict_selected = Some(i);
                                self.dict_from = self.dict_items[i].from.clone();
                                self.dict_to = self.dict_items[i].to.clone();
                            }
                        });
                    });
                ui.add_space(10.0);
                ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        ui.label(RichText::new("原词").color(pal.muted).size(12.0));
                        ui.add(TextEdit::singleline(&mut self.dict_from).desired_width(240.0));
                    });
                    ui.vertical(|ui| {
                        ui.label(RichText::new("替换为").color(pal.muted).size(12.0));
                        ui.add(TextEdit::singleline(&mut self.dict_to).desired_width(240.0));
                    });
                    ui.add_space(4.0);
                    if primary_icon_button(ui, pal, ICON_ADD, "添加 / 更新").clicked() {
                        self.dict_add_or_update();
                    }
                });
                ui.add_space(10.0);
                ui.horizontal_wrapped(|ui| {
                    if primary_icon_button(ui, pal, ICON_SAVE, "保存并生效").clicked() {
                        self.dict_save();
                    }
                    let del = ui
                        .add_enabled_ui(self.dict_selected.is_some(), |ui| {
                            danger_icon_button(ui, pal, ICON_DELETE, "删除选中")
                        })
                        .inner;
                    if del.clicked() {
                        self.dict_delete();
                    }
                    if secondary_icon_button(ui, pal, ICON_REFRESH, "重新读取文件").clicked() {
                        self.load_dictionary();
                        self.dict_msg = Some(("已从 rules.yaml 重新读取".to_string(), true));
                    }
                    if secondary_icon_button(ui, pal, ICON_FOLDER, "打开 rules.yaml").clicked() {
                        shell_open(&self.rt.rules_file);
                    }
                });
                if let Some((msg, ok)) = &self.dict_msg {
                    ui.add_space(6.0);
                    ui.add(Label::new(RichText::new(msg).color(if *ok { pal.green } else { pal.amber }).size(13.0)).wrap());
                }
            });
        });
    }

    // ------------------------------------------------------------ 页面：历史

    fn ui_history(&mut self, ui: &mut Ui) {
        let pal = self.palette.clone();
        heading(ui, &pal, "记录");
        ScrollArea::vertical().show(ui, |ui| {
            card(ui, &pal, |ui, pal| {
                let mut keep = self.rt.config().keep_history;
                let mut changed = false;
                ui.horizontal(|ui| {
                    if toggle_row(ui, pal, "保留历史记录", &mut keep) {
                        changed = true;
                    }
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if secondary_icon_button(ui, pal, ICON_FOLDER_OPEN, "打开收件箱文件夹").clicked() {
                            let dir = self.rt.inbox_dir();
                            let _ = std::fs::create_dir_all(&dir);
                            shell_open(&dir);
                        }
                    });
                });
                if changed {
                    let mut cfg = self.rt.config();
                    cfg.keep_history = keep;
                    match self.rt.apply_config(cfg) {
                        Ok(_) => self.notify(if keep { "已开启历史记录" } else { "已关闭并清空历史记录" }),
                        Err(e) => self.notify(format!("保存失败：{e}")),
                    }
                }
            });
            ui.add_space(10.0);
            // 类型筛选 + 搜索
            let mut filter = self.history_filter;
            let mut query = std::mem::take(&mut self.history_query);
            let mut filter_changed = false;
            ui.horizontal_wrapped(|ui| {
                for f in [
                    RecordFilter::All,
                    RecordFilter::Voice,
                    RecordFilter::Text,
                    RecordFilter::Image,
                    RecordFilter::Pdf,
                ] {
                    if ui.selectable_label(filter == f, f.label()).clicked() && filter != f {
                        filter = f;
                        filter_changed = true;
                    }
                }
                if ui
                    .add(TextEdit::singleline(&mut query).hint_text("搜索记录").desired_width(180.0))
                    .changed()
                {
                    filter_changed = true;
                }
            });
            self.history_filter = filter;
            self.history_query = query;
            if filter_changed {
                self.history_limit = 40;
            }
            ui.add_space(8.0);
            let all = merged_records(&self.rt);
            let all_empty = all.is_empty();
            let history_count = all.iter().filter(|r| matches!(r, RecordRow::History(_))).count();
            let media_count = all.iter().filter(|r| matches!(r, RecordRow::Media(_))).count();
            let query_lower = self.history_query.trim().to_lowercase();
            let rows: Vec<RecordRow> = all
                .into_iter()
                .filter(|r| filter.matches(r))
                .filter(|r| {
                    if query_lower.is_empty() {
                        return true;
                    }
                    match r {
                        RecordRow::History(h) => h.text.to_lowercase().contains(&query_lower),
                        RecordRow::Media(m) => m.name.to_lowercase().contains(&query_lower),
                    }
                })
                .collect();
            if rows.is_empty() {
                card(ui, &pal, |ui, pal| {
                    if history_count > 0 || media_count > 0 {
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if media_count > 0 && danger_icon_button(ui, pal, ICON_DELETE, "清空收件箱").clicked() {
                                self.confirm = Some(Confirm::ClearInbox);
                            }
                            if history_count > 0 && danger_icon_button(ui, pal, ICON_DELETE, "清空历史").clicked() {
                                self.confirm = Some(Confirm::ClearHistory);
                            }
                        });
                    }
                    ui.add_space(18.0);
                    ui.vertical_centered(|ui| {
                        ui.label(
                            RichText::new(if all_empty { "暂无记录" } else { "没有匹配的记录" })
                                .color(pal.muted)
                                .size(14.0),
                        );
                    });
                    ui.add_space(18.0);
                });
            } else {
                let limit = self.history_limit.max(1);
                let shown = rows.len().min(limit);
                card(ui, &pal, |ui, pal| {
                    ui.horizontal(|ui| {
                        section_label(ui, pal, &format!("共 {} 条", rows.len()));
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if media_count > 0 && danger_icon_button(ui, pal, ICON_DELETE, "清空收件箱").clicked() {
                                self.confirm = Some(Confirm::ClearInbox);
                            }
                            if history_count > 0 && danger_icon_button(ui, pal, ICON_DELETE, "清空历史").clicked() {
                                self.confirm = Some(Confirm::ClearHistory);
                            }
                        });
                    });
                    for (i, row) in rows.iter().take(shown).enumerate() {
                        let more = i + 1 < shown;
                        match row {
                            RecordRow::History(it) => self.history_row(ui, pal, it, false, more),
                            RecordRow::Media(m) => self.inbox_row(ui, pal, m, false, more),
                        }
                    }
                    if rows.len() > shown {
                        ui.add_space(6.0);
                        ui.vertical_centered(|ui| {
                            if secondary_icon_button(
                                ui,
                                pal,
                                ICON_CHEVRON_DOWN,
                                &format!("显示更多（剩余 {} 条）", rows.len() - shown),
                            )
                            .clicked()
                            {
                                self.history_limit = shown + 40;
                            }
                        });
                    }
                });
            }
        });
    }

    // ------------------------------------------------------------ 页面：设置

    fn ui_settings(&mut self, ui: &mut Ui) {
        let pal = self.palette.clone();
        heading(ui, &pal, "设置");
        if !self.settings_loaded {
            self.settings = SettingsForm::load(&self.rt.config());
            self.settings_baseline = self.settings.clone();
            self.settings_loaded = true;
        }
        // 顶部固定栏：分类 Tab + 始终可见的保存/重载
        let mut save_clicked = false;
        let mut reload_clicked = false;
        ui.horizontal(|ui| {
            for (tab, icon, label) in [
                (SettingsTab::General, ICON_TOOLS, "常规"),
                (SettingsTab::Intelligence, ICON_BOLT, "智能整理"),
                (SettingsTab::Service, ICON_INFO, "服务与关于"),
            ] {
                let selected = self.settings_tab == tab;
                let color = if selected { pal.accent } else { pal.text };
                let job = icon_job(icon, label, color, 13.5);
                if ui.selectable_label(selected, job).clicked() {
                    self.settings_tab = tab;
                }
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if primary_icon_button(ui, &pal, ICON_SAVE, "保存设置").clicked() {
                    save_clicked = true;
                }
                if secondary_icon_button(ui, &pal, ICON_REFRESH, "重新载入当前设置").clicked() {
                    reload_clicked = true;
                }
                if self.settings.differs_from(&self.settings_baseline) {
                    ui.label(icon_job(ICON_WARNING, "有未保存更改", pal.amber, 12.5));
                }
            });
        });
        if let Some((msg, ok)) = &self.settings_msg {
            ui.add_space(4.0);
            ui.add(Label::new(RichText::new(msg).color(if *ok { pal.green } else { pal.amber }).size(13.0)).wrap());
        }
        ui.add_space(6.0);
        ui.separator();
        ui.add_space(4.0);
        if save_clicked {
            self.settings_save();
        }
        if reload_clicked {
            self.settings = SettingsForm::load(&self.rt.config());
            self.settings_baseline = self.settings.clone();
            self.settings_msg = Some(("已重新载入当前设置".to_string(), true));
        }
        let tab_now = self.settings_tab;
        ScrollArea::vertical().show(ui, |ui| {
            if tab_now == SettingsTab::Service {
            card(ui, &pal, |ui, pal| {
                section_label(ui, pal, "服务");
                ui.horizontal(|ui| {
                    ui.add_sized([110.0, 24.0], Label::new(RichText::new("监听地址").color(pal.muted).size(13.5)));
                    egui::ComboBox::from_id_salt("cfg_host")
                        .width(380.0)
                        .selected_text(RichText::new(self.settings.hosts[self.settings.host_idx].0.clone()).color(pal.text))
                        .show_ui(ui, |ui| {
                            for (i, (disp, _)) in self.settings.hosts.iter().enumerate() {
                                if ui.selectable_label(i == self.settings.host_idx, disp).clicked() {
                                    self.settings.host_idx = i;
                                }
                            }
                        });
                });
                ui.horizontal(|ui| {
                    ui.add_sized([110.0, 24.0], Label::new(RichText::new("端口").color(pal.muted).size(13.5)));
                    ui.add(TextEdit::singleline(&mut self.settings.port).desired_width(90.0).hint_text("17890"));
                });
            });
            }
            ui.add_space(10.0);
            if tab_now == SettingsTab::General {
            card(ui, &pal, |ui, pal| {
                section_label(ui, pal, "粘贴");
                ui.horizontal(|ui| {
                    ui.add_sized([110.0, 24.0], Label::new(RichText::new("粘贴方式").color(pal.muted).size(13.5)));
                    egui::ComboBox::from_id_salt("cfg_paste")
                        .width(300.0)
                        .selected_text(match self.settings.paste_method.as_str() {
                            "clipboard" => "剪贴板 + Ctrl+V",
                            "direct" => "SendInput Unicode 逐字",
                            _ => "自动",
                        })
                        .show_ui(ui, |ui| {
                            for (v, label) in [
                                ("auto", "自动"),
                                ("clipboard", "剪贴板 + Ctrl+V"),
                                ("direct", "SendInput Unicode 逐字"),
                            ] {
                                if ui.selectable_label(self.settings.paste_method == v, label).clicked() {
                                    self.settings.paste_method = v.to_string();
                                }
                            }
                        });
                });
                ui.horizontal(|ui| {
                    toggle_row(ui, pal, "粘贴后恢复原剪贴板", &mut self.settings.restore_clipboard);
                    ui.add_space(14.0);
                    ui.label(RichText::new("恢复延迟（毫秒）").color(pal.muted).size(13.0));
                    ui.add(TextEdit::singleline(&mut self.settings.restore_delay).desired_width(64.0).hint_text("200"));
                });
                toggle_row(ui, pal, "智能恢复", &mut self.settings.smart_restore);
            });
            }
            ui.add_space(10.0);
            if tab_now == SettingsTab::General {
            card(ui, &pal, |ui, pal| {
                section_label(ui, pal, "整理与历史");
                ui.horizontal(|ui| {
                    ui.add_sized([110.0, 24.0], Label::new(RichText::new("整理强度").color(pal.muted).size(13.5)));
                    egui::ComboBox::from_id_salt("cfg_mode")
                        .width(300.0)
                        .selected_text(if self.settings.default_mode == "raw" { "原样直发" } else { "轻整理" })
                        .show_ui(ui, |ui| {
                            for (v, label) in [("light", "轻整理"), ("raw", "原样直发")] {
                                if ui.selectable_label(self.settings.default_mode == v, label).clicked() {
                                    self.settings.default_mode = v.to_string();
                                }
                            }
                        });
                });
                ui.horizontal(|ui| {
                    toggle_row(ui, pal, "保留最近 20 条历史", &mut self.settings.keep_history);
                    ui.add_space(14.0);
                    ui.label(RichText::new("识别线程数").color(pal.muted).size(13.0));
                    ui.add(TextEdit::singleline(&mut self.settings.num_threads).desired_width(52.0).hint_text("4"));
                    ui.add_space(10.0);
                    toggle_row(ui, pal, "启动时预热模型", &mut self.settings.warmup);
                });
                ui.horizontal_wrapped(|ui| {
                    if secondary_icon_button(ui, pal, ICON_FOLDER, "打开规则文件").clicked() {
                        shell_open(&self.rt.rules_file);
                    }
                    if secondary_icon_button(ui, pal, ICON_REFRESH, "重新加载规则").clicked() {
                        let n = self.rt.effective_rules().command_map.len();
                        self.rt.reload_rules();
                        self.notify(format!("规则已重新加载（{n} 项）"));
                    }
                    if secondary_icon_button(ui, pal, ICON_BOOK, "词典与热词").clicked() {
                        self.set_pane(Pane::Dictionary);
                    }
                });
            });
            }
            ui.add_space(10.0);
            if tab_now == SettingsTab::General {
            card(ui, &pal, |ui, pal| {
                section_label(ui, pal, "接收提醒");
                ui.horizontal(|ui| {
                    toggle_row(ui, pal, "Windows 系统通知", &mut self.settings.notify_balloon);
                    ui.add_space(14.0);
                    toggle_row(ui, pal, "桌面浮层通知", &mut self.settings.notify_popup);
                    ui.add_space(14.0);
                    toggle_row(ui, pal, "提示音", &mut self.settings.notify_sound);
                });
                ui.horizontal(|ui| {
                    toggle_row(ui, pal, "任务栏闪烁", &mut self.settings.notify_flash);
                    ui.add_space(14.0);
                    toggle_row(ui, pal, "应用内提示", &mut self.settings.notify_toast);
                });
            });
            }
            ui.add_space(10.0);
            if tab_now == SettingsTab::Intelligence {
            card(ui, &pal, |ui, pal| {
                section_label(ui, pal, "智能润色");
                toggle_row(ui, pal, "启用本地模型润色", &mut self.settings.llm_enabled);
                let cfg_now = self.rt.config();
                let selected_id = if self.settings.llm_model.trim().is_empty() {
                    llm::resolve_model_id(&cfg_now)
                } else {
                    self.settings.llm_model.trim().to_string()
                };
                let st = self.rt.llm.ui_status_for(&selected_id, self.settings.llm_enabled);
                let selected_name = llm::find_model(&st.model_id)
                    .map(|s| s.name.clone())
                    .unwrap_or_else(|| "—".to_string());
                ui.horizontal(|ui| {
                    ui.add_sized([110.0, 24.0], Label::new(RichText::new("模型").color(pal.muted).size(13.5)));
                    egui::ComboBox::from_id_salt("cfg_llm_model")
                        .width(380.0)
                        .selected_text(RichText::new(selected_name).color(pal.text))
                        .show_ui(ui, |ui| {
                            for spec in &llm::manifest().models {
                                let label = format!("{}（{} MB）", spec.name, spec.size / 1_000_000);
                                if ui.selectable_label(self.settings.llm_model == spec.id, label).clicked() {
                                    self.settings.llm_model = spec.id.clone();
                                }
                            }
                        });
                });
                let (state_text, state_color) = if st.verifying {
                    ("校验中…".to_string(), pal.accent)
                } else if st.loading {
                    ("加载中…".to_string(), pal.accent)
                } else if !st.last_error.is_empty() {
                    (st.last_error.clone(), pal.amber)
                } else if st.integrity == llm::ModelIntegrity::Missing {
                    ("模型文件缺失".to_string(), pal.amber)
                } else if st.integrity == llm::ModelIntegrity::Corrupt {
                    ("模型文件损坏".to_string(), pal.amber)
                } else if !st.verified {
                    ("未下载".to_string(), pal.muted)
                } else if !st.runtime_found {
                    ("缺少运行环境".to_string(), pal.amber)
                } else {
                    ("已就绪".to_string(), pal.green)
                };
                ui.horizontal(|ui| {
                    ui.add_sized([110.0, 24.0], Label::new(RichText::new("状态").color(pal.muted).size(13.5)));
                    ui.label(RichText::new(state_text).color(state_color).size(13.5));
                });
                let model_url = llm::find_model(&st.model_id).map(|s| s.page.clone()).unwrap_or_default();
                let runtime_url = llm::manifest().runtime.zip_url.clone();
                ui.horizontal_wrapped(|ui| {
                    if secondary_icon_button(ui, pal, ICON_DOWNLOAD, "打开下载页").clicked() {
                        shell_open_target(&model_url);
                    }
                    if secondary_icon_button(ui, pal, ICON_IMPORT, "选择模型文件").clicked() && !st.verifying && !st.loading {
                        if let Some(path) = pick_gguf_file(self.hwnd) {
                            let svc = self.rt.llm.clone();
                            let model_id = st.model_id.clone();
                            std::thread::spawn(move || svc.import_blocking(path, model_id));
                        }
                    }
                    if secondary_icon_button(ui, pal, ICON_REFRESH, "重新扫描").clicked() && !st.verifying {
                        let svc = self.rt.llm.clone();
                        std::thread::spawn(move || svc.rescan_blocking());
                    }
                    if !st.runtime_found && secondary_icon_button(ui, pal, ICON_DOWNLOAD, "运行环境下载页").clicked() {
                        shell_open_target(&runtime_url);
                    }
                });
                ui.horizontal(|ui| {
                    ui.add_sized([110.0, 24.0], Label::new(RichText::new("润色线程数").color(pal.muted).size(13.5)));
                    ui.add(TextEdit::singleline(&mut self.settings.llm_threads).desired_width(52.0).hint_text("4"));
                });
            });
            }
            ui.add_space(10.0);
            if tab_now == SettingsTab::Intelligence {
            card(ui, &pal, |ui, pal| {
                section_label(ui, pal, "在线整理");
                toggle_row(ui, pal, "启用在线整理", &mut self.settings.online_enabled);
                ui.horizontal(|ui| {
                    ui.add_sized([110.0, 24.0], Label::new(RichText::new("服务").color(pal.muted).size(13.5)));
                    let service_label = if self.settings.online_provider == "custom" { "自定义" } else { "DeepSeek" };
                    egui::ComboBox::from_id_salt("cfg_online_provider")
                        .width(300.0)
                        .selected_text(RichText::new(service_label).color(pal.text))
                        .show_ui(ui, |ui| {
                            for (v, label) in [("deepseek", "DeepSeek"), ("custom", "自定义")] {
                                if ui.selectable_label(self.settings.online_provider == v, label).clicked() {
                                    self.settings.online_provider = v.to_string();
                                }
                            }
                        });
                });
                if self.settings.online_provider == "custom" {
                    ui.horizontal(|ui| {
                        ui.add_sized([110.0, 24.0], Label::new(RichText::new("接口地址").color(pal.muted).size(13.5)));
                        ui.add(TextEdit::singleline(&mut self.settings.online_base_url).desired_width(360.0));
                    });
                    ui.horizontal(|ui| {
                        ui.add_sized([110.0, 24.0], Label::new(RichText::new("模型").color(pal.muted).size(13.5)));
                        ui.add(TextEdit::singleline(&mut self.settings.online_model).desired_width(240.0));
                    });
                } else {
                    ui.horizontal(|ui| {
                        ui.add_sized([110.0, 24.0], Label::new(RichText::new("模型").color(pal.muted).size(13.5)));
                        ui.label(RichText::new(config::DEEPSEEK_MODEL).color(pal.text).size(13.5));
                    });
                }
                let mut key_present = online::has_api_key();
                ui.horizontal(|ui| {
                    ui.add_sized([110.0, 24.0], Label::new(RichText::new("API Key").color(pal.muted).size(13.5)));
                    ui.add(
                        TextEdit::singleline(&mut self.settings.online_key_input)
                            .password(true)
                            .desired_width(240.0),
                    );
                    if key_present && secondary_icon_button(ui, pal, ICON_DELETE, "清除 Key").clicked() {
                        match online::delete_api_key() {
                            Ok(_) => {
                                key_present = false;
                                self.settings.online_key_input.clear();
                                self.settings_msg = Some(("已清除 Key".to_string(), true));
                            }
                            Err(e) => {
                                self.settings_msg = Some((format!("清除 Key 失败：{e}"), false));
                            }
                        }
                    }
                });
                let cfg_now = self.rt.config();
                let usage = self.rt.online.usage_snapshot();
                let limit = cfg_now.online_daily_limit.clamp(1, config::ONLINE_DAILY_LIMIT_MAX);
                let provider_ds = cfg_now.online_provider != "custom";
                let last = self.rt.online.last_snapshot();
                let (state_text, state_color) = if !cfg_now.online_enabled {
                    ("未启用".to_string(), pal.muted)
                } else if provider_ds && !key_present {
                    ("未配置 Key".to_string(), pal.amber)
                } else if usage.calls >= limit {
                    ("已达今日上限".to_string(), pal.amber)
                } else if let Some(l) = last.as_ref().filter(|l| l.status == "fallback") {
                    let text = match l.reason.as_str() {
                        "auth" => "鉴权失败",
                        "insufficient_balance" => "余额不足",
                        "rate_limit" => "触发限流",
                        "timeout" => "请求超时",
                        "network" => "网络错误",
                        "invalid_output" => "输出异常",
                        "too_long" => "文本过长",
                        "missing_key" => "未配置 Key",
                        "daily_limit" => "已达今日上限",
                        _ => "服务异常",
                    };
                    (text.to_string(), pal.amber)
                } else {
                    ("已就绪".to_string(), pal.green)
                };
                ui.horizontal(|ui| {
                    ui.add_sized([110.0, 24.0], Label::new(RichText::new("状态").color(pal.muted).size(13.5)));
                    ui.label(RichText::new(state_text).color(state_color).size(13.5));
                });
                ui.horizontal(|ui| {
                    ui.add_sized([110.0, 24.0], Label::new(RichText::new("每日上限").color(pal.muted).size(13.5)));
                    ui.add(TextEdit::singleline(&mut self.settings.online_daily_limit).desired_width(56.0).hint_text("100"));
                });
                ui.horizontal(|ui| {
                    ui.add_sized([110.0, 24.0], Label::new(RichText::new("今日调用").color(pal.muted).size(13.5)));
                    let mut text = format!(
                        "{} / {} · {} tokens",
                        usage.calls,
                        limit,
                        usage.prompt_tokens + usage.completion_tokens
                    );
                    if provider_ds {
                        text.push_str(&format!(" · ¥{:.4}", usage.cost_yuan));
                    }
                    ui.label(RichText::new(text).color(pal.text).size(13.5));
                });
            });
            }
            ui.add_space(10.0);
            if tab_now == SettingsTab::General {
            card(ui, &pal, |ui, pal| {
                section_label(ui, pal, "启动与网络");
                toggle_row(ui, pal, "开机自动启动", &mut self.settings.autostart);
                toggle_row(ui, pal, "全局快捷键 Ctrl+Alt+Space 暂停 / Ctrl+Alt+R 重贴", &mut self.settings.hotkey_enabled);
                ui.add_space(4.0);
                self.firewall_widget(ui, pal, self.rt.config().port);
            });
            }
            ui.add_space(10.0);
            if tab_now == SettingsTab::Service {
            card(ui, &pal, |ui, pal| {
                section_label(ui, pal, "诊断与日志");
                ui.horizontal_wrapped(|ui| {
                    if secondary_icon_button(ui, pal, ICON_DOWNLOAD, "导出诊断日志").clicked() {
                        self.export_diag();
                    }
                    if secondary_icon_button(ui, pal, ICON_FOLDER_OPEN, "打开日志目录").clicked() {
                        self.open_logs();
                    }
                });
            });
            ui.add_space(10.0);
            card(ui, &pal, |ui, pal| {
                section_label(ui, pal, "关于与退出");
                ui.horizontal(|ui| {
                    ui.label(RichText::new(format!("瞬语 {VERSION}")).color(pal.text).size(13.5));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if secondary_icon_button(ui, pal, ICON_POWER, "退出瞬语").clicked() {
                            self.exiting = true;
                            ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
                        }
                    });
                });
            });
            }
            ui.add_space(16.0);
        });
    }

    fn ui_confirm(&mut self, ctx: &egui::Context) {
        let Some(kind) = self.confirm else { return };
        let pal = self.palette.clone();
        let (title, body, action) = match kind {
            Confirm::ResetToken => ("重置配对 Token？", "重置后所有已配对的手机会立即失效，需要重新扫描新的二维码。", "重置 Token"),
            Confirm::ClearHistory => ("清空历史？", "将删除电脑端全部最近历史记录。", "清空历史"),
            Confirm::ClearInbox => ("清空收件箱？", "将删除收件箱内的全部文件。", "清空收件箱"),
        };
        let mut close = false;
        // 模态遮罩：拦截背景点击；点击遮罩或按 Esc 取消
        let screen = ctx.screen_rect();
        egui::Area::new(egui::Id::new("confirm-backdrop"))
            .order(egui::Order::Middle)
            .fixed_pos(screen.min)
            .constrain(false)
            .show(ctx, |ui| {
                let (rect, resp) = ui.allocate_exact_size(screen.size(), Sense::click());
                ui.painter().rect_filled(
                    rect,
                    CornerRadius::same(0),
                    Color32::from_black_alpha(if pal.light { 96 } else { 140 }),
                );
                if resp.clicked() {
                    close = true;
                }
            });
        if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            close = true;
        }
        egui::Window::new("confirm-dialog")
            .title_bar(false)
            .collapsible(false)
            .resizable(false)
            .anchor(Align2::CENTER_CENTER, [0.0, 0.0])
            .order(egui::Order::Foreground)
            .frame(
                Frame::new()
                    .fill(pal.card)
                    .stroke(Stroke::new(1.0, pal.border))
                    .corner_radius(CornerRadius::same(10))
                    .inner_margin(Margin::same(20)),
            )
            .show(ctx, |ui| {
                ui.set_width(360.0);
                ui.label(RichText::new(title).color(pal.text).size(17.0).strong());
                ui.add_space(6.0);
                ui.add(Label::new(RichText::new(body).color(pal.muted).size(13.5)).wrap());
                ui.add_space(14.0);
                ui.horizontal(|ui| {
                    if danger_icon_button(ui, &pal, ICON_DELETE, action).clicked() {
                        match kind {
                            Confirm::ResetToken => match self.rt.reset_token() {
                                Ok(_) => {
                                    self.qr_cache = None;
                                    self.notify("Token 已重置，请让手机重新扫码");
                                }
                                Err(e) => self.notify(format!("重置失败：{e}")),
                            },
                            Confirm::ClearHistory => {
                                self.rt.clear_history();
                                self.notify("历史已清空");
                            }
                            Confirm::ClearInbox => {
                                let n = self.rt.clear_inbox();
                                self.notify(format!("已清空收件箱（{n} 项）"));
                            }
                        }
                        close = true;
                    }
                    if secondary_button(ui, &pal, "取消").clicked() {
                        close = true;
                    }
                });
            });
        if close {
            self.confirm = None;
        }
    }

    fn ui_toast(&mut self, ctx: &egui::Context) {
        let pal = &self.palette;
        let toast = self.shared.toast.lock().ok().and_then(|t| t.clone());
        let Some((msg, at)) = toast else { return };
        if at.elapsed() > Duration::from_secs(4) {
            if let Ok(mut t) = self.shared.toast.lock() {
                *t = None;
            }
            return;
        }
        egui::Area::new(egui::Id::new("shunyu-toast"))
            .anchor(Align2::CENTER_BOTTOM, [0.0, -24.0])
            .order(egui::Order::Tooltip)
            .interactable(false)
            .show(ctx, |ui| {
                Frame::new()
                    .fill(if pal.light { Color32::from_rgb(40, 40, 40) } else { Color32::from_rgb(230, 230, 230) })
                    .corner_radius(CornerRadius::same(16))
                    .inner_margin(Margin::symmetric(16, 8))
                    .show(ui, |ui| {
                        ui.add(Label::new(RichText::new(msg).color(if pal.light { Color32::WHITE } else { Color32::from_rgb(20, 20, 20) }).size(13.5)).wrap());
                    });
            });
    }
}

fn stat_card(ui: &mut Ui, pal: &Palette, icon: &str, title: &str, value: &str, detail: &str, color: Color32) {
    Frame::new()
        .fill(pal.card)
        .stroke(Stroke::new(1.0, pal.border))
        .corner_radius(CornerRadius::same(8))
        .inner_margin(Margin::same(14))
        .show(ui, |ui| {
            ui.set_min_height(86.0);
            ui.label(icon_job(icon, title, pal.muted, 12.0));
            ui.add_space(2.0);
            ui.label(RichText::new(value).color(color).size(19.0).strong());
            if !detail.is_empty() {
                ui.add_space(2.0);
                ui.add(Label::new(RichText::new(detail).color(pal.muted).size(11.5)).wrap());
            }
        });
}

impl eframe::App for ShunyuApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        ctx.request_repaint_after(Duration::from_millis(200));
        self.poll_background(ctx);

        let pal = self.palette.clone();
        egui::SidePanel::left("nav")
            .resizable(false)
            .exact_width(212.0)
            .frame(Frame::new().fill(pal.sidebar).inner_margin(Margin::symmetric(18, 16)))
            .show(ctx, |ui| {
                ui.set_width(176.0);
                self.ui_sidebar(ui);
            });
        egui::CentralPanel::default()
            .frame(Frame::new().fill(pal.bg).inner_margin(Margin::symmetric(24, 18)))
            .show(ctx, |ui| match self.pane {
                Pane::Overview => self.ui_overview(ui),
                Pane::Pairing => self.ui_pairing(ui),
                Pane::Dictionary => self.ui_dictionary(ui),
                Pane::History => self.ui_history(ui),
                Pane::Settings => self.ui_settings(ui),
            });

        self.ui_confirm(ctx);
        self.ui_toast(ctx);
    }
}

impl Drop for ShunyuApp {
    fn drop(&mut self) {
        self.shared.exiting.store(true, Ordering::SeqCst);
        if let Some(m) = &self.hotkey_manager {
            if self.hotkey_registered {
                let _ = m.unregister(self.hotkey);
            }
            if self.repaste_registered {
                let _ = m.unregister(self.hotkey_repaste);
            }
        }
        if let Some(h) = self.tray_thread.take() {
            let _ = h.join();
        }
        log::info!(target: "shunyu", "[app] 界面退出");
    }
}

pub fn run(runtime: Arc<Runtime>, shared: Arc<SharedUi>, minimized: bool) -> eframe::Result {
    let (rgba, w, h) = crate::tray::window_icon_rgba(64);
    let icon = egui::IconData { rgba, width: w, height: h };
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title(crate::tray::WINDOW_TITLE)
            .with_app_id("shunyu.native")
            .with_inner_size([1060.0, 730.0])
            .with_min_inner_size([1040.0, 640.0])
            .with_icon(Arc::new(icon))
            .with_visible(!minimized),
        ..Default::default()
    };
    let rt = runtime.clone();
    let sh = shared.clone();
    eframe::run_native(
        crate::tray::WINDOW_TITLE,
        options,
        Box::new(move |cc| Ok(Box::new(ShunyuApp::new(cc, rt, sh)))),
    )
}
