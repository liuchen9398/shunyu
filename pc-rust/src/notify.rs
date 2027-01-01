//! 手机内容到达时的系统提醒：右下角桌面通知浮层、托盘气泡、提示音、任务栏闪烁，以及事件摘要文案。
//!
//! 说明：
//! - 桌面通知浮层是独立的置顶无激活小窗（`NoticeWindow`），不抢焦点、不占任务栏，
//!   显示 5 秒或点击后打开主窗口；不依赖系统通知设置，Windows 关闭通知/专注助手时也能看到；
//! - 托盘气泡复用现有托盘图标（`tray-icon` 0.29 进程内首个图标 uID=1，运行时用
//!   `Shell_NotifyIconGetRect` 探测确认），通过 `NIM_MODIFY + NIF_INFO` 显示；
//! - 提示音播放系统自带的 `Windows Notify System Generic.wav`（异步、不阻塞），缺失时回退 `MessageBeep`；
//! - 气泡带 `NIIF_NOSOUND`，避免与“提示音”开关重复发声。

use std::ffi::c_void;
use std::os::windows::ffi::OsStrExt;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant};
use windows_sys::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, RECT, S_OK, WPARAM};
use windows_sys::Win32::Graphics::Gdi::{
    BeginPaint, CreateFontW, CreateSolidBrush, DeleteObject, DrawTextW, EndPaint, FillRect,
    FrameRect, GetDC, GetDeviceCaps, InvalidateRect, ReleaseDC, SelectObject, SetBkMode,
    SetTextColor, UpdateWindow, CLEARTYPE_QUALITY, CLIP_DEFAULT_PRECIS, DEFAULT_CHARSET,
    DEFAULT_PITCH, DT_END_ELLIPSIS, DT_LEFT, DT_NOPREFIX, DT_RIGHT, DT_SINGLELINE, DT_VCENTER,
    FF_DONTCARE, FW_NORMAL, FW_SEMIBOLD, HDC, HFONT, HGDIOBJ, LOGPIXELSX, OUT_DEFAULT_PRECIS,
    PAINTSTRUCT, TRANSPARENT,
};
use windows_sys::Win32::Media::Audio::{PlaySoundW, SND_ASYNC, SND_FILENAME, SND_NODEFAULT};
use windows_sys::Win32::System::Diagnostics::Debug::MessageBeep;
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::Shell::{
    Shell_NotifyIconGetRect, Shell_NotifyIconW, NIF_INFO, NIIF_INFO, NIIF_NOSOUND,
    NIIF_RESPECT_QUIET_TIME, NIM_MODIFY, NOTIFYICONDATAW, NOTIFYICONIDENTIFIER,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, FindWindowW, FlashWindowEx, GetClientRect,
    GetForegroundWindow, IsWindowVisible, LoadCursorW, RegisterClassW, SetWindowPos, ShowWindow,
    SystemParametersInfoW, CS_HREDRAW, CS_VREDRAW, FLASHWINFO, FLASHW_ALL, HWND_TOPMOST, IDC_HAND,
    MA_NOACTIVATE, MB_ICONASTERISK, SPI_GETWORKAREA, SWP_NOACTIVATE, SWP_SHOWWINDOW, SW_HIDE,
    WM_ERASEBKGND, WM_LBUTTONUP, WM_MOUSEACTIVATE, WM_PAINT, WNDCLASSW, WS_EX_NOACTIVATE,
    WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
};

/// 气泡正文与应用内 toast 摘要的最大字符数。
pub const PREVIEW_MAX_CHARS: usize = 36;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReceiveKind {
    Voice,
    Text,
    Image,
    File,
}

impl ReceiveKind {
    /// 气泡标题 / toast 前缀（如 `收到文本`）。
    pub fn title(self) -> &'static str {
        match self {
            ReceiveKind::Voice => "收到语音",
            ReceiveKind::Text => "收到文本",
            ReceiveKind::Image => "收到图片",
            ReceiveKind::File => "收到文件",
        }
    }

    /// 日志用的英文短名。
    pub fn key(self) -> &'static str {
        match self {
            ReceiveKind::Voice => "voice",
            ReceiveKind::Text => "text",
            ReceiveKind::Image => "image",
            ReceiveKind::File => "file",
        }
    }
}

/// 手机成功投递一条内容时产生的事件（由 Runtime 回调给托盘/界面线程）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReceiveEvent {
    pub kind: ReceiveKind,
    pub detail: String,
}

impl ReceiveEvent {
    pub fn voice(text: &str) -> Self {
        Self {
            kind: ReceiveKind::Voice,
            detail: summarize(text, PREVIEW_MAX_CHARS),
        }
    }

    pub fn text(text: &str) -> Self {
        Self {
            kind: ReceiveKind::Text,
            detail: summarize(text, PREVIEW_MAX_CHARS),
        }
    }

    /// `kind` 为 `image` / `pdf`；`name` 为收件箱内的展示文件名。
    pub fn media(kind: &str, name: &str) -> Self {
        let k = if kind == "pdf" {
            ReceiveKind::File
        } else {
            ReceiveKind::Image
        };
        Self {
            kind: k,
            detail: summarize(name, PREVIEW_MAX_CHARS),
        }
    }

    /// 应用内 toast 文案（如 `收到文本：今天下午三点开会`）。
    pub fn toast_text(&self) -> String {
        format!("{}：{}", self.kind.title(), self.detail)
    }
}

/// 单行化（空白折叠为单个空格）并按字符截断，超出时追加 `…`。
pub fn summarize(text: &str, max_chars: usize) -> String {
    let collapsed = text.split_whitespace().collect::<Vec<_>>().join(" ");
    let mut out: String = collapsed.chars().take(max_chars).collect();
    if collapsed.chars().count() > max_chars {
        out.push('…');
    }
    out
}

/// 按窗口标题查找顶层窗口；找不到返回 0。
pub fn find_window(title: &str) -> isize {
    let wide: Vec<u16> = title.encode_utf16().chain(std::iter::once(0)).collect();
    let hwnd = unsafe { FindWindowW(std::ptr::null(), wide.as_ptr()) };
    if hwnd.is_null() {
        return 0;
    }
    hwnd as isize
}

/// 窗口当前是否可见（隐藏到托盘时为 false）。
pub fn window_shown(hwnd: isize) -> bool {
    hwnd != 0 && unsafe { IsWindowVisible(hwnd as HWND) != 0 }
}

/// 窗口当前是否位于前台。
pub fn window_is_foreground(hwnd: isize) -> bool {
    hwnd != 0 && unsafe { GetForegroundWindow() == hwnd as HWND }
}

/// 探测托盘图标的 uID（`Shell_NotifyIconGetRect` 能定位到即匹配）。
pub fn probe_tray_icon_id(hwnd: isize) -> Option<u32> {
    if hwnd == 0 {
        return None;
    }
    for uid in 1..=32u32 {
        let id = NOTIFYICONIDENTIFIER {
            cbSize: std::mem::size_of::<NOTIFYICONIDENTIFIER>() as u32,
            hWnd: hwnd as HWND,
            uID: uid,
            guidItem: unsafe { std::mem::zeroed() },
        };
        let mut rect: RECT = unsafe { std::mem::zeroed() };
        let hr = unsafe { Shell_NotifyIconGetRect(&id, &mut rect) };
        if hr == S_OK {
            return Some(uid);
        }
    }
    None
}

fn fill_wide(dst: &mut [u16], s: &str) {
    if dst.is_empty() {
        return;
    }
    let mut n = 0usize;
    for u in s.encode_utf16() {
        if n + 1 >= dst.len() {
            break;
        }
        dst[n] = u;
        n += 1;
    }
    dst[n] = 0;
}

/// 在现有托盘图标上显示气泡通知（无声，由 `play_notify_sound` 单独控制提示音）。
/// 返回 `Shell_NotifyIconW` 是否成功。
pub fn show_balloon(hwnd: isize, uid: u32, title: &str, body: &str) -> bool {
    if hwnd == 0 {
        return false;
    }
    let mut nid: NOTIFYICONDATAW = unsafe { std::mem::zeroed() };
    nid.cbSize = std::mem::size_of::<NOTIFYICONDATAW>() as u32;
    nid.hWnd = hwnd as HWND;
    nid.uID = uid;
    nid.uFlags = NIF_INFO;
    nid.dwInfoFlags = NIIF_INFO | NIIF_NOSOUND | NIIF_RESPECT_QUIET_TIME;
    fill_wide(&mut nid.szInfoTitle, title);
    fill_wide(&mut nid.szInfo, body);
    unsafe { Shell_NotifyIconW(NIM_MODIFY, &nid) != 0 }
}

/// 播放系统通知提示音（异步）；成功返回 true。
pub fn play_notify_sound() -> bool {
    let sysroot = std::env::var("SystemRoot").unwrap_or_else(|_| "C:\\Windows".to_string());
    let path = std::path::Path::new(&sysroot)
        .join("Media")
        .join("Windows Notify System Generic.wav");
    if path.is_file() {
        let wide: Vec<u16> = path
            .as_os_str()
            .encode_wide()
            .chain(std::iter::once(0))
            .collect();
        let ok = unsafe {
            PlaySoundW(
                wide.as_ptr(),
                std::ptr::null_mut(),
                SND_FILENAME | SND_ASYNC | SND_NODEFAULT,
            )
        };
        if ok != 0 {
            return true;
        }
    }
    unsafe { MessageBeep(MB_ICONASTERISK) != 0 }
}

/// 闪烁任务栏按钮/标题栏 3 次（窗口未在前台时由调用方触发）；成功返回 true。
pub fn flash_taskbar(hwnd: isize) -> bool {
    if hwnd == 0 {
        return false;
    }
    let fwi = FLASHWINFO {
        cbSize: std::mem::size_of::<FLASHWINFO>() as u32,
        hwnd: hwnd as HWND,
        dwFlags: FLASHW_ALL,
        uCount: 3,
        dwTimeout: 0,
    };
    unsafe { FlashWindowEx(&fwi) != 0 }
}

// ---------------------------------------------------------------- 桌面通知浮层

const NOTICE_CLASS: &str = "ShunyuNoticeWnd";
const NOTICE_DURATION: Duration = Duration::from_millis(5000);

static NOTICE_TEXT: Mutex<Option<(String, String)>> = Mutex::new(None);
static NOTICE_CLICKED: AtomicBool = AtomicBool::new(false);

fn rgb(r: u8, g: u8, b: u8) -> COLORREF {
    (r as u32) | ((g as u32) << 8) | ((b as u32) << 16)
}

fn dpi_scale() -> f32 {
    unsafe {
        let dc = GetDC(std::ptr::null_mut());
        if dc.is_null() {
            return 1.0;
        }
        let dpi = GetDeviceCaps(dc, LOGPIXELSX as i32);
        ReleaseDC(std::ptr::null_mut(), dc);
        if dpi > 0 {
            dpi as f32 / 96.0
        } else {
            1.0
        }
    }
}

unsafe fn draw_notice_line(
    hdc: HDC,
    text: &str,
    rect: &mut RECT,
    font: HFONT,
    color: COLORREF,
    flags: u32,
) {
    let old = SelectObject(hdc, font as HGDIOBJ);
    SetTextColor(hdc, color);
    let wide: Vec<u16> = text.encode_utf16().collect();
    DrawTextW(hdc, wide.as_ptr(), wide.len() as i32, rect, flags);
    SelectObject(hdc, old);
}

unsafe fn make_font(px: f32, scale: f32, weight: u32, face: &[u16]) -> HFONT {
    CreateFontW(
        -(px * scale).round() as i32,
        0,
        0,
        0,
        weight as i32,
        0,
        0,
        0,
        DEFAULT_CHARSET as u32,
        OUT_DEFAULT_PRECIS as u32,
        CLIP_DEFAULT_PRECIS as u32,
        CLEARTYPE_QUALITY as u32,
        (DEFAULT_PITCH | FF_DONTCARE) as u32,
        face.as_ptr(),
    )
}

unsafe fn paint_notice(hdc: HDC, hwnd: HWND) {
    let mut rc: RECT = std::mem::zeroed();
    GetClientRect(hwnd, &mut rc);
    let scale = dpi_scale();
    let (title, body) = NOTICE_TEXT
        .lock()
        .ok()
        .and_then(|g| g.clone())
        .unwrap_or_default();
    // 背景 + 左侧琥珀色条 + 细边框
    let bg = CreateSolidBrush(rgb(21, 30, 26));
    FillRect(hdc, &rc, bg);
    DeleteObject(bg as HGDIOBJ);
    let mut bar = RECT {
        left: 0,
        top: 0,
        right: (5.0 * scale).round() as i32,
        bottom: rc.bottom,
    };
    let accent = CreateSolidBrush(rgb(255, 155, 61));
    FillRect(hdc, &bar, accent);
    DeleteObject(accent as HGDIOBJ);
    let border = CreateSolidBrush(rgb(58, 74, 64));
    FrameRect(hdc, &rc, border);
    DeleteObject(border as HGDIOBJ);
    SetBkMode(hdc, TRANSPARENT as i32);

    let face: Vec<u16> = "Microsoft YaHei UI"
        .encode_utf16()
        .chain(std::iter::once(0))
        .collect();
    let pad = (24.0 * scale).round() as i32;
    let top = |v: f32| (v * scale).round() as i32;

    let title_font = make_font(19.0, scale, FW_SEMIBOLD, &face);
    let mut title_rc = RECT {
        left: pad,
        top: top(12.0),
        right: rc.right - top(78.0),
        bottom: top(48.0),
    };
    draw_notice_line(
        hdc,
        &title,
        &mut title_rc,
        title_font,
        rgb(240, 232, 212),
        DT_LEFT | DT_SINGLELINE | DT_VCENTER | DT_NOPREFIX | DT_END_ELLIPSIS,
    );
    DeleteObject(title_font as HGDIOBJ);

    let body_font = make_font(15.0, scale, FW_NORMAL, &face);
    let mut body_rc = RECT {
        left: pad,
        top: top(49.0),
        right: rc.right - top(18.0),
        bottom: top(86.0),
    };
    draw_notice_line(
        hdc,
        &body,
        &mut body_rc,
        body_font,
        rgb(217, 205, 180),
        DT_LEFT | DT_SINGLELINE | DT_VCENTER | DT_NOPREFIX | DT_END_ELLIPSIS,
    );
    DeleteObject(body_font as HGDIOBJ);

    let brand_font = make_font(11.5, scale, FW_SEMIBOLD, &face);
    let mut brand_rc = RECT {
        left: rc.right - top(88.0),
        top: top(12.0),
        right: rc.right - top(18.0),
        bottom: top(36.0),
    };
    draw_notice_line(
        hdc,
        "瞬语",
        &mut brand_rc,
        brand_font,
        rgb(198, 154, 93),
        DT_RIGHT | DT_SINGLELINE | DT_VCENTER | DT_NOPREFIX,
    );
    DeleteObject(brand_font as HGDIOBJ);
}

unsafe extern "system" fn notice_wndproc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_ERASEBKGND => 1,
        WM_PAINT => {
            let mut ps: PAINTSTRUCT = std::mem::zeroed();
            let hdc = BeginPaint(hwnd, &mut ps);
            if !hdc.is_null() {
                paint_notice(hdc, hwnd);
                EndPaint(hwnd, &ps);
            }
            0
        }
        WM_LBUTTONUP => {
            NOTICE_CLICKED.store(true, Ordering::SeqCst);
            0
        }
        // 点击不激活自身（不抢当前应用焦点），仍接收鼠标消息
        WM_MOUSEACTIVATE => MA_NOACTIVATE as LRESULT,
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

/// 右下角置顶桌面通知浮层（独立小窗，不抢焦点、不占任务栏）。
/// 在托盘线程创建与销毁；每轮循环调用 `tick`（处理点击/到期隐藏）。
pub struct NoticeWindow {
    hwnd: HWND,
    deadline: Option<Instant>,
    width: i32,
    height: i32,
    margin: i32,
}

impl NoticeWindow {
    pub fn new() -> Option<Self> {
        unsafe {
            let hinst = GetModuleHandleW(std::ptr::null());
            if hinst.is_null() {
                return None;
            }
            let class_w: Vec<u16> = NOTICE_CLASS
                .encode_utf16()
                .chain(std::iter::once(0))
                .collect();
            let wc = WNDCLASSW {
                style: CS_HREDRAW | CS_VREDRAW,
                lpfnWndProc: Some(notice_wndproc),
                cbClsExtra: 0,
                cbWndExtra: 0,
                hInstance: hinst,
                hIcon: std::ptr::null_mut(),
                hCursor: LoadCursorW(std::ptr::null_mut(), IDC_HAND),
                hbrBackground: std::ptr::null_mut(),
                lpszMenuName: std::ptr::null(),
                lpszClassName: class_w.as_ptr(),
            };
            // 重复注册会返回 0，可忽略（同一进程仅创建一个）
            RegisterClassW(&wc);
            let title_w: Vec<u16> = "瞬语".encode_utf16().chain(std::iter::once(0)).collect();
            let scale = dpi_scale();
            let width = (430.0 * scale).round() as i32;
            let height = (104.0 * scale).round() as i32;
            let hwnd = CreateWindowExW(
                WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
                class_w.as_ptr(),
                title_w.as_ptr(),
                WS_POPUP,
                0,
                0,
                width,
                height,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                hinst,
                std::ptr::null_mut(),
            );
            if hwnd.is_null() {
                return None;
            }
            Some(Self {
                hwnd,
                deadline: None,
                width,
                height,
                margin: (18.0 * scale).round() as i32,
            })
        }
    }

    /// 显示通知（显示期间新通知会更新文本并重新计时）。
    pub fn show(&mut self, title: &str, body: &str) {
        if self.hwnd.is_null() {
            return;
        }
        if let Ok(mut g) = NOTICE_TEXT.lock() {
            *g = Some((title.to_string(), body.to_string()));
        }
        NOTICE_CLICKED.store(false, Ordering::SeqCst);
        self.deadline = Some(Instant::now() + NOTICE_DURATION);
        unsafe {
            let mut work: RECT = std::mem::zeroed();
            let got =
                SystemParametersInfoW(SPI_GETWORKAREA, 0, &mut work as *mut RECT as *mut c_void, 0);
            let (x, y) = if got != 0 && work.right > work.left && work.bottom > work.top {
                (
                    work.right - self.width - self.margin,
                    work.bottom - self.height - self.margin,
                )
            } else {
                (self.margin, self.margin)
            };
            SetWindowPos(
                self.hwnd,
                HWND_TOPMOST,
                x,
                y,
                self.width,
                self.height,
                SWP_NOACTIVATE | SWP_SHOWWINDOW,
            );
            InvalidateRect(self.hwnd, std::ptr::null(), 1);
            UpdateWindow(self.hwnd);
        }
    }

    pub fn hide(&mut self) {
        if self.hwnd.is_null() {
            return;
        }
        self.deadline = None;
        NOTICE_CLICKED.store(false, Ordering::SeqCst);
        unsafe {
            ShowWindow(self.hwnd, SW_HIDE);
        }
    }

    /// 托盘线程每轮调用：到期则隐藏；返回 true 表示用户点击了通知（调用方打开主窗口）。
    pub fn tick(&mut self) -> bool {
        if self.hwnd.is_null() {
            return false;
        }
        let clicked = NOTICE_CLICKED.swap(false, Ordering::SeqCst);
        let expired = self.deadline.map(|d| Instant::now() >= d).unwrap_or(false);
        if clicked || expired {
            self.hide();
        }
        clicked
    }
}

impl Drop for NoticeWindow {
    fn drop(&mut self) {
        if !self.hwnd.is_null() {
            unsafe {
                DestroyWindow(self.hwnd);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn summarize_collapses_whitespace_and_truncates() {
        assert_eq!(summarize("  你好\n世界\t啦  ", 36), "你好 世界 啦");
        let long: String = "一二三四五六七八九十".repeat(5);
        let s = summarize(&long, 36);
        assert_eq!(s.chars().count(), 37);
        assert!(s.ends_with('…'));
        assert_eq!(summarize("短文本", 36), "短文本");
    }

    #[test]
    fn receive_event_titles_and_toast() {
        let ev = ReceiveEvent::text("今天下午三点开会");
        assert_eq!(ev.kind, ReceiveKind::Text);
        assert_eq!(ev.kind.title(), "收到文本");
        assert_eq!(ev.toast_text(), "收到文本：今天下午三点开会");
        assert_eq!(ReceiveEvent::voice("你好").toast_text(), "收到语音：你好");
        let img = ReceiveEvent::media("image", "截图 2026.png");
        assert_eq!(img.kind, ReceiveKind::Image);
        assert_eq!(img.toast_text(), "收到图片：截图 2026.png");
        let pdf = ReceiveEvent::media("pdf", "scan.pdf");
        assert_eq!(pdf.kind, ReceiveKind::File);
        assert_eq!(pdf.toast_text(), "收到文件：scan.pdf");
    }
}
