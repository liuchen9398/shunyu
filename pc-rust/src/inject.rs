//! Windows 文本注入：剪贴板 + Ctrl+V 为主，SendInput Unicode 逐字兜底；
//! 智能剪贴板恢复 + 粘贴失败诊断（管理员目标窗口/前台进程/剪贴板兜底）。

use serde_json::{json, Value};
use std::ffi::c_void;
use std::time::Duration;
use windows_sys::Win32::Foundation::{CloseHandle, GlobalFree, HANDLE};
use windows_sys::Win32::System::DataExchange::{
    CloseClipboard, EmptyClipboard, GetClipboardData, OpenClipboard, SetClipboardData,
};
use windows_sys::Win32::System::Memory::{GlobalAlloc, GlobalLock, GlobalUnlock, GMEM_MOVEABLE};
use windows_sys::Win32::System::Threading::{
    OpenProcess, OpenProcessToken, QueryFullProcessImageNameW, PROCESS_QUERY_LIMITED_INFORMATION,
};
use windows_sys::Win32::Security::{GetTokenInformation, TokenElevation, TOKEN_ELEVATION, TOKEN_QUERY};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    SendInput, INPUT, INPUT_KEYBOARD, KEYBDINPUT, KEYEVENTF_KEYUP, KEYEVENTF_UNICODE, VK_CONTROL, VK_V,
};
use windows_sys::Win32::UI::Shell::IsUserAnAdmin;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    GetClassNameW, GetForegroundWindow, GetGUIThreadInfo, GetWindowTextW, GetWindowThreadProcessId,
    SendMessageTimeoutW, GUITHREADINFO, SMTO_ABORTIFHUNG, SMTO_BLOCK,
};

const CF_UNICODETEXT: u32 = 13;
/// `EM_GETPASSWORDCHAR`（Win32 编辑控件：返回非 0 表示密码输入框）。
const EM_GETPASSWORDCHAR: u32 = 0x00D2;

/// 敏感程序（密码管理器、Windows 登录/凭据界面）：不自动粘贴，文本只进入记录/待发送。
const SENSITIVE_PROCESSES: &[&str] = &[
    "keepass.exe",
    "keepassxc.exe",
    "1password.exe",
    "bitwarden.exe",
    "lastpass.exe",
    "dashlane.exe",
    "keeper.exe",
    "enpass.exe",
    "roboform.exe",
    "logonui.exe",
    "lockapp.exe",
    "consent.exe",
    "credentialuibroker.exe",
];

pub fn is_sensitive_process(name: &str) -> bool {
    let n = name.trim().to_ascii_lowercase();
    !n.is_empty() && SENSITIVE_PROCESSES.iter().any(|p| *p == n)
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Protection {
    /// `password_field` / `sensitive_process` / `elevated_target` / `secure_desktop`。
    pub code: &'static str,
    pub detail: String,
}

fn protection_detail(code: &str, fg: &ForegroundInfo) -> String {
    match code {
        "password_field" => "目标窗口是密码输入框，已跳过自动粘贴".to_string(),
        "sensitive_process" => {
            let name = if !fg.process.is_empty() { fg.process.as_str() } else { "敏感程序" };
            format!("目标窗口属于敏感程序（{name}），已跳过自动粘贴")
        }
        "elevated_target" => {
            let name = if !fg.process.is_empty() {
                fg.process.as_str()
            } else if !fg.title.is_empty() {
                fg.title.as_str()
            } else {
                "管理员程序"
            };
            format!("目标窗口（{name}）以管理员身份运行，已跳过自动粘贴")
        }
        _ => "当前没有可粘贴的焦点窗口，已跳过自动粘贴".to_string(),
    }
}

fn protection_kind(
    foreground_present: bool,
    process: &str,
    elevated: Option<bool>,
    self_elevated: bool,
    password: bool,
) -> Option<&'static str> {
    if !foreground_present {
        return Some("secure_desktop");
    }
    if is_sensitive_process(process) {
        return Some("sensitive_process");
    }
    if elevated == Some(true) && !self_elevated {
        return Some("elevated_target");
    }
    if password {
        return Some("password_field");
    }
    None
}

fn window_class(hwnd: *mut c_void) -> String {
    let mut buf = [0u16; 128];
    let n = unsafe { GetClassNameW(hwnd, buf.as_mut_ptr(), buf.len() as i32) };
    if n <= 0 {
        String::new()
    } else {
        String::from_utf16_lossy(&buf[..n as usize])
    }
}

/// 焦点控件检查：无焦点（桌面等）→ `secure_desktop`；标准密码输入框 → `password_field`。
fn focus_protection(hwnd: *mut c_void) -> Option<&'static str> {
    let mut pid: u32 = 0;
    let tid = unsafe { GetWindowThreadProcessId(hwnd, &mut pid) };
    if tid == 0 {
        return None;
    }
    let mut gti: GUITHREADINFO = unsafe { std::mem::zeroed() };
    gti.cbSize = std::mem::size_of::<GUITHREADINFO>() as u32;
    let ok = unsafe { GetGUIThreadInfo(tid, &mut gti) };
    if ok == 0 {
        return None;
    }
    if gti.hwndFocus.is_null() {
        return Some("secure_desktop");
    }
    let mut result: usize = 0;
    let r = unsafe {
        SendMessageTimeoutW(
            gti.hwndFocus,
            EM_GETPASSWORDCHAR,
            0,
            0,
            SMTO_ABORTIFHUNG | SMTO_BLOCK,
            120,
            &mut result,
        )
    };
    if r != 0 && result != 0 {
        Some("password_field")
    } else {
        None
    }
}

thread_local! {
    static UIA_COM_INIT: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// 用 UI Automation 检查焦点控件是否为密码框（浏览器 / Electron / WPF 等自绘或托管密码框）。
fn uia_focused_is_password() -> Option<bool> {
    use windows::core::IUnknown;
    use windows::Win32::System::Com::{
        CoCreateInstance, CoInitializeEx, CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED,
    };
    use windows::Win32::UI::Accessibility::{CUIAutomation, IUIAutomation};
    UIA_COM_INIT.with(|c| {
        if !c.get() {
            unsafe {
                let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
            }
            c.set(true);
        }
    });
    unsafe {
        let automation: IUIAutomation =
            CoCreateInstance(&CUIAutomation, None::<&IUnknown>, CLSCTX_INPROC_SERVER).ok()?;
        let element = automation.GetFocusedElement().ok()?;
        let is_pwd = element.CurrentIsPassword().ok()?;
        Some(is_pwd.as_bool())
    }
}

/// 粘贴保护：密码框 / 敏感程序 / 管理员窗口 / 安全桌面（无焦点）不自动粘贴。
fn detect_protection() -> Option<Protection> {
    let hwnd = unsafe { GetForegroundWindow() };
    let fg = get_foreground_info();
    if hwnd.is_null() {
        return Some(Protection {
            code: "secure_desktop",
            detail: protection_detail("secure_desktop", &fg),
        });
    }
    let elevated = if fg.pid != 0 { is_process_elevated(fg.pid) } else { None };
    let mut kind = protection_kind(true, &fg.process, elevated, is_self_elevated(), false);
    if kind.is_none() {
        let cls = window_class(hwnd);
        if matches!(cls.as_str(), "Progman" | "WorkerW" | "Shell_TrayWnd") {
            kind = Some("secure_desktop");
        } else {
            kind = focus_protection(hwnd);
        }
    }
    if kind.is_none() && uia_focused_is_password() == Some(true) {
        kind = Some("password_field");
    }
    kind.map(|code| Protection { code, detail: protection_detail(code, &fg) })
}

#[derive(Clone, Debug, Default)]
pub struct ForegroundInfo {
    pub title: String,
    pub process: String,
    pub pid: u32,
}

pub fn get_foreground_title() -> String {
    unsafe {
        let hwnd = GetForegroundWindow();
        if hwnd.is_null() {
            return String::new();
        }
        let mut buf = [0u16; 512];
        let n = GetWindowTextW(hwnd, buf.as_mut_ptr(), buf.len() as i32);
        if n <= 0 {
            return String::new();
        }
        String::from_utf16_lossy(&buf[..n as usize])
    }
}

fn process_name(pid: u32) -> String {
    if pid == 0 {
        return String::new();
    }
    unsafe {
        let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if h.is_null() {
            return String::new();
        }
        let mut buf = [0u16; 512];
        let mut size = buf.len() as u32;
        let ok = QueryFullProcessImageNameW(h, 0, buf.as_mut_ptr(), &mut size);
        CloseHandle(h);
        if ok == 0 || size == 0 {
            return String::new();
        }
        let full = String::from_utf16_lossy(&buf[..size as usize]);
        std::path::Path::new(&full)
            .file_name()
            .map(|s| s.to_string_lossy().to_string())
            .unwrap_or(full)
    }
}

pub fn get_foreground_info() -> ForegroundInfo {
    unsafe {
        let hwnd = GetForegroundWindow();
        if hwnd.is_null() {
            return ForegroundInfo::default();
        }
        let mut buf = [0u16; 512];
        let n = GetWindowTextW(hwnd, buf.as_mut_ptr(), buf.len() as i32);
        let title = if n > 0 {
            String::from_utf16_lossy(&buf[..n as usize]).chars().take(160).collect()
        } else {
            String::new()
        };
        let mut pid: u32 = 0;
        GetWindowThreadProcessId(hwnd, &mut pid);
        ForegroundInfo { title, process: process_name(pid), pid }
    }
}

pub fn is_self_elevated() -> bool {
    unsafe { IsUserAnAdmin() != 0 }
}

pub fn is_process_elevated(pid: u32) -> Option<bool> {
    if pid == 0 {
        return None;
    }
    unsafe {
        let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if handle.is_null() {
            return None;
        }
        let mut token: HANDLE = std::ptr::null_mut();
        if OpenProcessToken(handle, TOKEN_QUERY, &mut token) == 0 {
            CloseHandle(handle);
            return None;
        }
        let mut elevation: TOKEN_ELEVATION = std::mem::zeroed();
        let mut ret_len: u32 = 0;
        let ok = GetTokenInformation(
            token,
            TokenElevation,
            &mut elevation as *mut _ as *mut c_void,
            std::mem::size_of::<TOKEN_ELEVATION>() as u32,
            &mut ret_len,
        );
        CloseHandle(token);
        CloseHandle(handle);
        if ok == 0 {
            return None;
        }
        Some(elevation.TokenIsElevated != 0)
    }
}

pub fn get_clipboard_text() -> Option<String> {
    for _ in 0..8 {
        unsafe {
            if OpenClipboard(std::ptr::null_mut()) != 0 {
                let res = (|| -> Option<String> {
                    let handle = GetClipboardData(CF_UNICODETEXT);
                    if handle.is_null() {
                        return None;
                    }
                    let ptr = GlobalLock(handle);
                    if ptr.is_null() {
                        return None;
                    }
                    let mut len = 0usize;
                    let units = ptr as *const u16;
                    // 最多读取 2M 个 UTF-16 单元，避免异常句柄导致越界
                    while len < 2_000_000 && *units.add(len) != 0 {
                        len += 1;
                    }
                    let slice = std::slice::from_raw_parts(units, len);
                    let text = String::from_utf16_lossy(slice);
                    GlobalUnlock(handle);
                    Some(text)
                })();
                CloseClipboard();
                return res;
            }
        }
        std::thread::sleep(Duration::from_millis(25));
    }
    None
}

pub fn set_clipboard_text(text: &str) -> bool {
    let data: Vec<u16> = text.encode_utf16().chain(std::iter::once(0)).collect();
    let bytes = data.len() * 2;
    for _ in 0..8 {
        unsafe {
            if OpenClipboard(std::ptr::null_mut()) != 0 {
                let ok = (|| -> bool {
                    EmptyClipboard();
                    let hmem = GlobalAlloc(GMEM_MOVEABLE, bytes);
                    if hmem.is_null() {
                        return false;
                    }
                    let ptr = GlobalLock(hmem);
                    if ptr.is_null() {
                        GlobalFree(hmem);
                        return false;
                    }
                    std::ptr::copy_nonoverlapping(data.as_ptr() as *const u8, ptr as *mut u8, bytes);
                    GlobalUnlock(hmem);
                    if SetClipboardData(CF_UNICODETEXT, hmem).is_null() {
                        GlobalFree(hmem);
                        return false;
                    }
                    true
                })();
                CloseClipboard();
                return ok;
            }
        }
        std::thread::sleep(Duration::from_millis(25));
    }
    false
}

/// 把 PNG 图片写入剪贴板（CF_DIB，32 位 BI_RGB）。不恢复旧剪贴板，留给用户直接 Ctrl+V。
pub fn set_clipboard_image_png(png: &[u8]) -> bool {
    let Ok(img) = image::load_from_memory_with_format(png, image::ImageFormat::Png) else {
        return false;
    };
    let rgba = img.to_rgba8();
    let (w, h) = rgba.dimensions();
    if w == 0 || h == 0 || w > 20_000 || h > 20_000 {
        return false;
    }
    let header_size = 40usize;
    let pixel_bytes = (w as usize) * (h as usize) * 4;
    let mut buf = vec![0u8; header_size + pixel_bytes];
    buf[0..4].copy_from_slice(&(40u32).to_le_bytes());
    buf[4..8].copy_from_slice(&(w as i32).to_le_bytes());
    buf[8..12].copy_from_slice(&(h as i32).to_le_bytes());
    buf[12..14].copy_from_slice(&(1u16).to_le_bytes());
    buf[14..16].copy_from_slice(&(32u16).to_le_bytes());
    buf[16..20].copy_from_slice(&(0u32).to_le_bytes());
    buf[20..24].copy_from_slice(&(pixel_bytes as u32).to_le_bytes());
    let raw = rgba.as_raw();
    let row_bytes = (w as usize) * 4;
    for y in 0..h as usize {
        let src_row = (h as usize - 1 - y) * row_bytes;
        let dst_row = header_size + y * row_bytes;
        for x in 0..w as usize {
            let s = src_row + x * 4;
            let d = dst_row + x * 4;
            buf[d] = raw[s + 2];
            buf[d + 1] = raw[s + 1];
            buf[d + 2] = raw[s];
            buf[d + 3] = raw[s + 3];
        }
    }
    const CF_DIB: u32 = 8;
    for _ in 0..8 {
        unsafe {
            if OpenClipboard(std::ptr::null_mut()) != 0 {
                let ok = (|| -> bool {
                    EmptyClipboard();
                    let hmem = GlobalAlloc(GMEM_MOVEABLE, buf.len());
                    if hmem.is_null() {
                        return false;
                    }
                    let ptr = GlobalLock(hmem);
                    if ptr.is_null() {
                        GlobalFree(hmem);
                        return false;
                    }
                    std::ptr::copy_nonoverlapping(buf.as_ptr(), ptr as *mut u8, buf.len());
                    GlobalUnlock(hmem);
                    if SetClipboardData(CF_DIB, hmem).is_null() {
                        GlobalFree(hmem);
                        return false;
                    }
                    true
                })();
                CloseClipboard();
                if ok {
                    return true;
                }
            }
        }
        std::thread::sleep(Duration::from_millis(25));
    }
    false
}

fn key_event(vk: u16, scan: u16, flags: u32) -> INPUT {
    let mut inp: INPUT = unsafe { std::mem::zeroed() };
    inp.r#type = INPUT_KEYBOARD;
    inp.Anonymous.ki = KEYBDINPUT {
        wVk: vk,
        wScan: scan,
        dwFlags: flags,
        time: 0,
        dwExtraInfo: 0,
    };
    inp
}

fn send_inputs(inputs: &[INPUT]) -> u32 {
    if inputs.is_empty() {
        return 0;
    }
    unsafe { SendInput(inputs.len() as u32, inputs.as_ptr(), std::mem::size_of::<INPUT>() as i32) }
}

pub fn send_ctrl_v() -> bool {
    let events = [
        key_event(VK_CONTROL, 0, 0),
        key_event(VK_V, 0, 0),
        key_event(VK_V, 0, KEYEVENTF_KEYUP),
        key_event(VK_CONTROL, 0, KEYEVENTF_KEYUP),
    ];
    send_inputs(&events) == events.len() as u32
}

/// SendInput Unicode 逐字注入（中文/英文/符号均可，不受输入法状态影响）。
pub fn send_unicode_text(text: &str, per_char_delay: Duration) -> bool {
    if text.is_empty() {
        return true;
    }
    let units: Vec<u16> = text.encode_utf16().collect();
    let mut i = 0usize;
    let mut ok = true;
    while i < units.len() {
        let chunk = 32.min(units.len() - i);
        let mut events: Vec<INPUT> = Vec::with_capacity(chunk * 2);
        for &unit in &units[i..i + chunk] {
            events.push(key_event(0, unit, KEYEVENTF_UNICODE));
            events.push(key_event(0, unit, KEYEVENTF_UNICODE | KEYEVENTF_KEYUP));
        }
        if send_inputs(&events) != events.len() as u32 {
            ok = false;
            break;
        }
        i += chunk;
        std::thread::sleep(per_char_delay);
    }
    ok
}

pub fn inject_text(
    text: &str,
    method: &str,
    restore_clipboard: bool,
    restore_delay_ms: u32,
    smart_restore: bool,
) -> Value {
    if text.is_empty() {
        return json!({
            "ok": false, "method": method, "error": "empty_text",
            "detail": "没有可粘贴的文本", "message": "没有可粘贴的文本"
        });
    }
    if let Some(p) = detect_protection() {
        let fg = get_foreground_info();
        let detail = p.detail;
        return json!({
            "ok": false,
            "method": "protected",
            "error": "protected",
            "protection": p.code,
            "detail": detail.clone(),
            "message": detail,
            "foreground": {"title": fg.title, "process": fg.process, "pid": fg.pid},
            "clipboard_fallback": false
        });
    }
    let mut notes: Vec<String> = Vec::new();
    let mut old: Option<String> = None;
    let mut wrote_clipboard = false;

    if method == "clipboard" {
        old = get_clipboard_text();
        wrote_clipboard = set_clipboard_text(text);
        if !wrote_clipboard {
            notes.push("无法写入剪贴板（可能被其他程序占用）".to_string());
        } else {
            std::thread::sleep(Duration::from_millis(60));
            if !send_ctrl_v() {
                notes.push("发送 Ctrl+V 失败".to_string());
            } else {
                std::thread::sleep(Duration::from_millis(restore_delay_ms.max(50) as u64));
                let mut restored = false;
                let mut skipped = false;
                if restore_clipboard {
                    if let Some(old_text) = old.clone() {
                        if smart_restore {
                            let current = get_clipboard_text();
                            if current.as_deref() == Some(text) {
                                restored = set_clipboard_text(&old_text);
                            } else {
                                skipped = true;
                            }
                        } else {
                            restored = set_clipboard_text(&old_text);
                        }
                    } else {
                        skipped = true;
                    }
                }
                return json!({
                    "ok": true, "method": "clipboard",
                    "restored_clipboard": restored,
                    "clipboard_restore_skipped": skipped
                });
            }
        }
    }

    // direct fallback 或 method="direct"
    if send_unicode_text(text, Duration::from_millis(2)) {
        if wrote_clipboard && restore_clipboard {
            if let Some(old_text) = old {
                set_clipboard_text(&old_text);
            }
        }
        let mut res = json!({"ok": true, "method": "direct"});
        if !notes.is_empty() {
            res["fallback_reason"] = json!(notes.join("；"));
        }
        return res;
    }

    let fg = get_foreground_info();
    let elevated_target = if fg.pid != 0 { is_process_elevated(fg.pid) } else { None };
    let (error, mut detail) = if elevated_target == Some(true) && !is_self_elevated() {
        let name = if !fg.process.is_empty() {
            fg.process.clone()
        } else if !fg.title.is_empty() {
            fg.title.clone()
        } else {
            "管理员程序".to_string()
        };
        (
            "elevated_target",
            format!(
                "目标窗口（{name}）以管理员身份运行，普通权限的瞬语无法向它粘贴。请以管理员身份运行瞬语，或改用普通窗口。"
            ),
        )
    } else {
        (
            "sendinput_failed",
            "粘贴失败：无法发送按键（目标窗口可能未聚焦、被系统拦截，或剪贴板被占用）。".to_string(),
        )
    };
    let kept = set_clipboard_text(text);
    if kept {
        detail.push_str("文本已保留在电脑剪贴板，可手动 Ctrl+V。");
    }
    let mut res = json!({
        "ok": false, "method": "direct", "error": error, "detail": detail, "message": detail,
        "foreground": {"title": fg.title, "process": fg.process, "pid": fg.pid},
        "clipboard_fallback": kept
    });
    if let Some(e) = elevated_target {
        res["foreground_elevated"] = json!(e);
    }
    if !notes.is_empty() {
        res["fallback_reason"] = json!(notes.join("；"));
    }
    res
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sensitive_process_and_protection_priority() {
        assert!(is_sensitive_process("KeePassXC.exe"));
        assert!(is_sensitive_process(" 1password.exe "));
        assert!(is_sensitive_process("LogonUI.exe"));
        assert!(!is_sensitive_process("notepad.exe"));
        assert!(!is_sensitive_process(""));

        assert_eq!(protection_kind(false, "notepad.exe", None, false, false), Some("secure_desktop"));
        assert_eq!(protection_kind(true, "KeePass.exe", Some(true), false, false), Some("sensitive_process"));
        assert_eq!(protection_kind(true, "app.exe", Some(true), false, false), Some("elevated_target"));
        // 瞬语自身已提权时不再按管理员窗口拦截
        assert_eq!(protection_kind(true, "app.exe", Some(true), true, false), None);
        assert_eq!(protection_kind(true, "app.exe", Some(false), false, true), Some("password_field"));
        assert_eq!(protection_kind(true, "app.exe", Some(false), false, false), None);

        let fg = ForegroundInfo { title: "t".into(), process: "KeePassXC.exe".into(), pid: 1 };
        assert!(protection_detail("sensitive_process", &fg).contains("KeePassXC.exe"));
        assert!(protection_detail("password_field", &fg).contains("密码"));
        assert!(protection_detail("elevated_target", &fg).contains("管理员"));
        assert!(protection_detail("secure_desktop", &fg).contains("焦点窗口"));
    }
}
