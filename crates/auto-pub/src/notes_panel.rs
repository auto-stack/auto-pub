//! All user-facing note state stays here. Never feed the note body or
//! decoration runs back to the AutoDown source, recovery or preview model.
use super::*;
use auto_pub::annotations::{Filter, Kind, Notebook};
use std::ops::Range;

#[derive(Debug, Clone)]
pub enum Action {
    Open,
    Show(Filter),
    Begin(Kind),
    Text(String),
    Commit,
    Cancel,
    Retry,
    Edit(u64),
    Visit(u64),
    Resolve(u64, bool),
    Remove(u64),
    ConfirmDelete(u64),
    Reconnect(u64),
}

enum Draft {
    New(Kind, Option<Range<usize>>, u64),
    Existing(u64),
}

#[derive(Default)]
pub(super) struct Panel {
    pub open: bool,
    pub store: Option<Notebook>,
    pub filter: Option<Filter>,
    pub body: String,
    pub status: String,
    pub deleting: Option<u64>,
    draft: Option<Draft>,
    observed: String,
    epoch: u64,
    pub redraw: bool,
    pub painted: Vec<usize>,
}

impl Panel {
    pub fn editing(&self) -> bool {
        self.draft.is_some()
    }
    pub fn dirty(&self) -> bool {
        self.store.as_ref().is_some_and(|book| book.dirty)
    }
    pub fn state(&self) -> Value {
        let entries = self.store.as_ref().map(|s| s.all()).unwrap_or_default();
        json!({"open":self.open,"count":entries.len(),"dirty":self.dirty(),"painted":self.painted.len(),
            "lost":entries.iter().filter(|n|n.matches(Filter::Lost)).count(),
            "resolved":entries.iter().filter(|n|n.resolved).count()})
    }
    fn follow(&mut self, text: &str) {
        if let Some(book) = &mut self.store {
            if self.observed != text {
                book.remap(&self.observed, text);
                self.observed = text.into();
                self.redraw = true;
            }
        }
    }
    fn cancel(&mut self) {
        self.draft = None;
        self.deleting = None;
        self.body.clear();
    }
}

impl App {
    pub(super) fn notes_can_switch(&mut self) -> bool {
        if self.notes.dirty() || (self.notes.editing() && !self.notes.body.is_empty()) {
            self.notes.open = true;
            self.nav_open = true;
            self.workspace_layout = false;
            self.notes.status = "有未保存的笔记，请先重试或完成编辑".into();
            return false;
        }
        true
    }

    pub(super) fn load_notes(&mut self) {
        let open = self.notes.open;
        self.notes = Panel {
            open,
            ..Default::default()
        };
        let Some(path) = self.doc.path.as_deref() else {
            return;
        };
        let args: Vec<_> = std::env::args().collect();
        let root = if args.iter().any(|s| s == "--auto") {
            flag("--out", &args)
                .map(PathBuf::from)
                .map(|dir| dir.join("private"))
        } else {
            dirs::data_local_dir().map(|d| d.join("AutoPub").join("notes-v1"))
        };
        let Some(root) = root else {
            self.notes.status = "无法访问本地笔记目录".into();
            return;
        };
        let saved = self.doc.saved_text.as_deref().unwrap_or(&self.doc.text);
        match Notebook::open(&root, path, saved) {
            Ok(book) => {
                if book.recovered {
                    self.notes.status = "已读取上版备份，请核对后重试保存".into();
                }
                self.notes.store = Some(book);
                self.notes.observed = saved.into();
                self.notes.redraw = true;
            }
            Err(e) => self.notes.status = format!("读取失败，原记录保留。{e}"),
        }
    }

    pub(super) fn persist_notes(&mut self) {
        self.notes.follow(&self.doc.text);
        if let (Some(store), Some(saved)) = (&mut self.notes.store, &self.doc.saved_text) {
            self.notes.status = match store.persist(saved) {
                Ok(()) => "已保存在本机".into(),
                Err(e) => format!("笔记未保存。{e}"),
            };
            self.notes.redraw = true;
        }
    }

    pub(super) fn poll_notes(&mut self) {
        self.notes.follow(&self.doc.text);
        if self.notes.epoch != self.writing.epoch() {
            self.notes.epoch = self.writing.epoch();
            self.notes.painted.clear();
            self.notes.redraw = true;
        }
        if self.notes.redraw && self.writing.visual() {
            self.paint_private_marks();
        }
    }

    fn note_range(&self) -> Option<Range<usize>> {
        let sel = self.writing_selection()?;
        let a = text_byte(&self.doc.text, sel.start)? as usize;
        let b = text_byte(&self.doc.text, sel.end)? as usize;
        (a != b).then_some(a.min(b)..a.max(b))
    }

    pub(super) fn note_action(&mut self, action: Action) {
        self.nav_open = true;
        self.notes.open = true;
        self.notes.follow(&self.doc.text);
        self.age_dirty = true;
        if let Err(e) = self.try_note_action(action) {
            self.notes.status = e;
        }
    }

    fn try_note_action(&mut self, action: Action) -> Result<(), String> {
        use self::Action::*;
        if matches!(action, Open) {
            return Ok(());
        }
        if matches!(action, Retry) {
            if self.notes.store.is_none() {
                self.load_notes();
            } else {
                self.persist_notes();
            }
            return Ok(());
        }
        if let Show(f) = action {
            self.notes.filter = Some(f);
            self.notes.deleting = None;
            return Ok(());
        }
        if matches!(action, Cancel) {
            self.notes.cancel();
            return Ok(());
        }
        if let Text(value) = action {
            self.notes.body = value;
            return Ok(());
        }
        let range = self.note_range().or_else(|| {
            if !matches!(action, Begin(Kind::Highlight | Kind::Comment)) {
                return None;
            }
            let (line, _, length) = self.writing_cursor()?;
            if length != 0 {
                return None;
            }
            let start = text_byte(&self.doc.text, EditorPosition { line, byte: 0 })? as usize;
            let end = start + self.doc.text.get(start..)?.split('\n').next()?.len();
            Some(start..end)
        });
        let book = self
            .notes
            .store
            .as_mut()
            .ok_or("请先保存稿件，再添加私人笔记")?;
        if self.notes.draft.is_some() && !matches!(action, Commit) {
            return Err("请先完成当前笔记".into());
        }
        match action {
            Begin(kind) => {
                let selection = match kind {
                    Kind::Document => None,
                    _ => Some(range.ok_or("请先在正文中选择文字")?),
                };
                self.notes.filter = Some(Filter::Open);
                self.notes.status.clear();
                self.notes.deleting = None;
                if kind != Kind::Highlight {
                    self.notes.draft = Some(Draft::New(kind, selection, self.doc.revision));
                    return Ok(());
                }
                book.add(kind, "", &self.doc.text, selection)?;
            }
            Edit(id) => {
                self.notes.body = book.get(id).ok_or("找不到笔记")?.body.clone();
                self.notes.draft = Some(Draft::Existing(id));
                return Ok(());
            }
            Commit => {
                match self.notes.draft.as_ref().ok_or("请先选定笔记")? {
                    Draft::New(kind, selection, rev) => {
                        if selection.is_some() && *rev != self.doc.revision {
                            return Err("正文已变，请取消后重新选择".into());
                        }
                        book.add(*kind, &self.notes.body, &self.doc.text, selection.clone())?;
                    }
                    Draft::Existing(id) => book.update(*id, &self.notes.body)?,
                }
                self.notes.cancel();
            }
            Visit(id) => {
                let Some(anchor) = &book.get(id).ok_or("找不到笔记")?.anchor else {
                    self.focus_source(0, 0);
                    return Ok(());
                };
                let target = anchor.range().ok_or("原文位置不确定，请选中正文后重连")?;
                if self.doc.text.get(target.clone()) != Some(anchor.quote.as_str()) {
                    return Err("原文已经改变，未自动跳转".into());
                }
                self.narrow_preview = false;
                self.visit_note_range(target);
                return Ok(());
            }
            Resolve(id, value) => book.resolve(id, value)?,
            Reconnect(id) => {
                book.reconnect(id, &self.doc.text, range.ok_or("请先选中新的正文位置")?)?;
                self.notes.filter = Some(if book.get(id).unwrap().resolved {
                    Filter::Resolved
                } else {
                    Filter::Open
                });
            }
            Remove(id) => {
                self.notes.deleting = Some(id);
                return Ok(());
            }
            ConfirmDelete(id) if self.notes.deleting == Some(id) => book.remove(id)?,
            _ => return Ok(()),
        }
        self.notes.deleting = None;
        self.persist_notes();
        Ok(())
    }
}
