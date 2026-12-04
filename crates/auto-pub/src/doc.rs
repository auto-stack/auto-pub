//! 文档状态：源稿文本、磁盘版本、文件名、相对资源根、脏状态。保存采用
//! 同目录临时文件 + 改名的原子替换，并在写入前核对磁盘上的文件是否仍是
//! 打开或上次保存时的版本。本模块不依赖界面。

use sha2::{Digest, Sha256};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

/// 磁盘文件在某一时刻的身份：长度、修改时间与内容散列。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DiskStamp {
    pub len: u64,
    pub mtime: Option<SystemTime>,
    pub hash: String,
}

impl DiskStamp {
    pub fn of(path: &Path) -> std::io::Result<Self> {
        let mut file = std::fs::File::open(path)?;
        let meta = file.metadata()?;
        let mut bytes = Vec::new();
        file.read_to_end(&mut bytes)?;
        Ok(Self::from_bytes(&bytes, meta.modified().ok()))
    }

    pub fn from_bytes(bytes: &[u8], mtime: Option<SystemTime>) -> Self {
        Self { len: bytes.len() as u64, mtime, hash: hex(&Sha256::digest(bytes)) }
    }
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LineEnding {
    Lf,
    Crlf,
    /// 混合换行：原样保留，不做归一化。
    Mixed,
}

impl LineEnding {
    fn detect(text: &str) -> Self {
        let crlf = text.matches("\r\n").count();
        let lf = text.matches('\n').count() - crlf;
        match (crlf, lf) {
            (0, _) => LineEnding::Lf,
            (_, 0) => LineEnding::Crlf,
            _ => LineEnding::Mixed,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DiskStatus {
    /// 未命名稿，没有磁盘版本。
    Unsaved,
    Unchanged,
    Modified(DiskStamp),
    Missing,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Conflict {
    /// 打开后磁盘上的文件被改写。
    Modified(DiskStamp),
    /// 打开后磁盘上的文件被移走或删除。
    Removed,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SaveResult {
    Saved(PathBuf),
    /// 未命名稿需要先另存。
    NeedsPath,
    Conflict(Conflict),
    Failed(String),
}

/// 一份 `.ad` 源稿的工作状态。
#[derive(Clone, Debug)]
pub struct DocumentState {
    pub path: Option<PathBuf>,
    /// 编辑器里的文本（换行归一为 `\n`，CRLF 文件保存时写回 CRLF）。
    pub text: String,
    /// 上次成功保存（或打开时）的文本，用于判定脏状态。
    pub saved_text: Option<String>,
    base: Option<DiskStamp>,
    line_ending: LineEnding,
    /// 测试钩子：置位后所有写入失败，用于验证写入失败不损坏原文件。
    pub fail_writes: bool,
    /// 编辑修订号：每次文本变化加一；换文件（打开/另存）后重新计数。
    pub revision: u64,
}

/// 交给排版会话的结构化编辑快照。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EditSnapshot {
    pub revision: u64,
    pub path: Option<PathBuf>,
    pub resource_root: Option<PathBuf>,
    pub text: String,
}

/// 已提交的文档事件：界面据此更新标题、保存状态，并通知排版会话。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DocumentEvent {
    Edited { revision: u64 },
    Saved { path: PathBuf, revision: u64 },
    /// 打开、另存或切换文件后：文件身份与资源根已变化。
    IdentityChanged { path: Option<PathBuf>, resource_root: Option<PathBuf>, revision: u64 },
}

/// 行号（0 起）转 UTF-16 偏移，供编辑器光标定位；超出末行时取文末。
pub fn offset_of_line(text: &str, line: usize) -> usize {
    text.split_inclusive('\n').take(line).map(|l| l.encode_utf16().count()).sum()
}

/// UTF-16 偏移转行号（0 起）。
pub fn line_of_offset(text: &str, offset: usize) -> usize {
    let mut seen = 0;
    for (index, l) in text.split_inclusive('\n').enumerate() {
        seen += l.encode_utf16().count();
        if offset < seen {
            return index;
        }
    }
    text.split_inclusive('\n').count() - 1
}

impl Default for DocumentState {
    fn default() -> Self {
        Self::new_untitled()
    }
}

impl DocumentState {
    pub fn new_untitled() -> Self {
        Self { path: None, text: String::new(), saved_text: None, base: None, line_ending: LineEnding::Lf, fail_writes: false, revision: 0 }
    }

    pub fn open(path: &Path) -> std::io::Result<Self> {
        let bytes = std::fs::read(path)?;
        let stamp = DiskStamp::of(path)?;
        Ok(Self::from_bytes(path, &bytes, stamp))
    }

    /// 从已有字节构造（测试与恢复路径共用）。
    pub fn from_bytes(path: &Path, bytes: &[u8], stamp: DiskStamp) -> Self {
        let raw = String::from_utf8_lossy(bytes).into_owned();
        let line_ending = LineEnding::detect(&raw);
        let text = match line_ending {
            LineEnding::Crlf => raw.replace("\r\n", "\n"),
            _ => raw,
        };
        Self {
            path: Some(path.to_path_buf()),
            text: text.clone(),
            saved_text: Some(text),
            base: Some(stamp),
            line_ending,
            fail_writes: false,
            revision: 0,
        }
    }

    /// 当前文档路径对应的资源根；未命名稿没有。
    pub fn resource_root(&self) -> Option<PathBuf> {
        self.path.as_ref().and_then(|p| p.parent().map(Path::to_path_buf))
    }

    pub fn display_name(&self) -> String {
        self.path.as_ref().and_then(|p| p.file_name()).map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| "未命名.ad".to_string())
    }

    pub fn is_dirty(&self) -> bool {
        match self.saved_text.as_deref() {
            Some(saved) => saved != self.text,
            // 未命名稿：有内容即未保存。
            None => !self.text.is_empty(),
        }
    }

    pub fn set_text(&mut self, text: &str) {
        if self.text != text {
            self.text = text.to_string();
            self.revision += 1;
        }
    }

    pub fn snapshot(&self) -> EditSnapshot {
        EditSnapshot { revision: self.revision, path: self.path.clone(), resource_root: self.resource_root(), text: self.text.clone() }
    }

    /// 磁盘上的文件相对打开/上次保存时是否变化。
    pub fn disk_status(&self) -> DiskStatus {
        let Some(path) = &self.path else { return DiskStatus::Unsaved };
        let Some(base) = &self.base else { return DiskStatus::Unsaved };
        match DiskStamp::of(path) {
            Ok(stamp) if stamp.hash == base.hash => DiskStatus::Unchanged,
            Ok(stamp) => DiskStatus::Modified(stamp),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => DiskStatus::Missing,
            Err(_) => DiskStatus::Missing,
        }
    }

    fn check_conflict(&self) -> Option<Conflict> {
        match self.disk_status() {
            DiskStatus::Unchanged | DiskStatus::Unsaved => None,
            DiskStatus::Modified(stamp) => Some(Conflict::Modified(stamp)),
            DiskStatus::Missing => Some(Conflict::Removed),
        }
    }

    /// 保存到当前路径。磁盘版本已变化时不写入，返回冲突。
    pub fn save(&mut self) -> SaveResult {
        let Some(path) = self.path.clone() else { return SaveResult::NeedsPath };
        if let Some(conflict) = self.check_conflict() {
            return SaveResult::Conflict(conflict);
        }
        self.write(&path, false)
    }

    /// 作者确认后覆盖磁盘版本：不把外部修改当作冲突，仍走原子替换与回读。
    pub fn force_save(&mut self) -> SaveResult {
        let Some(path) = self.path.clone() else { return SaveResult::NeedsPath };
        self.write(&path, true)
    }

    /// 另存。目标已存在且不允许覆盖时失败；成功后文档身份与资源根切换到新路径。
    pub fn save_as(&mut self, path: &Path, overwrite: bool) -> SaveResult {
        if !overwrite && path.exists() {
            return SaveResult::Failed(format!("{} 已存在", path.display()));
        }
        self.write(path, false)
    }

    fn write(&mut self, path: &Path, force: bool) -> SaveResult {
        if self.fail_writes {
            return SaveResult::Failed("模拟的写入失败".into());
        }
        let disk_text = match self.line_ending {
            LineEnding::Crlf => self.text.replace('\n', "\r\n"),
            _ => self.text.clone(),
        };
        // 写入前最后核对一次：目标此刻的身份必须仍是打开/上次保存时的版本。
        if !force && self.path.as_deref() == Some(path) {
            if let Some(conflict) = self.check_conflict() {
                return SaveResult::Conflict(conflict);
            }
        }
        if let Err(error) = write_atomic(path, disk_text.as_bytes()) {
            return SaveResult::Failed(error.to_string());
        }
        // 写入后回读核对。
        match DiskStamp::of(path) {
            Ok(stamp) if stamp.hash == hex(&Sha256::digest(disk_text.as_bytes())) => {
                let moved = self.path.as_deref() != Some(path);
                self.path = Some(path.to_path_buf());
                self.base = Some(stamp);
                self.saved_text = Some(self.text.clone());
                // 另存换了文件身份：修订号从已保存版本重新计数。
                if moved {
                    self.revision = 0;
                }
                SaveResult::Saved(path.to_path_buf())
            }
            Ok(_) => SaveResult::Failed("写入后回读的内容与预期不一致".into()),
            Err(error) => SaveResult::Failed(format!("写入后无法回读：{error}")),
        }
    }
}

/// 原子写入：同目录临时文件写满并落盘后改名覆盖目标。
pub fn write_atomic(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let parent = path.parent().filter(|p| !p.as_os_str().is_empty()).unwrap_or_else(|| Path::new("."));
    let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| "file".to_string());
    let temp = parent.join(format!(".{name}.autopub-{}.tmp", std::process::id()));
    let result = (|| {
        let mut file = std::fs::File::create(&temp)?;
        file.write_all(bytes)?;
        file.flush()?;
        file.sync_all()?;
        drop(file);
        std::fs::rename(&temp, path)
    })();
    if result.is_err() {
        let _ = std::fs::remove_file(&temp);
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_line_endings() {
        assert_eq!(LineEnding::detect("a\nb\n"), LineEnding::Lf);
        assert_eq!(LineEnding::detect("a\r\nb\r\n"), LineEnding::Crlf);
        assert_eq!(LineEnding::detect("a\r\nb\n"), LineEnding::Mixed);
        assert_eq!(LineEnding::detect(""), LineEnding::Lf);
    }

    #[test]
    fn revisions_restart_when_identity_changes() {
        let dir = tempfile::tempdir().unwrap();
        let a = dir.path().join("a.ad");
        let b = dir.path().join("b.ad");
        let mut doc = DocumentState::new_untitled();
        assert_eq!(doc.revision, 0);
        doc.set_text("# a
");
        doc.set_text("# a
");
        assert_eq!(doc.revision, 1);
        assert!(matches!(doc.save_as(&a, true), SaveResult::Saved(_)));
        assert_eq!((doc.revision, doc.snapshot().resource_root), (0, Some(dir.path().to_path_buf())));
        doc.set_text("# b
");
        assert_eq!(doc.revision, 1);
        assert!(matches!(doc.save(), SaveResult::Saved(_)));
        assert_eq!(doc.revision, 1, "saving in place keeps the revision");
        assert!(matches!(doc.save_as(&b, true), SaveResult::Saved(_)));
        assert_eq!(doc.revision, 0);
        assert_eq!(DocumentState::open(&b).unwrap().revision, 0);
    }

    #[test]
    fn line_offsets_round_trip() {
        let text = "标题
第二行 中文

末行";
        assert_eq!(offset_of_line(text, 0), 0);
        assert_eq!(offset_of_line(text, 1), 3);
        assert_eq!(offset_of_line(text, 2), 10);
        assert_eq!(offset_of_line(text, 9), text.encode_utf16().count());
        for line in 0..4 {
            assert_eq!(line_of_offset(text, offset_of_line(text, line)), line);
        }
        assert_eq!(line_of_offset(text, 4), 1);
    }

    #[test]
    fn untitled_has_no_root_and_needs_path() {
        let mut doc = DocumentState::new_untitled();
        assert_eq!(doc.resource_root(), None);
        assert_eq!(doc.save(), SaveResult::NeedsPath);
        assert!(!doc.is_dirty());
        doc.set_text("# 标题\n");
        assert!(doc.is_dirty());
    }
}
