//! 恢复草稿：把未保存的编辑内容存进应用数据目录，与已保存版本明确区分。
//! 恢复、另存或丢弃由作者选择；在选择之前，任何路径都不会覆盖已保存正文。

use crate::doc::DiskStamp;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

pub const DRAFT_SCHEMA: u32 = 1;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Draft {
    pub schema: u32,
    /// 文档路径；未命名稿为空。
    pub path: Option<PathBuf>,
    /// 崩溃时的编辑内容（换行已归一为 `\n`）。
    pub text: String,
    /// 当时已保存的文本，用来区分「恢复稿」与「磁盘稿」。
    pub saved_text: Option<String>,
    /// 当时磁盘文件的身份，用来判断磁盘稿之后是否又变过。
    pub disk: Option<DraftDisk>,
    pub updated_ms: u64,
}

/// 磁盘身份的可序列化形式（`SystemTime` 不实现序列化）。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DraftDisk {
    pub len: u64,
    pub hash: String,
}

impl From<&DiskStamp> for DraftDisk {
    fn from(stamp: &DiskStamp) -> Self {
        Self { len: stamp.len, hash: stamp.hash.clone() }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RestoreChoice {
    Restore,
    Discard,
}

pub struct RecoveryStore {
    root: PathBuf,
}

impl RecoveryStore {
    /// 应用数据目录下的恢复目录（`<data_local>/AutoPub/recovery`）。
    pub fn default_location() -> Option<PathBuf> {
        dirs::data_local_dir().map(|base| base.join("AutoPub").join("recovery"))
    }

    pub fn new(root: impl Into<PathBuf>) -> Self {
        Self { root: root.into() }
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    /// 草稿文件名：路径的散列，未命名稿固定为 `untitled`。
    pub fn key_for(path: Option<&Path>) -> String {
        let material = path.map(|p| p.to_string_lossy().into_owned()).unwrap_or_else(|| "untitled".to_string());
        Sha256::digest(material.as_bytes()).iter().map(|b| format!("{b:02x}")).collect()
    }

    fn file_for(&self, path: Option<&Path>) -> PathBuf {
        self.root.join(format!("{}.draft.json", Self::key_for(path)))
    }

    pub fn write(&self, draft: &Draft) -> std::io::Result<()> {
        std::fs::create_dir_all(&self.root)?;
        let text = serde_json::to_string(&draft).map_err(|error| std::io::Error::new(std::io::ErrorKind::InvalidData, error))?;
        crate::doc::write_atomic(&self.file_for(draft.path.as_deref()), text.as_bytes())
    }

    pub fn now_ms() -> u64 {
        SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0)
    }

    pub fn find(&self, path: Option<&Path>) -> Option<Draft> {
        let text = std::fs::read_to_string(self.file_for(path)).ok()?;
        let draft: Draft = serde_json::from_str(&text).ok()?;
        (draft.schema == DRAFT_SCHEMA).then_some(draft)
    }

    /// 丢弃草稿；返回是否确实删除了文件。
    pub fn discard(&self, path: Option<&Path>) -> std::io::Result<bool> {
        match std::fs::remove_file(self.file_for(path)) {
            Ok(()) => Ok(true),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(false),
            Err(error) => Err(error),
        }
    }

    /// 按作者的选择处理草稿。恢复只把文本交回编辑器（仍是未保存状态），
    /// 两种选择都不触碰磁盘上的正文。
    pub fn resolve(&self, path: Option<&Path>, choice: RestoreChoice) -> Result<Option<Draft>, std::io::Error> {
        let draft = self.find(path);
        match choice {
            RestoreChoice::Restore => Ok(draft),
            RestoreChoice::Discard => {
                self.discard(path)?;
                Ok(None)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn draft_keys_are_stable_and_distinct() {
        let a = RecoveryStore::key_for(Some(Path::new("C:/x/paper.ad")));
        assert_eq!(a, RecoveryStore::key_for(Some(Path::new("C:/x/paper.ad"))));
        assert_ne!(a, RecoveryStore::key_for(None));
        assert_eq!(RecoveryStore::key_for(None).len(), 64);
    }
}
