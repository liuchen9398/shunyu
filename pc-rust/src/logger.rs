//! 轮转日志（单文件 2 MB × 3；与 Python 版格式接近，不记录完整文本）。

use chrono::Local;
use log::{Level, LevelFilter, Log, Metadata, Record};
use std::fs::{self, File, OpenOptions};
use std::io::Write;
use std::path::PathBuf;
use std::sync::Mutex;

const MAX_BYTES: u64 = 2 * 1024 * 1024;
const BACKUPS: u32 = 3;

struct FileState {
    file: Option<File>,
    size: u64,
}

struct Logger {
    path: PathBuf,
    state: Mutex<FileState>,
}

impl Logger {
    fn open(&self) -> Option<File> {
        OpenOptions::new().create(true).append(true).open(&self.path).ok()
    }

    fn rotate(&self, st: &mut FileState) {
        st.file = None;
        let base = self.path.to_string_lossy().to_string();
        let _ = fs::remove_file(format!("{base}.{BACKUPS}"));
        for i in (1..BACKUPS).rev() {
            let from = format!("{base}.{i}");
            let to = format!("{base}.{}", i + 1);
            if std::path::Path::new(&from).exists() {
                let _ = fs::rename(&from, &to);
            }
        }
        if std::path::Path::new(&base).exists() {
            let _ = fs::rename(&base, format!("{base}.1"));
        }
        st.file = self.open();
        st.size = 0;
    }
}

impl Log for Logger {
    fn enabled(&self, metadata: &Metadata) -> bool {
        if metadata.target() == "shunyu" {
            metadata.level() <= Level::Info
        } else {
            metadata.level() <= Level::Warn
        }
    }

    fn log(&self, record: &Record) {
        if !self.enabled(record.metadata()) {
            return;
        }
        let now = Local::now().format("%Y-%m-%d %H:%M:%S,%3f");
        let target = if record.target() == "shunyu" { "shunyu" } else { record.target() };
        let line = format!("{now}  {:<7} {}: {}\n", record.level(), target, record.args());
        let Ok(mut st) = self.state.lock() else { return };
        if st.file.is_none() {
            st.file = self.open();
        }
        if st.file.is_some() && st.size + line.len() as u64 > MAX_BYTES {
            self.rotate(&mut st);
        }
        if let Some(f) = st.file.as_mut() {
            if f.write_all(line.as_bytes()).is_ok() {
                st.size += line.len() as u64;
            }
        }
    }

    fn flush(&self) {
        if let Ok(mut st) = self.state.lock() {
            if let Some(f) = st.file.as_mut() {
                let _ = f.flush();
            }
        }
    }
}

pub fn init() {
    let path = crate::config::log_path();
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    let size = fs::metadata(&path).map(|m| m.len()).unwrap_or(0);
    let logger = Logger {
        path: path.clone(),
        state: Mutex::new(FileState { file: None, size }),
    };
    {
        let mut st = logger.state.lock().unwrap();
        st.file = logger.open();
    }
    if log::set_boxed_logger(Box::new(logger)).is_ok() {
        log::set_max_level(LevelFilter::Info);
    }
}

pub fn install_panic_hook() {
    let default_hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        log::error!(target: "shunyu", "未捕获异常: {info}");
        default_hook(info);
    }));
}
