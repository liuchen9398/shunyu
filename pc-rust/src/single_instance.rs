//! 单实例互斥量（与 Python 版共用 `Local\ShunyuTrayMutex`）与唤起已有窗口。

use windows_sys::Win32::Foundation::{CloseHandle, GetLastError, ERROR_ALREADY_EXISTS, HANDLE};
use windows_sys::Win32::System::Threading::CreateMutexW;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    FindWindowW, MessageBoxW, SetForegroundWindow, ShowWindow, MB_ICONINFORMATION, MB_OK, MB_SETFOREGROUND,
    SW_SHOW, SW_SHOWNORMAL,
};

pub const MUTEX_NAME: &str = "Local\\ShunyuTrayMutex";
pub const WINDOW_TITLE: &str = "瞬语";

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

pub struct SingleInstance {
    handle: HANDLE,
}

unsafe impl Send for SingleInstance {}

impl Drop for SingleInstance {
    fn drop(&mut self) {
        if !self.handle.is_null() {
            unsafe {
                CloseHandle(self.handle);
            }
        }
    }
}

pub fn acquire_named(name: &str) -> Option<SingleInstance> {
    let wname = wide(name);
    let handle = unsafe { CreateMutexW(std::ptr::null(), 0, wname.as_ptr()) };
    if handle.is_null() {
        return Some(SingleInstance { handle });
    }
    let err = unsafe { GetLastError() };
    if err == ERROR_ALREADY_EXISTS {
        unsafe {
            CloseHandle(handle);
        }
        None
    } else {
        Some(SingleInstance { handle })
    }
}

pub fn acquire() -> Option<SingleInstance> {
    // SHUNYU_INSTANCE_SUFFIX 仅用于开发/测试时允许并行运行另一实例
    let name = match std::env::var("SHUNYU_INSTANCE_SUFFIX") {
        Ok(s) if !s.trim().is_empty() => format!("Local\\ShunyuTrayMutex_{}", s.trim()),
        _ => MUTEX_NAME.to_string(),
    };
    acquire_named(&name)
}

/// 试图唤起已运行的主窗口；找不到窗口时给出提示框。
pub fn focus_existing() {
    let title = wide(WINDOW_TITLE);
    unsafe {
        let hwnd = FindWindowW(std::ptr::null(), title.as_ptr());
        if !hwnd.is_null() {
            ShowWindow(hwnd, SW_SHOWNORMAL);
            ShowWindow(hwnd, SW_SHOW);
            SetForegroundWindow(hwnd);
            return;
        }
        let text = wide("瞬语已在运行（请查看系统托盘）。");
        let caption = wide("瞬语");
        MessageBoxW(
            std::ptr::null_mut(),
            text.as_ptr(),
            caption.as_ptr(),
            MB_OK | MB_ICONINFORMATION | MB_SETFOREGROUND,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mutex_named_is_exclusive() {
        let name = format!("Local\\ShunyuTestMutex_{}", uuid::Uuid::new_v4().simple());
        let first = acquire_named(&name);
        assert!(first.is_some());
        assert!(acquire_named(&name).is_none());
        drop(first);
        let again = acquire_named(&name);
        assert!(again.is_some());
    }
}
