//! Windows 防火墙规则检测与引导添加（提权由 PowerShell RunAs 完成）。
//!
//! 0.10.13 起同时检测「程序级阻止规则」：Windows 防火墙弹窗点取消/关闭后会自动为程序生成
//! 入站「阻止」规则（公用/专用配置文件，TCP/UDP 各一条，规则名通常为程序名）。
//! 这类规则优先于端口「允许」规则，会导致手机连不上但端口规则看起来仍然放行。

use std::os::windows::process::CommandExt;
use std::path::Path;
use std::process::Command;

pub const RULE_NAME: &str = "Shunyu PC";
pub const LEGACY_RULE_NAME: &str = "Shunyu PC M0 (TCP 17890)";

/// 子进程不创建控制台窗口（GUI 进程启动 netsh/powershell 时避免弹出 cmd 黑窗）。
const CREATE_NO_WINDOW: u32 = 0x0800_0000;
const FW_PS1_NAME: &str = "shunyu_fw_add_rs.ps1";
const FW_VBS_NAME: &str = "shunyu_fw_add_rs.vbs";
const FW_LAUNCH_NAME: &str = "shunyu_fw_launch_rs.ps1";

fn write_utf8_bom(path: &Path, text: &str) -> std::io::Result<()> {
    let mut bytes = Vec::with_capacity(text.len() + 3);
    bytes.extend_from_slice(&[0xEF, 0xBB, 0xBF]);
    bytes.extend_from_slice(text.as_bytes());
    std::fs::write(path, bytes)
}

fn write_utf16le_bom(path: &Path, text: &str) -> std::io::Result<()> {
    let mut bytes = Vec::with_capacity(text.len() * 2 + 2);
    bytes.extend_from_slice(&[0xFF, 0xFE]);
    for u in text.encode_utf16() {
        bytes.extend_from_slice(&u.to_le_bytes());
    }
    std::fs::write(path, bytes)
}

// netsh 输出为本地化文本（中文 Windows 为 GBK）；以下按字节匹配中/英文的字段标签与值。
const LABEL_NAME_ZH: &[u8] = b"\xb9\xe6\xd4\xf2\xc3\xfb\xb3\xc6:"; // 规则名称:
const LABEL_ENABLED_ZH: &[u8] = b"\xd2\xd1\xc6\xf4\xd3\xc3:"; // 已启用:
const LABEL_PROGRAM_ZH: &[u8] = b"\xb3\xcc\xd0\xf2:"; // 程序:
const LABEL_ACTION_ZH: &[u8] = b"\xb2\xd9\xd7\xf7:"; // 操作:
const VALUE_BLOCK_ZH: &[u8] = b"\xd7\xe8\xd6\xb9"; // 阻止
const VALUE_YES_ZH: &[u8] = b"\xca\xc7"; // 是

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
        .creation_flags(CREATE_NO_WINDOW)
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

// ------------------------------------------------------------ 程序级阻止规则

/// 去掉 netsh 输出行首尾的空白（含中文输出的全角空格 `　`，GBK 字节 A1 A1）。
fn trim_netsh_ws(mut s: &[u8]) -> &[u8] {
    loop {
        let before = s.len();
        while let Some((&first, rest)) = s.split_first() {
            if first.is_ascii_whitespace() {
                s = rest;
            } else {
                break;
            }
        }
        if s.starts_with(&[0xA1, 0xA1]) {
            s = &s[2..];
        }
        if s.len() == before {
            break;
        }
    }
    loop {
        let before = s.len();
        while let Some((&last, rest)) = s.split_last() {
            if last.is_ascii_whitespace() {
                s = rest;
            } else {
                break;
            }
        }
        if s.ends_with(&[0xA1, 0xA1]) {
            s = &s[..s.len() - 2];
        }
        if s.len() == before {
            break;
        }
    }
    s
}

/// 若行以中/英文标签开头，返回标签之后的值部分。
fn strip_label<'a>(line: &'a [u8], en: &[u8], zh: &[u8]) -> Option<&'a [u8]> {
    let t = trim_netsh_ws(line);
    for label in [en, zh] {
        if t.len() >= label.len() && t[..label.len()].eq_ignore_ascii_case(label) {
            return Some(trim_netsh_ws(&t[label.len()..]));
        }
    }
    None
}

fn first_token_is(value: &[u8], word: &[u8]) -> bool {
    let end = value.iter().position(|b| b.is_ascii_whitespace()).unwrap_or(value.len());
    value[..end].eq_ignore_ascii_case(word)
}

fn is_yes(value: &[u8]) -> bool {
    value.starts_with(VALUE_YES_ZH) || first_token_is(value, b"yes")
}

fn is_block(value: &[u8]) -> bool {
    value.starts_with(VALUE_BLOCK_ZH) || first_token_is(value, b"block")
}

fn norm_path(s: &str) -> String {
    s.trim().trim_matches('"').replace('/', "\\").to_ascii_lowercase()
}

/// 比较规则「程序」路径与当前 exe 路径（忽略大小写与 `/` `\` 差异；必要时用 canonicalize 解析短路径）。
fn same_exe_path(a: &str, b: &str) -> bool {
    let (na, nb) = (norm_path(a), norm_path(b));
    if na.is_empty() || nb.is_empty() {
        return false;
    }
    if na == nb {
        return true;
    }
    let a = a.trim().trim_matches('"');
    let b = b.trim().trim_matches('"');
    match (std::fs::canonicalize(a), std::fs::canonicalize(b)) {
        (Ok(pa), Ok(pb)) => norm_path(&pa.to_string_lossy()) == norm_path(&pb.to_string_lossy()),
        _ => false,
    }
}

/// 从 `netsh advfirewall firewall show rule name=all dir=in verbose` 的输出中解析出
/// 已启用 + 操作「阻止」+ 程序路径等于 `exe` 的规则名称（按名称去重）。
/// 支持中文（GBK）与英文系统输出；其它语言输出可能无法识别。
fn parse_blocking_rules(output: &[u8], exe: &str) -> Vec<String> {
    if output.is_empty() || exe.trim().is_empty() {
        return Vec::new();
    }
    let mut result: Vec<String> = Vec::new();
    let mut name: Option<String> = None;
    let mut enabled = false;
    let mut block = false;
    let mut program: Option<String> = None;
    let flush = |name: &mut Option<String>,
                     enabled: bool,
                     block: bool,
                     program: &mut Option<String>,
                     result: &mut Vec<String>| {
        if enabled && block {
            if let (Some(n), Some(p)) = (name.as_deref(), program.as_deref()) {
                let n = n.trim();
                if !n.is_empty() && same_exe_path(p, exe) && !result.iter().any(|x| x == n) {
                    result.push(n.to_string());
                }
            }
        }
        *name = None;
        *program = None;
    };
    for raw in output.split(|&b| b == b'\n') {
        let line = raw.strip_suffix(b"\r").unwrap_or(raw);
        if let Some(v) = strip_label(line, b"Rule Name:", LABEL_NAME_ZH) {
            flush(&mut name, enabled, block, &mut program, &mut result);
            enabled = false;
            block = false;
            name = Some(String::from_utf8_lossy(v).to_string());
        } else if let Some(v) = strip_label(line, b"Enabled:", LABEL_ENABLED_ZH) {
            enabled = is_yes(v);
        } else if let Some(v) = strip_label(line, b"Program:", LABEL_PROGRAM_ZH) {
            program = Some(String::from_utf8_lossy(v).to_string());
        } else if let Some(v) = strip_label(line, b"Action:", LABEL_ACTION_ZH) {
            block = is_block(v);
        }
    }
    flush(&mut name, enabled, block, &mut program, &mut result);
    result
}

/// 扫描入站规则，返回针对当前 exe 的已启用「阻止」规则名称（去重）。
/// netsh 失败或输出为空时返回 `None`（调用方保留上一次状态，避免误报“无阻止规则”）。
pub fn blocking_rules_for_current_exe() -> Option<Vec<String>> {
    let exe = std::env::current_exe().ok()?;
    let out = Command::new(netsh_exe())
        .args(["advfirewall", "firewall", "show", "rule", "name=all", "dir=in", "verbose"])
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .ok()?;
    if !out.status.success() || out.stdout.is_empty() {
        return None;
    }
    Some(parse_blocking_rules(&out.stdout, &exe.to_string_lossy()))
}

fn rule_script(port: u16, exe: &str) -> String {
    let exe = exe.replace('\'', "''");
    format!(
        "$ErrorActionPreference = \"Stop\"\n\
$exe = '{exe}'\n\
Get-NetFirewallRule -Direction Inbound -ErrorAction SilentlyContinue | Where-Object {{ $_.Action.ToString() -eq 'Block' }} | ForEach-Object {{ $prog = ($_ | Get-NetFirewallApplicationFilter -ErrorAction SilentlyContinue).Program; if ($prog -and ($prog -ieq $exe)) {{ Remove-NetFirewallRule -Name $_.Name -ErrorAction SilentlyContinue }} }}\n\
Remove-NetFirewallRule -DisplayName \"{RULE_NAME}\" -ErrorAction SilentlyContinue\n\
New-NetFirewallRule -DisplayName \"{RULE_NAME}\" -Description \"Shunyu: allow iPhone to reach the local ASR server (same subnet only)\" -Direction Inbound -Action Allow -Protocol TCP -LocalPort {port} -Profile Private,Public -RemoteAddress LocalSubnet | Out-Null\n"
    )
}

/// 外层启动脚本（由隐藏运行的 PowerShell 执行）：弹 UAC 并以管理员身份启动 wscript.exe 运行 VBS。
/// 不再直接提权 powershell.exe —— Windows 11 默认终端下 RunAs PowerShell 会弹出可见终端窗口；
/// wscript 是 GUI 子系统程序，VBS 内用 WshShell.Run(..., 0, True) 隐藏运行清理/添加脚本。
pub fn build_launch_script(vbs_path: &std::path::Path) -> String {
    let p = vbs_path.to_string_lossy().replace('\'', "''");
    format!(
        "Start-Process wscript.exe -Verb RunAs -WindowStyle Hidden -Wait -ArgumentList '//Nologo','{p}'\n"
    )
}

/// VBS 脚本：隐藏窗口（0）等待执行 PowerShell 修复脚本（UTF-16LE 写出，兼容中文路径）。
pub fn build_vbs_script(add_script_path: &std::path::Path) -> String {
    let p = add_script_path.to_string_lossy().replace('"', "\"\"");
    format!(
        "Set sh = CreateObject(\"WScript.Shell\")\r\nsh.Run \"powershell.exe -NoProfile -NonInteractive -ExecutionPolicy Bypass -WindowStyle Hidden -File \"\"{p}\"\"\", 0, True\r\n"
    )
}

/// 弹 UAC 提权添加/更新防火墙规则（并清理当前程序的入站阻止规则）；阻塞直到完成（请在后台线程调用）。返回规则是否就绪。
pub fn add_firewall_rule(port: u16) -> bool {
    let tmp = std::env::temp_dir();
    let add_ps1 = tmp.join(FW_PS1_NAME);
    let add_vbs = tmp.join(FW_VBS_NAME);
    let launch_ps1 = tmp.join(FW_LAUNCH_NAME);
    let exe = std::env::current_exe()
        .map(|p| p.to_string_lossy().to_string())
        .unwrap_or_default();
    if write_utf8_bom(&add_ps1, &rule_script(port, &exe)).is_err() {
        return false;
    }
    if write_utf16le_bom(&add_vbs, &build_vbs_script(&add_ps1)).is_err() {
        return false;
    }
    if write_utf8_bom(&launch_ps1, &build_launch_script(&add_vbs)).is_err() {
        return false;
    }
    // 外层 PowerShell 以 CREATE_NO_WINDOW 隐藏运行：只负责弹出 UAC 并等待 wscript 退出，不显示任何控制台窗口
    let res = Command::new("powershell.exe")
        .args(["-NoProfile", "-ExecutionPolicy", "Bypass", "-WindowStyle", "Hidden", "-File"])
        .arg(&launch_ps1)
        .creation_flags(CREATE_NO_WINDOW)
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

    fn gbk_rule(name: &str, program: &str, enabled: bool, block: bool) -> Vec<u8> {
        let yes = b"\xca\xc7"; // 是
        let no = b"\xb7\xf1"; // 否
        let block_v = b"\xd7\xe8\xd6\xb9"; // 阻止
        let allow_v = b"\xd4\xca\xd0\xed"; // 允许
        let mut v = Vec::new();
        v.extend_from_slice(LABEL_NAME_ZH);
        v.extend_from_slice(b" ");
        v.extend_from_slice(name.as_bytes());
        v.extend_from_slice(b"\r\n");
        v.extend_from_slice(LABEL_ENABLED_ZH);
        v.extend_from_slice(b" ");
        v.extend_from_slice(if enabled { &yes[..] } else { &no[..] });
        v.extend_from_slice(b"\r\n");
        v.extend_from_slice(LABEL_PROGRAM_ZH);
        v.extend_from_slice(b" ");
        v.extend_from_slice(program.as_bytes());
        v.extend_from_slice(b"\r\n");
        v.extend_from_slice(LABEL_ACTION_ZH);
        v.extend_from_slice(b" ");
        v.extend_from_slice(if block { &block_v[..] } else { &allow_v[..] });
        v.extend_from_slice(b"\r\n\r\n");
        v
    }

    #[test]
    fn firewall_helpers() {
        assert!(parse_rule_output("本地端口: 17890".as_bytes(), 17890));
        assert!(parse_rule_output(b"LocalPort: 17890", 17890));
        assert!(!parse_rule_output(b"LocalPort: 80", 17890));
        assert!(!parse_rule_output(b"", 17890));
        let script = build_launch_script(std::path::Path::new("C:/tmp/add.vbs"));
        assert!(script.contains("RunAs") && script.contains("wscript.exe") && script.contains("add.vbs"));
        let rule = rule_script(17890, r"D:\Claude project\shunyu\pc-rust\dist\Shunyu.exe");
        assert!(rule.contains("New-NetFirewallRule") && rule.contains("17890"));
        assert!(rule.contains("Action.ToString() -eq 'Block'"));
        assert!(rule.contains("Remove-NetFirewallRule -Name $_.Name"));
        assert!(rule.contains(r"$exe = 'D:\Claude project\shunyu\pc-rust\dist\Shunyu.exe'"));
    }

    #[test]
    fn launch_scripts_hide_window_and_escape_paths() {
        let vbs = build_vbs_script(std::path::Path::new(r"C:\tmp\a b\add.ps1"));
        assert!(vbs.contains("CreateObject(\"WScript.Shell\")"));
        assert!(vbs.contains("-WindowStyle Hidden"));
        assert!(vbs.contains(r#"-File ""C:\tmp\a b\add.ps1"""#));
        assert!(vbs.contains(", 0, True"));
        let launch = build_launch_script(std::path::Path::new(r"C:\tmp\a'b.vbs"));
        assert!(launch.contains("Start-Process wscript.exe -Verb RunAs"));
        assert!(launch.contains(r"'C:\tmp\a''b.vbs'"));
    }

    #[test]
    fn firewall_rule_script_escapes_single_quote() {
        let rule = rule_script(17891, r"C:\O'Brien\Shunyu.exe");
        assert!(rule.contains(r"$exe = 'C:\O''Brien\Shunyu.exe'"));
        assert!(rule.contains("-LocalPort 17891"));
    }

    #[test]
    fn same_exe_path_ignores_case_and_slashes() {
        assert!(same_exe_path(r"D:\A\Shunyu.exe", r"d:/a/shunyu.exe"));
        assert!(!same_exe_path(r"D:\A\Shunyu.exe", r"D:\A\Other.exe"));
        assert!(!same_exe_path("", r"D:\A\Shunyu.exe"));
    }

    #[test]
    fn parse_blocking_rules_gbk_finds_only_enabled_block_for_exe() {
        let exe = r"D:\Claude project\shunyu\pc-rust\dist\Shunyu.exe";
        let mut out = Vec::new();
        // 真实阻止规则（netsh 输出小写路径）：同名 TCP/UDP 两条应去重为 1 条
        out.extend(gbk_rule(
            "Shunyu",
            r"D:\claude project\shunyu\pc-rust\dist\shunyu.exe",
            true,
            true,
        ));
        out.extend(gbk_rule(
            "Shunyu",
            r"D:\claude project\shunyu\pc-rust\dist\shunyu.exe",
            true,
            true,
        ));
        // 其它程序的阻止规则
        out.extend(gbk_rule("Other", r"C:\Other\other.exe", true, true));
        // 同程序但已停用
        out.extend(gbk_rule(
            "Shunyu",
            r"D:\claude project\shunyu\pc-rust\dist\shunyu.exe",
            false,
            true,
        ));
        // 同程序的允许规则
        out.extend(gbk_rule(
            "Shunyu PC M0 (TCP 17890)",
            r"D:\claude project\shunyu\pc-rust\dist\shunyu.exe",
            true,
            false,
        ));
        // 已删除的旧版本临时 exe
        out.extend(gbk_rule(
            "shunyu-0.10.8-native.exe",
            r"C:\Users\me\AppData\Local\Temp\opencode\ci_dl_0108_cmp\shunyu-0.10.8-native.exe",
            true,
            true,
        ));
        assert_eq!(parse_blocking_rules(&out, exe), vec!["Shunyu".to_string()]);
    }

    #[test]
    fn parse_blocking_rules_english_and_empty() {
        let exe = r"D:\Claude project\shunyu\pc-rust\dist\Shunyu.exe";
        let en = b"Rule Name:   Shunyu\r\nEnabled: Yes\r\nProgram: d:\\claude project\\shunyu\\pc-rust\\dist\\shunyu.exe\r\nAction: Block\r\n\r\nRule Name: Other\r\nEnabled: Yes\r\nProgram: C:\\x.exe\r\nAction: Block\r\n";
        assert_eq!(parse_blocking_rules(en, exe), vec!["Shunyu".to_string()]);
        assert!(parse_blocking_rules(b"", exe).is_empty());
        assert!(parse_blocking_rules(en, "  ").is_empty());
        assert!(parse_blocking_rules(b"no rules here", exe).is_empty());
    }
}
