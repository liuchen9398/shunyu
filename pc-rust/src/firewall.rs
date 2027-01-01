//! Windows 防火墙规则检测与引导添加（提权由 PowerShell RunAs 完成）。

use std::process::Command;

pub const RULE_NAME: &str = "Shunyu PC";
pub const LEGACY_RULE_NAME: &str = "Shunyu PC M0 (TCP 17890)";

pub fn parse_rule_output(output: &[u8], port: u16) -> bool {
    if output.is_empty() {
        return false;
    }
    let needle = port.to_string();
    output.windows(needle.len()).any(|w| w == needle.as_bytes())
}

fn netsh_exe() -> std::path::PathBuf {
    // 优先用 System32 下的绝对路径，避免 GUI 进程 PATH 差异导致找不到 netsh
    if let Some(root) = std::env::var_os("SystemRoot") {
        let p = std::path::PathBuf::from(root).join("System32").join("netsh.exe");
        if p.is_file() {
            return p;
        }
    }
    std::path::PathBuf::from("netsh")
}

fn netsh_show(name: &str) -> Option<std::process::Output> {
    let out = Command::new(netsh_exe())
        .args(["advfirewall", "firewall", "show", "rule", &format!("name={name}")])
        .output()
        .ok()?;
    let ok = out.status.success() && !out.stdout.is_empty();
    log::info!(
        target: "shunyu",
        "[firewall] 查询规则 name={name} status={:?} stdout={} ok={ok}",
        out.status.code(),
        out.stdout.len()
    );
    Some(out)
}

pub fn firewall_rule_exists(port: u16) -> bool {
    let mut names = vec![RULE_NAME.to_string()];
    if port == 17890 {
        names.push(LEGACY_RULE_NAME.to_string());
    }
    for name in names {
        if let Some(out) = netsh_show(&name) {
            if out.status.success() && parse_rule_output(&out.stdout, port) {
                return true;
            }
        }
    }
    false
}

fn rule_script(port: u16) -> String {
    format!(
        "$ErrorActionPreference = \"Stop\"\n\
Remove-NetFirewallRule -DisplayName \"{RULE_NAME}\" -ErrorAction SilentlyContinue\n\
New-NetFirewallRule -DisplayName \"{RULE_NAME}\" -Description \"Shunyu: allow iPhone to reach the local ASR server (same subnet only)\" -Direction Inbound -Action Allow -Protocol TCP -LocalPort {port} -Profile Private,Public -RemoteAddress LocalSubnet | Out-Null\n"
    )
}

pub fn build_launch_script(add_script_path: &std::path::Path) -> String {
    let p = add_script_path.to_string_lossy().replace('\'', "''");
    format!(
        "Start-Process powershell.exe -Verb RunAs -WindowStyle Hidden -Wait -ArgumentList '-NoProfile','-ExecutionPolicy','Bypass','-File','{p}'\n"
    )
}

/// 弹 UAC 提权添加/更新防火墙规则；阻塞直到完成（请在后台线程调用）。返回规则是否就绪。
pub fn add_firewall_rule(port: u16) -> bool {
    let tmp = std::env::temp_dir();
    let add_ps1 = tmp.join("shunyu_fw_add_rs.ps1");
    let launch_ps1 = tmp.join("shunyu_fw_launch_rs.ps1");
    if std::fs::write(&add_ps1, rule_script(port)).is_err() {
        return false;
    }
    if std::fs::write(&launch_ps1, build_launch_script(&add_ps1)).is_err() {
        return false;
    }
    let res = Command::new("powershell.exe")
        .args(["-NoProfile", "-ExecutionPolicy", "Bypass", "-WindowStyle", "Hidden", "-File"])
        .arg(&launch_ps1)
        .output();
    if let Err(e) = res {
        log::warn!(target: "shunyu", "[firewall] 添加规则失败: {e}");
        return false;
    }
    let ok = firewall_rule_exists(port);
    log::info!(target: "shunyu", "[firewall] 添加规则 port={port} ok={ok}");
    ok
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn firewall_helpers() {
        assert!(parse_rule_output("本地端口: 17890".as_bytes(), 17890));
        assert!(parse_rule_output(b"LocalPort: 17890", 17890));
        assert!(!parse_rule_output(b"LocalPort: 80", 17890));
        assert!(!parse_rule_output(b"", 17890));
        let script = build_launch_script(std::path::Path::new("C:/tmp/add.ps1"));
        assert!(script.contains("RunAs") && script.contains("add.ps1"));
        assert!(rule_script(17890).contains("New-NetFirewallRule") && rule_script(17890).contains("17890"));
    }
}
