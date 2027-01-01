//! Win11 Fluent 风格调色板：跟随系统深浅色与强调色；加载系统中文字体与 DWM 标题栏。

use eframe::egui::{self, Color32, CornerRadius, FontData, FontDefinitions, FontFamily, Margin, Stroke};
use std::ffi::c_void;
use std::sync::Arc;
use winreg::enums::HKEY_CURRENT_USER;
use winreg::RegKey;

#[derive(Clone, PartialEq)]
pub struct Palette {
    pub light: bool,
    pub accent: Color32,
    pub accent_hover: Color32,
    pub on_accent: Color32,
    pub bg: Color32,
    pub sidebar: Color32,
    pub card: Color32,
    pub control: Color32,
    pub control_hover: Color32,
    pub border: Color32,
    pub text: Color32,
    pub muted: Color32,
    pub input_bg: Color32,
    pub green: Color32,
    pub amber: Color32,
    pub red: Color32,
    pub qr_bg: Color32,
    pub qr_fg: Color32,
}

fn read_dword(path: &str, value: &str) -> Option<u32> {
    RegKey::predef(HKEY_CURRENT_USER)
        .open_subkey(path)
        .ok()
        .and_then(|k| k.get_value::<u32, _>(value).ok())
}

fn lum(c: Color32) -> f32 {
    (0.2126 * c.r() as f32 + 0.7152 * c.g() as f32 + 0.0722 * c.b() as f32) / 255.0
}

fn mix(a: Color32, b: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    let f = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
    Color32::from_rgb(f(a.r(), b.r()), f(a.g(), b.g()), f(a.b(), b.b()))
}

fn system_accent() -> Color32 {
    for (path, value) in [
        (r"Software\Microsoft\Windows\DWM", "AccentColor"),
        (r"Software\Microsoft\Windows\CurrentVersion\Explorer\Accent", "AccentColor"),
    ] {
        if let Some(v) = read_dword(path, value) {
            // 注册表 AccentColor 为 0xAABBGGRR
            let r = (v & 0xFF) as u8;
            let g = ((v >> 8) & 0xFF) as u8;
            let b = ((v >> 16) & 0xFF) as u8;
            if r != 0 || g != 0 || b != 0 {
                return Color32::from_rgb(r, g, b);
            }
        }
    }
    Color32::from_rgb(255, 155, 61) // 瞬语琥珀
}

impl Palette {
    pub fn detect() -> Self {
        let light = read_dword(
            r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize",
            "AppsUseLightTheme",
        )
        .map(|v| v != 0)
        .unwrap_or(false);
        let base_accent = system_accent();
        let accent = if light {
            if lum(base_accent) > 0.72 { mix(base_accent, Color32::BLACK, 0.28) } else { base_accent }
        } else if lum(base_accent) < 0.42 {
            mix(base_accent, Color32::WHITE, 0.32)
        } else {
            base_accent
        };
        let accent_hover = if lum(accent) > 0.55 { mix(accent, Color32::BLACK, 0.12) } else { mix(accent, Color32::WHITE, 0.14) };
        let on_accent = if lum(accent) > 0.55 { Color32::from_rgb(20, 20, 20) } else { Color32::WHITE };
        if light {
            Self {
                light: true,
                accent,
                accent_hover,
                on_accent,
                bg: Color32::from_rgb(243, 243, 243),
                sidebar: Color32::from_rgb(236, 236, 236),
                card: Color32::from_rgb(255, 255, 255),
                control: Color32::from_rgb(249, 249, 249),
                control_hover: Color32::from_rgb(234, 234, 234),
                border: Color32::from_rgb(217, 217, 217),
                text: Color32::from_rgb(27, 27, 27),
                muted: Color32::from_rgb(100, 100, 100),
                input_bg: Color32::WHITE,
                green: Color32::from_rgb(24, 138, 74),
                amber: Color32::from_rgb(191, 110, 0),
                red: Color32::from_rgb(196, 43, 28),
                qr_bg: Color32::from_rgb(251, 247, 234),
                qr_fg: Color32::from_rgb(28, 28, 28),
            }
        } else {
            Self {
                light: false,
                accent,
                accent_hover,
                on_accent,
                bg: Color32::from_rgb(32, 32, 32),
                sidebar: Color32::from_rgb(26, 26, 26),
                card: Color32::from_rgb(43, 43, 43),
                control: Color32::from_rgb(54, 54, 54),
                control_hover: Color32::from_rgb(64, 64, 64),
                border: Color32::from_rgb(58, 58, 58),
                text: Color32::from_rgb(242, 242, 242),
                muted: Color32::from_rgb(168, 168, 168),
                input_bg: Color32::from_rgb(31, 31, 31),
                green: Color32::from_rgb(108, 203, 143),
                amber: Color32::from_rgb(255, 180, 84),
                red: Color32::from_rgb(255, 107, 107),
                qr_bg: Color32::from_rgb(251, 247, 234),
                qr_fg: Color32::from_rgb(28, 28, 28),
            }
        }
    }
}

pub fn install_fonts(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();
    let candidates = [
        r"C:\Windows\Fonts\msyh.ttc",
        r"C:\Windows\Fonts\simhei.ttf",
        r"C:\Windows\Fonts\msyh.ttf",
        r"C:\Windows\Fonts\simsun.ttc",
    ];
    if let Some(bytes) = candidates.iter().find_map(|p| std::fs::read(p).ok()) {
        let data = FontData::from_owned(bytes);
        fonts.font_data.insert("cjk".to_owned(), Arc::new(data));
        fonts
            .families
            .entry(FontFamily::Proportional)
            .or_default()
            .insert(0, "cjk".to_owned());
        fonts
            .families
            .entry(FontFamily::Monospace)
            .or_default()
            .insert(0, "cjk".to_owned());
    }
    // Segoe MDL2 Assets（Windows 10/11 自带）：单色 Fluent 线性图标，注册为独立字体族 "icons"
    if let Some(bytes) = [r"C:\Windows\Fonts\segmdl2.ttf", r"C:\Windows\Fonts\SegoeIcons.ttf"]
        .iter()
        .find_map(|p| std::fs::read(p).ok())
    {
        let data = FontData::from_owned(bytes);
        fonts.font_data.insert("icons".to_owned(), Arc::new(data));
        // fallback 到默认比例字体（提供替换字符，避免缺字警告）
        let mut family = vec!["icons".to_owned()];
        if let Some(prop) = fonts.families.get(&FontFamily::Proportional) {
            family.extend(prop.iter().cloned());
        }
        fonts
            .families
            .insert(FontFamily::Name("icons".into()), family);
    }
    ctx.set_fonts(fonts);
}

pub fn apply(ctx: &egui::Context, pal: &Palette) {
    let mut v = if pal.light { egui::Visuals::light() } else { egui::Visuals::dark() };
    v.override_text_color = Some(pal.text);
    v.panel_fill = pal.bg;
    v.window_fill = pal.card;
    v.window_stroke = Stroke::new(1.0, pal.border);
    v.window_corner_radius = CornerRadius::same(10);
    v.menu_corner_radius = CornerRadius::same(8);
    v.faint_bg_color = pal.card;
    v.extreme_bg_color = pal.input_bg;
    v.selection.bg_fill = pal.accent.gamma_multiply(0.35);
    v.selection.stroke = Stroke::new(1.0, pal.accent);
    v.hyperlink_color = pal.accent;
    v.widgets.noninteractive.bg_fill = pal.card;
    v.widgets.noninteractive.weak_bg_fill = pal.card;
    v.widgets.noninteractive.bg_stroke = Stroke::new(1.0, pal.border);
    v.widgets.noninteractive.fg_stroke = Stroke::new(1.0, pal.text);
    v.widgets.noninteractive.corner_radius = CornerRadius::same(6);
    v.widgets.inactive.bg_fill = pal.control;
    v.widgets.inactive.weak_bg_fill = pal.control;
    v.widgets.inactive.bg_stroke = Stroke::new(1.0, pal.border);
    v.widgets.inactive.fg_stroke = Stroke::new(1.0, pal.text);
    v.widgets.inactive.corner_radius = CornerRadius::same(6);
    v.widgets.hovered.bg_fill = pal.control_hover;
    v.widgets.hovered.weak_bg_fill = pal.control_hover;
    v.widgets.hovered.bg_stroke = Stroke::new(1.0, pal.accent.gamma_multiply(0.7));
    v.widgets.hovered.fg_stroke = Stroke::new(1.0, pal.text);
    v.widgets.hovered.corner_radius = CornerRadius::same(6);
    v.widgets.active.bg_fill = pal.control_hover;
    v.widgets.active.weak_bg_fill = pal.control_hover;
    v.widgets.active.bg_stroke = Stroke::new(1.0, pal.accent);
    v.widgets.active.fg_stroke = Stroke::new(1.0, pal.text);
    v.widgets.active.corner_radius = CornerRadius::same(6);
    v.widgets.open.bg_fill = pal.control;
    v.widgets.open.weak_bg_fill = pal.control;
    v.widgets.open.bg_stroke = Stroke::new(1.0, pal.border);
    v.widgets.open.fg_stroke = Stroke::new(1.0, pal.text);
    v.widgets.open.corner_radius = CornerRadius::same(6);
    ctx.set_visuals(v);
    ctx.all_styles_mut(|s| {
        s.spacing.item_spacing = egui::vec2(10.0, 8.0);
        s.spacing.button_padding = egui::vec2(14.0, 7.0);
        s.spacing.interact_size.y = 32.0;
        s.spacing.window_margin = Margin::same(14);
        s.text_styles.insert(egui::TextStyle::Heading, egui::FontId::proportional(22.0));
        s.text_styles.insert(egui::TextStyle::Body, egui::FontId::proportional(14.5));
        s.text_styles.insert(egui::TextStyle::Button, egui::FontId::proportional(14.0));
        s.text_styles.insert(egui::TextStyle::Small, egui::FontId::proportional(12.0));
        s.text_styles.insert(egui::TextStyle::Monospace, egui::FontId::proportional(13.5));
    });
}

pub fn apply_titlebar(hwnd: isize, light: bool) {
    if hwnd == 0 {
        return;
    }
    use windows_sys::Win32::Graphics::Dwm::DwmSetWindowAttribute;
    unsafe {
        let h = hwnd as *mut c_void;
        let dark: i32 = if light { 0 } else { 1 };
        let _ = DwmSetWindowAttribute(h, 20, &dark as *const i32 as *const c_void, 4);
        let corner: i32 = 2; // DWMWCP_ROUND（Win11）
        let _ = DwmSetWindowAttribute(h, 33, &corner as *const i32 as *const c_void, 4);
        let caption: u32 = if light { 0x00F3F3F3 } else { 0x001C1C1C };
        let _ = DwmSetWindowAttribute(h, 35, &caption as *const u32 as *const c_void, 4);
        let text: u32 = if light { 0x001B1B1B } else { 0x00F2F2F2 };
        let _ = DwmSetWindowAttribute(h, 36, &text as *const u32 as *const c_void, 4);
    }
}
