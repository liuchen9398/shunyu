//! 手机内容到达时的系统提醒：托盘气泡通知、提示音、任务栏闪烁，以及事件摘要文案。
//!
//! 说明：
//! - 气泡复用托盘图标（`tray-icon` 0.29 进程内第一个图标的 uID 为 1，运行时用
//!   `Shell_NotifyIconGetRect` 探测确认），通过 `NIM_MODIFY + NIF_INFO` 显示；
//! - 提示音播放系统自带的 `Windows Notify System Generic.wav`（异步、不阻塞），缺失时回退 `MessageBeep`；
//! - 气泡带 `NIIF_NOSOUND`，避免与“提示音”开关重复发声。

use std::os::windows::ffi::OsStrExt;
use windows_sys::Win32::Foundation::{HWND, RECT, S_OK};
use windows_sys::Win32::Media::Audio::{PlaySoundW, SND_ASYNC, SND_FILENAME, SND_NODEFAULT};
use windows_sys::Win32::System::Diagnostics::Debug::MessageBeep;
use windows_sys::Win32::UI::Shell::{
    Shell_NotifyIconGetRect, Shell_NotifyIconW, NIF_INFO, NIIF_INFO, NIIF_NOSOUND,
    NIIF_RESPECT_QUIET_TIME, NIM_MODIFY, NOTIFYICONDATAW, NOTIFYICONIDENTIFIER,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    FindWindowW, FlashWindowEx, GetForegroundWindow, IsWindowVisible, FLASHWINFO, FLASHW_ALL,
    MB_ICONASTERISK,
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
