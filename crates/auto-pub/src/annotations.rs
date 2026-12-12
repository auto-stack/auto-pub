//! Private records live outside DocumentState and every publishing request.
use crate::doc::write_atomic;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    fs, io,
    ops::Range,
    path::{Path, PathBuf},
};

fn digest(text: &str) -> String {
    format!("{:x}", Sha256::digest(text.as_bytes()))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Kind {
    Document,
    Comment,
    Highlight,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Filter {
    Open,
    Resolved,
    Lost,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Anchor {
    pub quote: String,
    start: usize,
    left: String,
    right: String,
    source: String,
    lost: bool,
}

fn context(text: &str, range: &Range<usize>) -> (String, String) {
    let before = &text[..range.start];
    let after = &text[range.end..];
    let line_left = before.rsplit('\n').next().unwrap_or_default();
    let line_right = after.split('\n').next().unwrap_or_default();
    let left = line_left
        .chars()
        .rev()
        .take(32)
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
        .collect();
    let right = line_right.chars().take(32).collect();
    (left, right)
}

impl Anchor {
    fn capture(text: &str, range: Range<usize>) -> Result<Self, String> {
        let quote = text
            .get(range.clone())
            .filter(|s| !s.trim().is_empty())
            .ok_or("请选择有效的正文范围")?;
        let (left, right) = context(text, &range);
        Ok(Self {
            quote: quote.into(),
            start: range.start,
            left,
            right,
            source: digest(text),
            lost: false,
        })
    }

    pub fn range(&self) -> Option<Range<usize>> {
        if self.lost {
            return None;
        }
        Some(self.start..self.start.checked_add(self.quote.len())?)
    }

    fn exact(&self, text: &str) -> bool {
        text.get(self.start..)
            .is_some_and(|s| s.starts_with(&self.quote))
    }

    // An unchanged snapshot can restore a deleted quote after undo. For a moved
    // block require a unique match of both the excerpt and its original line.
    fn follow(&mut self, old: Option<&str>, text: &str, hash: &str) {
        if hash == self.source && self.exact(text) {
            self.lost = false;
            return;
        }
        if self.lost {
            return;
        }
        let mut candidates = text.char_indices().filter_map(|(i, _)| {
            if !text[i..].starts_with(&self.quote) {
                return None;
            }
            let range = i..i + self.quote.len();
            let (left, right) = context(text, &range);
            (left == self.left && right == self.right).then_some(range)
        });
        let first = candidates.next();
        if candidates.next().is_some() {
            self.lost = true;
            return;
        }
        // A repeated identical line is not enough evidence for a moved range.
        let mapped = old.filter(|old| self.exact(old)).and_then(|old| {
            let prefix = old
                .bytes()
                .zip(text.bytes())
                .take_while(|(a, b)| a == b)
                .count();
            let suffix = old
                .bytes()
                .rev()
                .zip(text.bytes().rev())
                .take_while(|(a, b)| a == b)
                .count();
            let end = self.start + self.quote.len();
            let left = (end <= prefix).then_some(self.start);
            let right =
                (self.start >= old.len() - suffix).then(|| text.len() - (old.len() - self.start));
            let start = match (left, right) {
                (Some(a), Some(b)) if a != b => return None,
                (Some(i), _) | (_, Some(i)) => i,
                _ => return None,
            };
            let r = start..start + self.quote.len();
            if text.get(r.clone()) != Some(&self.quote) {
                return None;
            }
            Some(r)
        });
        let previously_unique = old.is_none_or(|previous| {
            previous
                .match_indices(&self.quote)
                .filter(|(i, _)| {
                    let (l, r) = context(previous, &(*i..*i + self.quote.len()));
                    l == self.left && r == self.right
                })
                .count()
                == 1
        });
        let resolved = if !previously_unique {
            None
        } else if let Some(found) = first {
            Some(found)
        } else if old.is_some_and(|old| old.matches(&self.quote).count() == 1)
            && text.matches(&self.quote).count() == 1
        {
            mapped
        } else {
            None
        };
        if let Some(range) = resolved {
            self.start = range.start;
            (self.left, self.right) = context(text, &range);
            self.source = hash.to_owned();
        } else {
            self.lost = true;
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Note {
    pub id: u64,
    pub kind: Kind,
    pub body: String,
    pub resolved: bool,
    pub anchor: Option<Anchor>,
}

impl Note {
    pub fn matches(&self, filter: Filter) -> bool {
        let lost = self.anchor.as_ref().is_some_and(|a| a.range().is_none());
        match filter {
            Filter::Open => !lost && !self.resolved,
            Filter::Resolved => !lost && self.resolved,
            Filter::Lost => lost,
        }
    }
}

#[derive(Clone, Default, Serialize, Deserialize)]
struct Archive {
    schema: u8,
    next: u64,
    documents: BTreeMap<String, Vec<Note>>,
}

pub struct Notebook {
    file: PathBuf,
    saved_hash: String,
    previous: Option<Vec<u8>>,
    archive: Archive,
    notes: Vec<Note>,
    pub dirty: bool,
    pub recovered: bool,
}

fn read(path: &Path) -> Result<Option<Vec<u8>>, String> {
    match fs::read(path) {
        Ok(data) => Ok(Some(data)),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e.to_string()),
    }
}

fn parse(bytes: &[u8]) -> Result<Archive, String> {
    let data: Archive = serde_json::from_slice(bytes).map_err(|e| e.to_string())?;
    if data.schema != 1 {
        return Err("笔记版本不匹配，请保留原文件".into());
    }
    Ok(data)
}

impl Notebook {
    /// The directory partitions canonical paths. Within it every external
    /// replacement starts a separate collection, even with the same basename.
    pub fn open(root: &Path, path: &Path, saved: &str) -> Result<Self, String> {
        let canonical = path.canonicalize().map_err(|e| e.to_string())?;
        let key = digest(canonical.to_str().ok_or("无法表示稿件路径")?);
        let file = root.join(format!("{key}.json"));
        let previous = read(&file)?;
        let (archive, recovered) = match previous.as_deref() {
            Some(bytes) if serde_json::from_slice::<serde_json::Value>(bytes).is_ok() => {
                (parse(bytes)?, false)
            }
            _ => match read(&file.with_extension("bak"))? {
                Some(bytes) => (parse(&bytes)?, true),
                None if previous.is_some() => return Err("笔记文件损坏，已保留原件".into()),
                None => (
                    Archive {
                        schema: 1,
                        ..Default::default()
                    },
                    false,
                ),
            },
        };
        let saved_hash = digest(saved);
        let mut notes = archive
            .documents
            .get(&saved_hash)
            .cloned()
            .unwrap_or_default();
        for note in &mut notes {
            if let Some(a) = &mut note.anchor {
                a.follow(None, saved, &saved_hash);
            }
        }
        Ok(Self {
            file,
            saved_hash,
            previous,
            archive,
            notes,
            dirty: recovered,
            recovered,
        })
    }
    pub fn all(&self) -> &[Note] {
        &self.notes
    }
    pub fn get(&self, id: u64) -> Option<&Note> {
        self.notes.iter().find(|n| n.id == id)
    }
    pub fn add(
        &mut self,
        kind: Kind,
        body: &str,
        text: &str,
        range: Option<Range<usize>>,
    ) -> Result<u64, String> {
        let anchor = match kind {
            Kind::Document => None,
            _ => Some(Anchor::capture(text, range.ok_or("请先选中正文")?)?),
        };
        if body.trim().is_empty() && kind != Kind::Highlight {
            return Err("请填写笔记内容".into());
        }
        let id = self.archive.next.checked_add(1).ok_or("笔记编号已满")?;
        self.archive.next = id;
        self.notes.push(Note {
            id,
            kind,
            body: body.into(),
            resolved: false,
            anchor,
        });
        self.dirty = true;
        Ok(id)
    }
    fn edit(&mut self, id: u64) -> Result<&mut Note, String> {
        let n = self
            .notes
            .iter_mut()
            .find(|n| n.id == id)
            .ok_or("找不到笔记")?;
        self.dirty = true;
        Ok(n)
    }
    pub fn update(&mut self, id: u64, body: &str) -> Result<(), String> {
        if body.trim().is_empty() && self.get(id).is_none_or(|n| n.kind != Kind::Highlight) {
            return Err("请填写笔记内容".into());
        }
        self.edit(id)?.body = body.into();
        Ok(())
    }
    pub fn resolve(&mut self, id: u64, done: bool) -> Result<(), String> {
        self.edit(id)?.resolved = done;
        Ok(())
    }
    pub fn remove(&mut self, id: u64) -> Result<(), String> {
        self.edit(id)?;
        self.notes.retain(|n| n.id != id);
        Ok(())
    }
    pub fn reconnect(&mut self, id: u64, text: &str, range: Range<usize>) -> Result<(), String> {
        let anchor = Anchor::capture(text, range)?;
        if self.get(id).is_none_or(|n| n.kind == Kind::Document) {
            return Err("整稿笔记无需重连".into());
        }
        self.edit(id)?.anchor = Some(anchor);
        Ok(())
    }
    pub fn remap(&mut self, old: &str, new: &str) {
        if old == new || self.notes.is_empty() {
            return;
        }
        let hash = digest(new);
        for n in &mut self.notes {
            if let Some(a) = &mut n.anchor {
                a.follow(Some(old), new, &hash);
            }
        }
    }

    /// Only an explicit save of this manuscript may migrate its notes.
    /// Save As opens a new Notebook instead. A failed write leaves dirty edits intact.
    pub fn persist(&mut self, saved: &str) -> Result<(), String> {
        let new_hash = digest(saved);
        if !self.dirty && (new_hash == self.saved_hash || self.notes.is_empty()) {
            return Ok(());
        }
        self.dirty = true;
        if new_hash != self.saved_hash && self.archive.documents.contains_key(&new_hash) {
            return Err("目标版本已有其他笔记，请先保留两份记录".into());
        }
        let parent = self.file.parent().ok_or("无笔记目录")?;
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        let lock = fs::OpenOptions::new()
            .create(true)
            .truncate(false)
            .write(true)
            .open(self.file.with_extension("lock"))
            .map_err(|e| e.to_string())?;
        lock.try_lock().map_err(|_| "笔记正在被另一窗口保存")?;
        if read(&self.file)? != self.previous {
            return Err("磁盘笔记已变化，未覆盖其他窗口的修改".into());
        }
        let mut next = self.archive.clone();
        next.documents.remove(&self.saved_hash);
        if !self.notes.is_empty() {
            next.documents.insert(new_hash.clone(), self.notes.clone());
        }
        let bytes = serde_json::to_vec(&next).map_err(|e| e.to_string())?;
        if let Some(prev) = self.previous.as_ref().filter(|_| !self.recovered) {
            write_atomic(&self.file.with_extension("bak"), prev).map_err(|e| e.to_string())?;
        }
        write_atomic(&self.file, &bytes).map_err(|e| e.to_string())?;
        self.archive = next;
        self.saved_hash = new_hash;
        self.previous = Some(bytes);
        self.dirty = false;
        self.recovered = false;
        Ok(())
    }
}
