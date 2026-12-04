//! 取证记录：按时间顺序把事件写成 JSON Lines，供计划的验收条目引用。

use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

pub struct Evidence {
    file: Mutex<std::fs::File>,
    pub path: PathBuf,
}

impl Evidence {
    pub fn create(path: &Path) -> std::io::Result<Self> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let file = std::fs::File::create(path)?;
        Ok(Self { file: Mutex::new(file), path: path.to_path_buf() })
    }

    /// 追加一条事件：`{"ts": <ms>, "kind": ..., ...data}`。
    pub fn log(&self, kind: &str, data: serde_json::Value) {
        let ts = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0);
        let mut row = serde_json::Map::new();
        row.insert("ts".into(), ts.into());
        row.insert("kind".into(), kind.into());
        if let serde_json::Value::Object(fields) = data {
            for (key, value) in fields {
                row.insert(key, value);
            }
        }
        let line = serde_json::Value::Object(row).to_string();
        if let Ok(mut file) = self.file.lock() {
            let _ = writeln!(file, "{line}");
            let _ = file.flush();
        }
        eprintln!("[evidence] {line}");
    }
}
