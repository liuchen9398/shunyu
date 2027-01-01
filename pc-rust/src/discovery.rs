//! 局域网自动发现：DNS-SD/mDNS 广播 `_shunyu._tcp.local.`（仅 PC 名/版本/端口，不广播 Token）。

use crate::config::VERSION;
use mdns_sd::{ServiceDaemon, ServiceInfo};
use std::collections::HashMap;
use std::net::IpAddr;

pub const SERVICE_TYPE: &str = "_shunyu._tcp.local.";

pub struct MdnsService {
    daemon: ServiceDaemon,
    fullname: String,
}

impl MdnsService {
    pub fn fullname(&self) -> &str {
        &self.fullname
    }
}

impl Drop for MdnsService {
    fn drop(&mut self) {
        let _ = self.daemon.shutdown();
    }
}

/// DNS-SD 实例名（可含中文，去除控制字符，限制长度）。
pub fn instance_name(pc_name: &str) -> String {
    let s: String = pc_name
        .trim()
        .chars()
        .filter(|c| !c.is_control())
        .take(40)
        .collect();
    if s.is_empty() {
        "Shunyu".to_string()
    } else {
        s
    }
}

/// 主机名标签：`<主机名>.local.`（只保留 ASCII 字母数字，转小写，加 `shunyu-` 前缀避免冲突）。
pub fn host_label(hostname: &str) -> String {
    let mut s: String = hostname
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c.to_ascii_lowercase() } else { '-' })
        .collect();
    while s.contains("--") {
        s = s.replace("--", "-");
    }
    let s: String = s.trim_matches('-').chars().take(40).collect();
    if s.is_empty() {
        "shunyu-pc".to_string()
    } else {
        format!("shunyu-{s}")
    }
}

pub fn service_hostname() -> String {
    let base = hostname::get()
        .ok()
        .and_then(|h| h.into_string().ok())
        .unwrap_or_else(|| "pc".to_string());
    format!("{}.local.", host_label(&base))
}

/// TXT 记录：仅包含 PC 名、版本与协议版本（绝不包含配对 Token）。
pub fn txt_properties(pc_name: &str) -> HashMap<String, String> {
    let mut m = HashMap::new();
    m.insert("name".to_string(), pc_name.trim().to_string());
    m.insert("version".to_string(), VERSION.to_string());
    m.insert("proto".to_string(), "shunyu".to_string());
    m
}

/// 启动 mDNS 广播；失败只返回错误（调用方记日志，不影响主服务）。
pub fn start(pc_name: &str, port: u16, bind_host: &str) -> Result<MdnsService, String> {
    let daemon = ServiceDaemon::new().map_err(|e| format!("mDNS 初始化失败：{e}"))?;
    let host = service_hostname();
    let instance = instance_name(pc_name);
    let props = txt_properties(pc_name);
    let bind_host = bind_host.trim();
    let bind_ip: Option<IpAddr> = if bind_host.is_empty() || bind_host == "0.0.0.0" || bind_host == "::" {
        None
    } else {
        bind_host.parse::<IpAddr>().ok()
    };
    let info = match bind_ip {
        Some(ip) => ServiceInfo::new(SERVICE_TYPE, &instance, &host, ip, port, props),
        None => ServiceInfo::new(SERVICE_TYPE, &instance, &host, "", port, props)
            .map(|i| i.enable_addr_auto()),
    }
    .map_err(|e| format!("mDNS 服务信息无效：{e}"))?;
    let fullname = info.get_fullname().to_string();
    daemon.register(info).map_err(|e| format!("mDNS 注册失败：{e}"))?;
    Ok(MdnsService { daemon, fullname })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mdns_names_and_txt_have_no_secrets() {
        assert_eq!(SERVICE_TYPE, "_shunyu._tcp.local.");
        assert_eq!(instance_name("  "), "Shunyu");
        assert_eq!(instance_name("我的电脑"), "我的电脑");
        assert_eq!(host_label("DESKTOP-57JJIRK"), "shunyu-desktop-57jjirk");
        assert_eq!(host_label("a__b..c"), "shunyu-a-b-c");
        assert_eq!(host_label(""), "shunyu-pc");
        let host = service_hostname();
        assert!(host.ends_with(".local."));
        assert!(host.starts_with("shunyu-"));
        let props = txt_properties("DESKTOP-1");
        assert_eq!(props.get("name").map(String::as_str), Some("DESKTOP-1"));
        assert_eq!(props.get("version").map(String::as_str), Some(VERSION));
        assert_eq!(props.get("proto").map(String::as_str), Some("shunyu"));
        assert!(!props.keys().any(|k| k.contains("token")));
        assert!(props.values().all(|v| !v.contains("token")));
    }
}
