//! 本地历史与已配对设备存储（与 Python 版 JSON 结构一致）。

use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

pub const MAX_HISTORY: usize = 20;

pub fn now_ts() -> f64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs_f64())
        .unwrap_or(0.0)
}

pub fn write_json_atomic(path: &Path, value: &serde_json::Value) -> std::io::Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let tmp = path.with_extension("json.tmp");
    let text = serde_json::to_string_pretty(value).unwrap_or_else(|_| "null".to_string());
    std::fs::write(&tmp, text)?;
    std::fs::rename(&tmp, path)
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct HistoryItem {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub text: String,
    #[serde(default = "default_mode")]
    pub mode: String,
    #[serde(default)]
    pub sent: bool,
    #[serde(default)]
    pub ts: f64,
}

fn default_mode() -> String {
    "light".to_string()
}

pub struct HistoryStore {
    path: PathBuf,
    keep: bool,
    items: Vec<HistoryItem>,
}

impl HistoryStore {
    pub fn new(path: PathBuf, keep: bool) -> Self {
        let mut store = Self { path, keep, items: Vec::new() };
        if store.keep {
            store.load();
        }
        store
    }

    fn load(&mut self) {
        let Ok(text) = std::fs::read_to_string(&self.path) else { return };
        let Ok(arr) = serde_json::from_str::<Vec<HistoryItem>>(&text) else { return };
        self.items = arr
            .into_iter()
            .filter(|it| !it.text.is_empty())
            .map(|mut it| {
                if it.mode != "light" && it.mode != "raw" {
                    it.mode = "light".to_string();
                }
                it
            })
            .take(MAX_HISTORY)
            .collect();
    }

    fn save(&self) {
        if !self.keep {
            let _ = std::fs::remove_file(&self.path);
            return;
        }
        let value = serde_json::to_value(&self.items).unwrap_or_else(|_| serde_json::json!([]));
        let _ = write_json_atomic(&self.path, &value);
    }

    pub fn keep_flag(&self) -> bool {
        self.keep
    }

    pub fn set_keep(&mut self, keep: bool) {
        self.keep = keep;
        if !keep {
            self.items.clear();
        }
        self.save();
    }

    pub fn add(&mut self, uid: &str, text: &str, mode: &str, sent: bool) {
        if !self.keep || text.is_empty() {
            return;
        }
        self.items.retain(|it| it.id != uid);
        self.items.insert(
            0,
            HistoryItem {
                id: uid.to_string(),
                text: text.to_string(),
                mode: if mode == "raw" { "raw".to_string() } else { "light".to_string() },
                sent,
                ts: now_ts(),
            },
        );
        self.items.truncate(MAX_HISTORY);
        self.save();
    }

    pub fn mark_sent(&mut self, uid: &str, sent: bool) {
        let mut changed = false;
        for it in &mut self.items {
            if it.id == uid {
                it.sent = sent;
                changed = true;
                break;
            }
        }
        if changed {
            self.save();
        }
    }

    /// 手机预览编辑后提交：把对应历史条目的文本更新为实际发送的文本。
    pub fn update_text(&mut self, uid: &str, text: &str) {
        let mut changed = false;
        for it in &mut self.items {
            if it.id == uid && it.text != text {
                it.text = text.to_string();
                changed = true;
                break;
            }
        }
        if changed {
            self.save();
        }
    }

    pub fn remove(&mut self, uid: &str) {
        let before = self.items.len();
        self.items.retain(|it| it.id != uid);
        if self.items.len() != before {
            self.save();
        }
    }

    pub fn list(&self) -> Vec<HistoryItem> {
        self.items.clone()
    }

    pub fn clear(&mut self) {
        self.items.clear();
        self.save();
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Device {
    #[serde(default)]
    pub id: String,
    #[serde(default = "default_device_name")]
    pub name: String,
    #[serde(default)]
    pub first_seen: f64,
    #[serde(default)]
    pub last_seen: f64,
}

fn default_device_name() -> String {
    "未知设备".to_string()
}

pub struct DeviceStore {
    path: PathBuf,
    devices: Vec<Device>,
}

impl DeviceStore {
    pub fn new(path: PathBuf) -> Self {
        let mut store = Self { path, devices: Vec::new() };
        store.load();
        store
    }

    fn load(&mut self) {
        let Ok(text) = std::fs::read_to_string(&self.path) else { return };
        let Ok(arr) = serde_json::from_str::<Vec<Device>>(&text) else { return };
        self.devices = arr.into_iter().filter(|d| !d.id.is_empty()).collect();
    }

    fn save(&self) {
        let value = serde_json::to_value(&self.devices).unwrap_or_else(|_| serde_json::json!([]));
        let _ = write_json_atomic(&self.path, &value);
    }

    pub fn touch(&mut self, device_id: Option<&str>, name: Option<&str>) {
        let Some(device_id) = device_id.map(|s| s.trim()).filter(|s| !s.is_empty()) else {
            return;
        };
        let id: String = device_id.chars().take(128).collect();
        let name: Option<String> = name.map(|s| s.trim()).filter(|s| !s.is_empty()).map(|s| s.chars().take(80).collect());
        let now = now_ts();
        if let Some(existing) = self.devices.iter_mut().find(|d| d.id == id) {
            if let Some(n) = &name {
                existing.name = n.clone();
            }
            existing.last_seen = now;
        } else {
            self.devices.push(Device {
                id,
                name: name.unwrap_or_else(|| "iPhone".to_string()),
                first_seen: now,
                last_seen: now,
            });
        }
        self.save();
    }

    pub fn remove(&mut self, device_id: &str) -> bool {
        let before = self.devices.len();
        self.devices.retain(|d| d.id != device_id);
        if self.devices.len() != before {
            self.save();
            true
        } else {
            false
        }
    }

    pub fn clear(&mut self) {
        self.devices.clear();
        self.save();
    }

    pub fn list(&self) -> Vec<Device> {
        let mut v = self.devices.clone();
        v.sort_by(|a, b| b.last_seen.partial_cmp(&a.last_seen).unwrap_or(std::cmp::Ordering::Equal));
        v
    }
}
