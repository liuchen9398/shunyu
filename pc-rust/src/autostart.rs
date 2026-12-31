//! 开机自启（HKCU\\...\\Run，当前用户无需管理员）。

use winreg::enums::{HKEY_CURRENT_USER, KEY_SET_VALUE};
use winreg::RegKey;

pub const RUN_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
pub const VALUE_NAME: &str = "Shunyu";

pub fn autostart_command() -> String {
    let exe = std::env::current_exe().unwrap_or_default();
    format!("\"{}\" --minimized", exe.display())
}

pub fn is_enabled() -> bool {
    RegKey::predef(HKEY_CURRENT_USER)
        .open_subkey(RUN_KEY)
        .ok()
        .and_then(|k| k.get_value::<String, _>(VALUE_NAME).ok())
        .map(|v| !v.trim().is_empty())
        .unwrap_or(false)
}

pub fn set_enabled(enabled: bool) -> bool {
    let Ok(key) = RegKey::predef(HKEY_CURRENT_USER).open_subkey_with_flags(RUN_KEY, KEY_SET_VALUE) else {
        return false;
    };
    if enabled {
        let _ = key.set_value(VALUE_NAME, &autostart_command());
    } else {
        let _ = key.delete_value(VALUE_NAME);
    }
    is_enabled()
}

/// 旧 Python 版自启项（pythonw run_tray.py）在原生版首次启动时刷新为当前 exe。
pub fn refresh_if_enabled() {
    if is_enabled() {
        if let Ok(key) = RegKey::predef(HKEY_CURRENT_USER).open_subkey(RUN_KEY) {
            if let Ok(v) = key.get_value::<String, _>(VALUE_NAME) {
                if v.to_lowercase().contains("python") {
                    let _ = set_enabled(true);
                    log::info!(target: "shunyu", "[autostart] 已将旧自启项更新为当前 exe");
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn autostart_command_shape() {
        let cmd = autostart_command();
        assert!(cmd.starts_with('"') && cmd.ends_with("--minimized"));
        assert!(cmd.to_lowercase().contains("shunyu"));
    }
}
