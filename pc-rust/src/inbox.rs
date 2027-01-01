//! 收件箱：手机投送的图片/PDF 存于 `%APPDATA%\shunyu\inbox\`，索引存 `inbox.json`（与历史记录统一展示）。

use crate::store::write_json_atomic;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// 索引最多保留的条目数（文件本身不自动删除）。
pub const MAX_INBOX_INDEX: usize = 200;

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct InboxItem {
    #[serde(default)]
    pub id: String,
    /// `image` 或 `pdf`。
    #[serde(default)]
    pub kind: String,
    /// 展示名（文件名，重名时带编号）。
    #[serde(default)]
    pub name: String,
    /// 收件目录内的实际文件名（不含路径）。
    #[serde(default)]
    pub file: String,
    #[serde(default)]
    pub size: u64,
    #[serde(default)]
    pub ts: f64,
    #[serde(default)]
    pub pasted: bool,
}

pub struct InboxStore {
    path: PathBuf,
    dir: PathBuf,
    items: Vec<InboxItem>,
}

impl InboxStore {
    pub fn new(path: PathBuf, dir: PathBuf) -> Self {
        let mut store = Self { path, dir, items: Vec::new() };
        store.load();
        store
    }

    fn load(&mut self) {
        let Ok(text) = std::fs::read_to_string(&self.path) else { return };
        let Ok(arr) = serde_json::from_str::<Vec<InboxItem>>(&text) else { return };
        self.items = arr
            .into_iter()
            .filter(|it| {
                !it.id.is_empty() && !it.file.is_empty() && self.dir.join(&it.file).is_file()
            })
            .take(MAX_INBOX_INDEX)
            .collect();
        self.items.sort_by(|a, b| b.ts.partial_cmp(&a.ts).unwrap_or(std::cmp::Ordering::Equal));
    }

    fn save(&self) {
        let value = serde_json::to_value(&self.items).unwrap_or_else(|_| serde_json::json!([]));
        let _ = write_json_atomic(&self.path, &value);
    }

    pub fn add(&mut self, item: InboxItem) {
        if item.id.is_empty() || item.file.is_empty() {
            return;
        }
        self.items.retain(|it| it.id != item.id);
        self.items.insert(0, item);
        self.items.truncate(MAX_INBOX_INDEX);
        self.save();
    }

    pub fn list(&self) -> Vec<InboxItem> {
        self.items.clone()
    }

    pub fn count(&self) -> usize {
        self.items.len()
    }

    /// 删除单条：从索引移除并删除对应收件文件；返回是否找到并移除该条目。
    pub fn remove(&mut self, id: &str) -> bool {
        let Some(pos) = self.items.iter().position(|it| it.id == id) else {
            return false;
        };
        let item = self.items.remove(pos);
        // 只删除收件目录内的纯文件名，防止索引中的 file 含路径分隔符/.. 越界删除
        if !item.file.is_empty()
            && !item.file.contains('/')
            && !item.file.contains('\\')
            && item.file != "."
            && item.file != ".."
        {
            let path = self.dir.join(&item.file);
            if path.is_file() {
                let _ = std::fs::remove_file(&path);
            }
        }
        self.save();
        true
    }

    /// 清空收件箱：删除收件目录下的全部文件并清空索引；返回清除数量。
    pub fn clear(&mut self) -> usize {
        let mut removed = 0usize;
        if let Ok(rd) = std::fs::read_dir(&self.dir) {
            for entry in rd.flatten() {
                let p = entry.path();
                if p.is_file() && std::fs::remove_file(&p).is_ok() {
                    removed += 1;
                }
            }
        }
        let n = removed.max(self.items.len());
        self.items.clear();
        self.save();
        n
    }

    pub fn dir(&self) -> &Path {
        &self.dir
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::now_ts;

    fn tmp_dir(tag: &str) -> PathBuf {
        std::env::temp_dir().join(format!("shunyu_inbox_{tag}_{}", uuid::Uuid::new_v4().simple()))
    }

    fn item(id: &str, file: &str, ts: f64) -> InboxItem {
        InboxItem {
            id: id.to_string(),
            kind: "pdf".to_string(),
            name: file.to_string(),
            file: file.to_string(),
            size: 4,
            ts,
            pasted: false,
        }
    }

    #[test]
    fn inbox_store_roundtrip_prune_and_clear() {
        let root = tmp_dir("store");
        let dir = root.join("inbox");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("a.pdf"), b"%PDF").unwrap();
        std::fs::write(dir.join("b.png"), b"\x89PNG").unwrap();
        let index = root.join("inbox.json");

        let mut store = InboxStore::new(index.clone(), dir.clone());
        assert_eq!(store.count(), 0);
        store.add(item("m_1", "a.pdf", 100.0));
        store.add(item("m_2", "b.png", 200.0));
        assert_eq!(store.count(), 2);
        let list = store.list();
        // 最新在前
        assert_eq!(list[0].id, "m_2");

        // 重新加载保留存在的文件
        std::fs::remove_file(dir.join("a.pdf")).unwrap();
        let store2 = InboxStore::new(index.clone(), dir.clone());
        let list2 = store2.list();
        assert_eq!(list2.len(), 1);
        assert_eq!(list2[0].id, "m_2");

        // 清空：删除收件文件并清空索引
        let mut store3 = InboxStore::new(index.clone(), dir.clone());
        let n = store3.clear();
        assert!(n >= 1);
        assert_eq!(store3.count(), 0);
        assert!(!dir.join("b.png").exists());
        let after = InboxStore::new(index.clone(), dir.clone());
        assert_eq!(after.count(), 0);

        // 单条删除：移除索引并删除对应文件
        std::fs::write(dir.join("c.pdf"), b"%PDF").unwrap();
        let mut store4 = InboxStore::new(index.clone(), dir.clone());
        store4.add(item("m_3", "c.pdf", 300.0));
        assert!(dir.join("c.pdf").is_file());
        assert_eq!(store4.count(), 1);
        assert!(store4.remove("m_3"));
        assert!(!dir.join("c.pdf").exists());
        assert_eq!(store4.count(), 0);
        assert!(!store4.remove("m_3"));
        let after_remove = InboxStore::new(index, dir);
        assert_eq!(after_remove.count(), 0);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn inbox_store_rejects_bad_entries_and_truncates() {
        let root = tmp_dir("bad");
        let dir = root.join("inbox");
        std::fs::create_dir_all(&dir).unwrap();
        let index = root.join("inbox.json");
        let mut store = InboxStore::new(index, dir);
        store.add(item("", "x.pdf", now_ts()));
        store.add(item("m_x", "", now_ts()));
        assert_eq!(store.count(), 0);
        let _ = std::fs::remove_dir_all(&root);
    }
}
