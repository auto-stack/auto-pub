//! PLAN-004 AutoPub 应用：把文件工作区（002）、出版会话（003）与原生预览（001）
//! 接到同一个 AutoUI 原生窗口。`--auto --out <dir>` 时由脚本线程驱动同一窗口
//! 并把证据写入 `<dir>/events.jsonl`。

use auto_pub::anchors::{hit_anchor, origin_for_offset, Origin, SourceOrigin};
use auto_pub::preview::PageWindow;
use auto_pub::doc::{line_of_offset, offset_of_line, write_atomic, Conflict, DiskStamp, DocumentState, SaveResult};
use auto_pub::evidence::Evidence;
use auto_pub::outline::Outline;
use auto_pub::presets::{Preset, PresetError, PresetsFile};
use auto_pub::recover::{Draft, RecoveryStore, DRAFT_SCHEMA};
use auto_pub::preview::{Diag, PreviewEvent, PreviewModel, Status};
use auto_pub::wininput;
use auto_ui_runtime::ui::code_editor::{self, EditorInput, EditorKey, EditorModifiers, EditorPosition, EditorRange, NullClipboard};
use auto_ui_runtime::ui::style;
use auto_ui_runtime::ui::view::ScrollMetrics;
use auto_ui_runtime::ui::{Component, View};
use auto_ui_runtime::ui::component::FocusRequest;
#[path = "app_view.rs"]
mod app_view;
#[path = "visual.rs"]
mod visual;
#[path = "web.rs"]
mod web;
#[path = "notes_panel.rs"]
mod notes_panel;
#[path = "app_script.rs"]
mod app_script;
#[cfg(feature = "ui-age")]
#[path = "age_host.rs"]
mod age_host;

use app_script as script;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, atomic::{AtomicU64, Ordering}};
use std::time::{Duration, Instant};

pub const EDITOR_KEY: &str = "autopub-editor";
pub(crate) const SOURCE_EDITOR_LANG: &str = "autodown";
const EXPORT_CANCEL: &str = "autopub-export-cancel";
const EXPORT_SAVE: &str = "autopub-export-save";
const PAGE_GAP: f32 = 24.0;
/// 导航栏的逻辑宽度；其余宽度由 [`Geometry`] 按窗口宽度推算。
const NAV_W: f32 = 248.0;
const DIVIDER_W: f32 = 8.0;
/// 页面两侧留白、页边标记列与间距合计的逻辑像素。
const PAGE_CHROME: f32 = 72.0;
/// 窗口逻辑宽度低于此值时为窄窗口：正文与预览一次只显示一个。
const NARROW_BELOW: f32 = 1024.0;

/// 工作台各栏的逻辑几何（像素）。页面点击、适合宽度和滚轮投递共用它。
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Geometry {
    pub window_w: f32,
    pub narrow: bool,
    pub nav_w: f32,
    pub editor_w: f32,
    pub preview_x: f32,
    pub preview_w: f32,
}
pub(crate) const EDIT_TAIL: &str = "\n\n补记：导出确认之前又改了。\n";
const UNTITLED: &str = "---\ntitle: 未命名\nauthors: \nlang: zh\n---\n\n# 标题 ^sec-intro\n\n正文。\n";

/// 一步滚轮投递后的观测。投递的消息可能延迟若干帧才生效：先等位移出现，
/// 再等位移停稳，然后用实测位移校正每单位的像素数。
#[derive(Clone, Copy, Debug)]
struct ScrollStep {
    units: f32,
    origin: f32,
    since: Instant,
    last: Instant,
    last_y: f32,
    settling: bool,
}

/// 编辑器一次滚轮投递后的观测：等光标矩形变化，再停稳，再决定下一步。
#[derive(Clone, Copy, Debug)]
struct EditorStep {
    last_move: Instant,
    /// 最近一次读到的光标矩形纵坐标；光标不可见时为空。
    last_y: Option<f32>,
    tries: u32,
}

#[derive(Clone, Debug)]
pub enum Msg {
    Tick,
    Note(notes_panel::Action),
    Web(web::Action),
    EditorChanged(u64),
    SwitchEditor,
    Bold,
    Palette,
    InlineStyle(visual::palette::Style),
    Zoom(f32),
    FitWidth,
    Actual,
    PageMove(u32, f32, f32),
    PageClick(u32),
    Scrolled(ScrollMetrics),
    OpenDialog,
    New,
    Save,
    SaveAsDialog,
    ExportStart,
    ExportConfirm,
    ExportClose,
    ExportTab,
    ExportFocused(bool),
    Notice(usize),
    Preset(String),
    SavePresets,
    LayoutToggle,
    DiagToggle,
    DiagPick(usize),
    FindToggle,
    Query(String),
    FindNext,
    OutlinePick(usize),
    Workspace(bool),
    NavToggle,
    NavTab(bool),
    NarrowPane(bool),
    PageStep(i32),
    DividerStart,
    DividerMove(f32),
    DividerStop,
    LayoutField(String, String),
    ToPage,
    ToSource,
    PrevAnchor,
    NextAnchor,
}

/// 提示条上的可选操作。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Action {
    Save,
    SaveAs,
    Overwrite,
    Reload,
    RestoreDraft,
    DiscardDraft,
    NewUnsaved,
    Cancel,
}

#[derive(Clone, Debug)]
struct Notice {
    kind: &'static str,
    text: String,
    choices: Vec<(&'static str, Action)>,
}

/// 导出对话框呈现的检查结果；确认写入前逐项重新核对。
#[derive(Clone, Debug)]
struct ExportCheck {
    doc_revision: u64,
    dirty: bool,
    preset: String,
    display_revision: u64,
    pages: usize,
    pdf_hash: String,
    manifest_hash: String,
    blocked: Option<String>,
    warnings: Vec<String>,
    /// 打开弹窗时的出版检查（名称、结论、依据）。
    checks: Vec<Value>,
}

/// 当前显示版本的 PDF 字节（按导出请求取回）。
#[derive(Clone)]
struct PdfDoc {
    revision: u64,
    bytes: Vec<u8>,
    #[allow(dead_code)]
    hash: String,
}

/// 脚本线程发给界面的命令。
#[derive(Clone, Debug)]
pub enum Cmd {
    Note(notes_panel::Action),
    Web(web::Action),
    Open(PathBuf),
    #[allow(dead_code)]
    New,
    SetText(String),
    Save,
    SaveAs,
    ExportStart,
    ExportConfirm,
    ExportClose,
    Preset(String),
    SavePresets,
    OutlinePick(usize),
    Notice(usize),
    PageClick(u32, f32, f32),
    StalePageClick {
        page: u32,
        x: f32,
        y: f32,
        stale_display_revision: Option<u64>,
        stale_epoch: u64,
    },
    Zoom(f32),
    FitWidth,
    PageStep(i32),
    SetCursor(usize, usize),
    ExtendSelection(Vec<EditorKey>),
    NavToggle,
    NavTab(bool),
    Workspace(bool),
    NarrowPane(bool),
    LayoutField(String, String),
    Reveal(u32, f32),
    DiagPick(usize),
    Diagnostics,
    Find(String),
    FindNext,
    FocusEditor,
    SwitchEditor,
    Exit,
}

/// 脚本线程读取的观测量。
#[derive(Default)]
pub struct Shared {
    pub hwnd: Option<isize>,
    pub dpi: u32,
    pub client: (i32, i32),
    pub sidecar_pid: u32,
    pub pages_loaded: bool,
    pub display_revision: Option<u64>,
    pub page_tags: Vec<(u32, String)>,
    pub pointer: Option<(u32, f32, f32)>,
    pub events: Vec<Value>,
    pub selected: Option<String>,
    pub editor_text: String,
    pub cursor: Option<(usize, usize, usize)>,
    pub ticks: u64,
    pub scroll_y: f32,
    pub scroll_x: f32,
    pub viewport: Option<(f32, f32, f32, f32)>,
    pub moves: u32,
    pub state: Value,
    pub geometry: Option<(f32, f32, f32, f32, f32)>,
}

pub struct App {
    notes: notes_panel::Panel,
    web: web::Panel,
    doc: DocumentState,
    presets: PresetsFile,
    recovery: RecoveryStore,
    pending_draft: Option<Draft>,
    preview: PreviewModel,
    outline: Option<Outline>,
    pdf: Option<PdfDoc>,
    export: Option<ExportCheck>,
    export_save_focused: bool,
    export_focus_request: Option<FocusRequest>,
    export_focus_epoch: Arc<AtomicU64>,
    age_export_focus_target: Option<bool>,
    notice: Option<Notice>,
    pub(crate) zoom: f32,
    fit_width: bool,
    scroll_y: f32,
    scroll_x_holder: f32,
    scroll_target: Option<f32>,
    scroll_step: Option<ScrollStep>,
    scroll_failures: u32,
    scroll_px_per_unit: f32,
    viewport_w: f32,
    pointer: Option<(u32, f32, f32)>,
    pointer_meta: Option<(u64, Option<u64>)>,
    viewport_epoch: u64,
    age_dirty: bool,
    selected: Option<usize>,
    /// 光标所在块在来源映射里的下标；只在显示版本有效时有值。
    caret_block: Option<usize>,
    caret_heading: Option<usize>,
    /// 源稿范围高亮绑定的文档与显示修订。
    range_revision: Option<(u64, u64)>,
    editor_selection: Option<EditorRange>,
    page_index: u32,
    viewport_h: f32,
    workspace_layout: bool,
    nav_open: bool,
    nav_tab_files: bool,
    was_narrow: bool,
    narrow_preview: bool,
    editor_fraction: Option<f32>,
    divider_dragging: bool,
    /// 定位后需要把光标滚进可见区域；组件入口没有编辑器滚动通道（G-01），
    /// 用光标矩形读回位置，向编辑器投递滚轮逼近。
    editor_follow: Option<Instant>,
    editor_step: Option<EditorStep>,
    /// 编辑器滚动偏移的估计值（内容空间像素）。
    editor_offset: Option<f32>,
    /// 版式工作区里正在编辑的字段文本（尚未随方案保存）与各字段的校验错误。
    /// 编辑区下方的诊断抽屉。
    diag_open: bool,
    layout_drafts: std::collections::BTreeMap<String, String>,
    layout_errors: std::collections::BTreeMap<String, String>,
    layout_open: bool,
    diagnostics_open: bool,
    find_open: bool,
    query: String,
    editor_text: String,
    writing: visual::Writing,
    draft_dirty: bool,
    draft_written: Option<Instant>,
    /// 等待源稿快照的定位：显示版本与要补全的记录。
    jump_waiting: Option<(u64, Value)>,
    settled: Option<(u64, Status)>,
    hwnd: Option<isize>,
    dpi: u32,
    evidence: Option<Arc<Evidence>>,
    shared: Arc<Mutex<Shared>>,
    commands: Arc<Mutex<Vec<Cmd>>>,
}

impl std::fmt::Debug for App {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("App").field("zoom", &self.zoom).finish()
    }
}

/// 诊断用：`AUTOPUB_UI_OFF=strip,gate,marker` 关掉相应的界面片段，定位视图树的改动来源。
pub(crate) fn ui_off(name: &str) -> bool {
    std::env::var("AUTOPUB_UI_OFF").map(|v| v.split(',').any(|part| part == name)).unwrap_or(false)
}

pub(crate) fn btn(label: &str, msg: Msg) -> View<Msg> {
    View::button_styled(label.to_string(), msg, "text-neutral-900")
}

pub(crate) fn text(value: impl Into<String>, style: &str) -> View<Msg> {
    View::text_styled(value.into(), style)
}

fn params_of(preset: &Preset) -> Value {
    json!(preset.params)
}

fn sha256_hex(bytes: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    Sha256::digest(bytes).iter().map(|b| format!("{b:02x}")).collect()
}

fn verify_export_images(source: Option<&Path>, manifest: &Value) -> Result<(), String> {
    let Some(images) = manifest["images"].as_array().filter(|images| !images.is_empty()) else {
        return Ok(());
    };
    let root = source.and_then(Path::parent).and_then(|path| path.canonicalize().ok())
        .ok_or("无法核对稿件资源所在目录")?;
    for image in images {
        let name = image["name"].as_str().ok_or("出版清单缺少图片路径")?;
        let expected = image["sha256"].as_str().ok_or("出版清单缺少图片散列")?;
        if name.split('/').any(|part| part.is_empty() || matches!(part, "." | "..") || part.contains(['\\', ':', '\0'])) {
            return Err(format!("出版清单中的图片路径无效：{name}"));
        }
        let actual = root.join(name).canonicalize().ok()
            .filter(|path| path.starts_with(&root) && path.is_file())
            .and_then(|path| DiskStamp::of(&path).ok());
        if !actual.is_some_and(|stamp| stamp.hash == expected) {
            return Err(format!("图片已变化：{name}。请重新排版后再导出"));
        }
    }
    Ok(())
}

/// 诊断消息里点名的东西：`unknown node: X`、`Image not found: X`、
/// `duplicated bibliography key: X` 等冒号后的最后一个词。
fn diagnostic_token(message: &str) -> Option<String> {
    let tail = message.rsplit([':', '：']).next()?.trim();
    (!tail.is_empty() && !tail.contains(char::is_whitespace)).then(|| tail.to_string())
}

/// 消息里的块出现号，如 `ref from block-2#5 ...` 里的 `block-2#5`。
fn block_occurrence(message: &str) -> Option<String> {
    let start = message.find("block-")?;
    let tail = &message[start..];
    let end = tail.find(char::is_whitespace).unwrap_or(tail.len());
    Some(tail[..end].to_string())
}

fn editor_position(text: &str, offset: u64) -> Option<EditorPosition> {
    let prefix = text.get(..usize::try_from(offset).ok()?)?;
    Some(EditorPosition {
        line: prefix.bytes().filter(|&byte| byte == b'\n').count(),
        byte: prefix.rsplit('\n').next()?.len(),
    })
}

fn text_byte(text: &str, point: EditorPosition) -> Option<u64> {
    let mut lines = text.split('\n');
    let line_start = lines.by_ref().take(point.line).map(|line| line.len() + 1).sum::<usize>();
    let line = lines.next()?;
    line.is_char_boundary(point.byte).then_some((line_start + point.byte) as u64)
}

fn untitled_path() -> PathBuf {
    let dir = std::env::temp_dir().join("autopub-untitled");
    let _ = std::fs::create_dir_all(&dir);
    dir.join("untitled.ad")
}

/// UTF-16 偏移 →（0 起行号，行内字符数）。
fn line_col(text: &str, utf16: usize) -> (usize, usize) {
    let line = line_of_offset(text, utf16);
    let start = offset_of_line(text, line);
    let units: Vec<u16> = text.encode_utf16().skip(start).take(utf16.saturating_sub(start)).collect();
    let prefix = String::from_utf16_lossy(&units);
    (line, prefix.chars().count())
}

/// （0 起行号，行内字符数）→ UTF-16 偏移。
fn utf16_of(text: &str, line: usize, col: usize) -> usize {
    let line_text = text.split_inclusive('\n').nth(line).unwrap_or("");
    offset_of_line(text, line) + line_text.chars().take(col).map(|c| c.len_utf16()).sum::<usize>()
}

/// 当前稿与快照在同一源范围内是否逐字一致。
fn same_range(current: &str, snapshot: &str, range: &SourceOrigin) -> bool {
    let (start, end) = (range.start.utf8 as usize, range.end.utf8 as usize);
    match (current.get(start..end), snapshot.get(start..end)) {
        (Some(a), Some(b)) => a == b,
        _ => false,
    }
}

impl App {
    fn record(&self, kind: &str, data: Value) {
        if let Some(evidence) = &self.evidence {
            evidence.log(kind, data.clone());
        }
        self.shared.lock().map(|mut s| s.events.push(json!({ "kind": kind, "data": data }))).ok();
    }

    fn notice(&mut self, kind: &'static str, message: impl Into<String>, choices: Vec<(&'static str, Action)>) {
        let notice = Notice { kind, text: message.into(), choices };
        self.record("notice", json!({ "kind": kind, "text": notice.text, "choices": notice.choices.iter().map(|c| c.0).collect::<Vec<_>>() }));
        self.notice = Some(notice);
    }

    pub(crate) fn selected_preset(&self) -> Preset {
        self.presets.selected().cloned().unwrap_or_else(|| self.presets.presets[0].clone())
    }

    pub(crate) fn save_status(&self) -> String {
        match (&self.doc.path, self.doc.is_dirty()) {
            (None, false) => "未保存 · 未命名".into(),
            (None, true) => "未保存的修改 · 未命名".into(),
            (Some(_), false) => "已保存".into(),
            (Some(_), true) => "未保存的修改".into(),
        }
    }

    pub(crate) fn layout_status(&self) -> String {
        let model = &self.preview;
        if model.status == Status::Idle && model.display.is_none() {
            return "未排版".into();
        }
        let stale = if model.display_is_current() || model.display.is_none() {
            String::new()
        } else {
            format!("（显示的是第 {} 版的旧页面）", model.display.as_ref().map_or(0, |d| d.revision))
        };
        format!("第 {} 版 · {:?} · {} 页{}", model.revision, model.status, model.display.as_ref().map_or(0, |d| d.pages.len()), stale)
    }

    fn push_editor_text(&mut self) {
        self.editor_text = self.doc.text.clone();
        self.writing.reset(&self.editor_text);
        if !self.writing.visual() {
            self.sync_source();
        }
    }

    fn load_presets(&mut self, path: &Path) {
        match PresetsFile::load(path) {
            Ok(presets) => {
                self.presets = presets;
            }
            Err(error) => {
                let detail = match &error {
                    PresetError::Corrupt { message, line, column, .. } => format!("第 {line} 行第 {column} 列：{message}"),
                    PresetError::Incompatible { schema, .. } => format!("schema 版本 {schema} 高于本应用支持的版本"),
                    PresetError::InvalidParams { id, message } => format!("方案 {id} 的参数不合法：{message}"),
                    PresetError::Io(message) => message.clone(),
                };
                let raw = match &error {
                    PresetError::Corrupt { raw, .. } | PresetError::Incompatible { raw, .. } => Some(raw.clone()),
                    _ => None,
                };
                self.record("presets.error", json!({ "file": PresetsFile::path_for(path), "detail": detail, "raw": raw }));
                self.presets = PresetsFile::defaults();
                self.notice("presets", format!("版式方案文件无法读取，已改用内置默认方案；原文件保持不变。{detail}"), vec![("知道了", Action::Cancel)]);
            }
        }
    }

    fn load_document(&mut self, path: &Path) {
        if !self.notes_can_switch() { return; }
        match DocumentState::open(path) {
            Err(error) => self.notice("error", format!("无法打开 {}：{error}", path.display()), vec![("取消", Action::Cancel)]),
            Ok(doc) => {
                self.notice = None;
                self.doc = doc;
                self.load_notes();
                self.web.reset();
                self.push_editor_text();
                self.load_presets(path);
                self.open_preview(path.to_path_buf(), None);
                self.selected = None;
                self.export = None;
                self.pdf = None;
                self.draft_dirty = false;
                self.pending_draft = None;
                self.record("doc.opened", json!({ "path": path, "resourceRoot": self.doc.resource_root(), "chars": self.doc.text.chars().count(), "preset": self.presets.selected }));
                if let Some(draft) = self.recovery.find(Some(path)) {
                    if draft.text != self.doc.text {
                        let updated = draft.updated_ms;
                        self.pending_draft = Some(draft);
                        self.notice(
                            "recovery",
                            format!("发现上次异常退出时未保存的修改（草稿时间戳 {updated}）。磁盘上是已保存的版本；恢复后仍是未保存状态。"),
                            vec![("恢复未保存的修改", Action::RestoreDraft), ("丢弃草稿", Action::DiscardDraft)],
                        );
                    } else {
                        let _ = self.recovery.discard(Some(path));
                    }
                }
            }
        }
    }

    fn open_preview(&mut self, path: PathBuf, source: Option<String>) {
        let preset = self.selected_preset();
        self.outline = None;
        self.jump_waiting = None;
        self.settled = None;
        self.preview.open(path, source, None, &preset.template, params_of(&preset));
        self.preview.edit(&self.doc.text);
        self.preview.flush_edit();
    }

    fn new_document(&mut self) {
        if !self.notes_can_switch() { return; }
        self.doc = DocumentState::new_untitled();
        self.load_notes();
        self.web.reset();
        self.doc.set_text(UNTITLED);
        self.push_editor_text();
        self.presets = PresetsFile::defaults();
        self.pending_draft = None;
        self.notice = None;
        self.export = None;
        self.pdf = None;
        self.selected = None;
        self.draft_dirty = false;
        self.open_preview(untitled_path(), None);
        self.record("doc.new", json!({ "chars": self.editor_text.chars().count() }));
    }

    fn save(&mut self) {
        match self.doc.save() {
            SaveResult::Saved(path) => {
                self.persist_notes();
                let _ = self.recovery.discard(Some(&path));
                self.draft_dirty = false;
                self.notice = None;
                self.record("doc.saved", json!({ "path": path, "bytes": std::fs::metadata(&path).map(|m| m.len()).unwrap_or(0), "docRevision": self.doc.revision }));
            }
            SaveResult::NeedsPath => self.save_as(),
            SaveResult::Conflict(Conflict::Modified(stamp)) => {
                let modified = stamp.mtime.map(|t| format!("{t:?}")).unwrap_or_else(|| "未知".into());
                self.notice(
                    "conflict",
                    format!("磁盘上的文件在打开或上次保存之后被改写（修改时间 {modified}）。直接保存会覆盖磁盘上的版本；取消则两边都保留。"),
                    vec![("另存…", Action::SaveAs), ("覆盖磁盘版本", Action::Overwrite), ("重新载入磁盘版本", Action::Reload), ("取消", Action::Cancel)],
                );
            }
            SaveResult::Conflict(Conflict::Removed) => self.notice(
                "conflict",
                "磁盘上的文件已被移走或删除。可以另存到新位置；取消则编辑内容继续保留。",
                vec![("另存…", Action::SaveAs), ("取消", Action::Cancel)],
            ),
            SaveResult::Failed(message) => {
                self.notice("error", format!("保存失败：{message}。编辑内容仍在编辑器里。"), vec![("另存…", Action::SaveAs), ("取消", Action::Cancel)]);
            }
        }
    }

    fn save_as(&mut self) {
        if !self.notes_can_switch() { return; }
        let name = self.doc.display_name();
        let answer = run_save_dialog(&name);
        self.record("dialog", json!({ "kind": "save_as", "path": answer, "cancelled": answer.is_empty() }));
        if answer.is_empty() {
            return;
        }
        let path = PathBuf::from(&answer);
        let from = self.doc.path.clone();
        match self.doc.save_as(&path, true) {
            SaveResult::Saved(path) => {
                if from.as_ref() == Some(&path) { self.persist_notes(); } else { self.load_notes(); }
                if let Some(old) = &from {
                    let _ = self.recovery.discard(Some(old));
                }
                let _ = self.recovery.discard(Some(&path));
                self.draft_dirty = false;
                self.notice = None;
                self.load_presets(&path);
                self.open_preview(path.clone(), None);
                self.record("doc.save_as", json!({ "from": from, "to": path, "resourceRoot": self.doc.resource_root(), "preset": self.presets.selected }));
            }
            SaveResult::Failed(message) => self.notice("error", format!("另存失败：{message}"), vec![("取消", Action::Cancel)]),
            _ => {}
        }
    }

    fn switch_preset(&mut self, id: &str) {
        if !self.presets.select(id) {
            return;
        }
        let preset = self.selected_preset();
        // 弹窗确认的是打开时的方案：切方案让这次确认失效，关闭并提示重开。
        if self.export.is_some() {
            self.export_stop("版式方案已切换".into());
        }
        self.layout_drafts.clear();
        self.layout_errors.clear();
        self.preview.set_preset(&preset.template, params_of(&preset), Some(&self.doc.text));
        self.record("preset.switch", json!({ "id": id, "name": preset.name, "params": preset.params, "docRevision": self.doc.revision, "dirty": self.doc.is_dirty() }));
    }

    /// 版式工作区的字段：合法时写入当前方案的显式参数并重排；非法时就地提示，
    /// 不发起排版。留空表示沿用模板默认值。
    fn set_layout_field(&mut self, key: &str, value: &str) {
        let Some(index) = self.presets.presets.iter().position(|p| p.id == self.presets.selected) else { return };
        let template = self.presets.presets[index].template.clone();
        let before = params_of(&self.presets.presets[index]).to_string();
        let mut params = self.presets.presets[index].params.clone();
        let trimmed = value.trim();
        if trimmed.is_empty() {
            params.remove(key);
        } else {
            params.insert(key.to_string(), trimmed.to_string());
        }
        let verdict = auto_pub::presets::validate_params(&params, &template);
        match &verdict {
            Ok(()) => {
                self.layout_errors.remove(key);
                if trimmed.is_empty() {
                    self.layout_drafts.remove(key);
                } else {
                    self.layout_drafts.insert(key.to_string(), trimmed.to_string());
                }
                self.presets.presets[index].params = params.clone();
                self.export = None;
                let changed = before != params_of(&self.presets.presets[index]).to_string();
                // 正文不变也要带上源稿，才会产生新版本的排版。
                self.preview.set_preset(&template, json!(params), Some(&self.doc.text));
                self.record("layout.field", json!({ "key": key, "value": trimmed, "valid": true, "changed": changed, "params": params, "preset": self.presets.selected,
                    "docRevision": self.doc.revision, "dirty": self.doc.is_dirty(), "layoutRevisionBefore": self.preview.revision }));
            }
            Err(message) => {
                self.layout_drafts.insert(key.to_string(), value.to_string());
                self.layout_errors.insert(key.to_string(), message.clone());
                self.record("layout.field", json!({ "key": key, "value": trimmed, "valid": false, "message": message, "params": self.presets.presets[index].params, "layoutRevision": self.preview.revision }));
            }
        }
    }

    fn save_presets(&mut self) {
        let Some(path) = self.doc.path.clone() else {
            self.notice("presets", "未命名的稿件没有方案文件；另存后再保存方案。", vec![("取消", Action::Cancel)]);
            return;
        };
        match self.presets.save(&path) {
            Ok(()) => {
                self.notice = None;
                self.record("presets.saved", json!({ "file": PresetsFile::path_for(&path), "selected": self.presets.selected }));
            }
            Err(error) => self.notice("presets", format!("方案保存失败：{error:?}"), vec![("取消", Action::Cancel)]),
        }
    }

    fn set_selected(&mut self, index: usize) {
        let Some(origin) = self.preview.origins().get(index).cloned() else { return };
        self.selected = Some(index);
        self.reveal(origin.page, origin.y);
    }

    fn reveal(&mut self, page: u32, y_pt: f32) {
        let top: f32 = self.preview.display.iter().flat_map(|d| &d.pages)
            .take_while(|p| p.number != page).map(|p| p.height * self.zoom + PAGE_GAP).sum();
        let end = self.preview.display.as_ref().map(|d| d.pages.iter()
            .map(|p| p.height * self.zoom + PAGE_GAP).sum::<f32>() + PAGE_GAP).unwrap_or(0.);
        let target = (top + (y_pt * self.zoom - 160.0).max(0.0)).min((end-self.viewport_h).max(0.));
        self.scroll_target = Some(target);
        self.scroll_step = None;
        self.scroll_failures = 0;
        self.record("scroll.request", json!({ "page": page, "yPt": y_pt, "zoom": self.zoom, "target": target, "from": self.scroll_y }));
    }

    fn page_geometry(&self, number: u32) -> (f32, f32) {
        self.preview.display.as_ref().and_then(|d| d.page(number)).map(|p| (p.width, p.height)).unwrap_or((595.28, 841.89))
    }

    fn move_selection(&mut self, step: i32) {
        let total = self.preview.origins().len();
        if total == 0 {
            return;
        }
        let current = self.selected.map_or(if step > 0 { total - 1 } else { 0 }, |i| i);
        let next = (current as i32 + step).rem_euclid(total as i32) as usize;
        self.set_selected(next);
        let origin = &self.preview.origins()[next];
        self.record(
            "select.keyboard",
            json!({ "key": origin.key, "node": origin.node, "occurrence": origin.occurrence, "page": origin.page, "anchorPt": [origin.x, origin.y],
                "displayRevision": self.preview.display.as_ref().map(|d| d.revision) }),
        );
    }

    /// 页面 → 源稿：先取显示版本对应的源稿快照，再核对当前稿同一范围是否未变。
    fn jump_from_page(&mut self, index: usize, path: &str) {
        let Some(origin) = self.preview.origins().get(index).cloned() else { return };
        let Some(range) = origin.origin.clone().filter(|range| self.is_document_range(range)) else {
            self.clear_range();
            self.selected = None;
            return;
        };
        let Some(display_revision) = self.preview.display.as_ref().map(|d| d.revision) else { return };
        self.selected = Some(index);
        let base = json!({ "path": path, "key": origin.key, "node": origin.node, "occurrence": origin.occurrence, "page": origin.page, "sourceStart": range.start });
        match self.preview.snapshot_text(display_revision) {
            Some(snapshot) => self.finish_jump(&range, &snapshot, display_revision, base),
            None => {
                self.jump_waiting = Some((display_revision, base));
                if !self.preview.request_snapshot(display_revision) {
                    self.notice("error", "无法取得该页对应的源稿快照。", vec![("取消", Action::Cancel)]);
                }
            }
        }
    }

    fn finish_jump(&mut self, range: &SourceOrigin, snapshot: &str, display_revision: u64, mut base: Value) {
        let consistent = same_range(&self.doc.text, snapshot, range);
        base["consistent"] = json!(consistent);
        base["displayRevision"] = json!(display_revision);
        base["docRevision"] = json!(self.doc.revision);
        base["displayIsCurrent"] = json!(self.preview.display_is_current());
        if consistent {
            let (line, col) = line_col(&self.doc.text, range.start.utf16 as usize);
            let line = line.min(self.doc.text.split_inclusive('\n').count().saturating_sub(1));
            self.focus_source(line, col);
            base["range"] = self.show_range(range);
            base["line0"] = json!(line);
            base["cursor"] = json!(self.writing_cursor());
            self.notice = None;
        } else {
            let snapshot_line = line_col(snapshot, (range.start.utf16 as usize).min(snapshot.encode_utf16().count())).0;
            base["snapshotLine0"] = json!(snapshot_line);
            self.notice(
                "stale",
                format!("这一页属于第 {display_revision} 版的旧页面，对应源稿第 {} 行；当前稿在这一块已经变化，未能定位。等当前版排版完成后请按新页面定位。", snapshot_line + 1),
                vec![("知道了", Action::Cancel)],
            );
        }
        self.record("jump.source", base);
    }

    /// 页面 → 源稿。范围着色独立于查找，绑定当前文档和预览版本。
    fn show_range(&mut self, range: &SourceOrigin) -> Value {
        self.clear_range();
        let text = &self.doc.text;
        let piece = text.get(range.start.utf8 as usize..range.end.utf8 as usize).unwrap_or("");
        let first = piece.lines().next().unwrap_or("").trim();
        let start = editor_position(text, range.start.utf8);
        let end = editor_position(text, range.end.utf8);
        if let (Some(start), Some(end), Some(revision)) = (start, end, self.current_display_revision()) {
            if !self.writing.visual() && code_editor::code_editor_set_range_highlight(EDITOR_KEY, Some(EditorRange { start, end })) {
                self.range_revision = Some((self.doc.revision, revision));
            }
        }
        let point = |position: EditorPosition| [position.line, position.byte];
        json!({ "start": start.map(point), "end": end.map(point), "firstLine": first,
            "highlight": self.range_revision.is_some(), "displayIsCurrent": self.preview.display_is_current() })
    }

    fn clear_range(&mut self) {
        if let Some((doc, display)) = self.range_revision.take() {
            code_editor::code_editor_set_range_highlight(EDITOR_KEY, None);
            self.record("link.cleared", json!({ "kind": "range", "rangeDocRevision": doc, "rangeDisplayRevision": display, "docRevision": self.doc.revision,
                "displayRevision": self.preview.display.as_ref().map(|d| d.revision), "displayIsCurrent": self.preview.display_is_current() }));
        }
    }

    fn current_display_revision(&self) -> Option<u64> {
        self.preview.display.as_ref().filter(|_| self.preview.display_is_current()).map(|display| display.revision)
    }

    /// 定位后让编辑器把光标滚到可见区域。
    fn follow_caret(&mut self) {
        self.editor_follow = Some(Instant::now());
        self.editor_step = None;
    }

    fn drive_editor_scroll(&mut self) {
        if self.writing.visual() {
            self.drive_visual_jump();
            return;
        }
        let Some(started) = self.editor_follow else { return };
        // 等设置光标后的那一帧布局。
        if self.editor_step.is_none() && started.elapsed() < Duration::from_millis(120) {
            return;
        }
        let Some((rect, target)) = code_editor::code_editor_with(EDITOR_KEY, |core| (core.caret_rect(), core.caret_offset_y())) else { return };
        let Some(target) = target else { return };
        let geometry = self.geometry();
        let window_h = style::theme::window_height().max(200.0);
        let (low, high) = (80.0, (window_h - 220.0).max(160.0));
        // 光标矩形只在光标可见时有值；可见时顺带得到编辑器的滚动偏移。
        if let Some(rect) = rect {
            self.editor_offset = Some((target - rect.y).max(0.0));
            if (low..=high).contains(&rect.y) {
                self.record("editor.scroll.reached", json!({ "caretY": rect.y, "offset": self.editor_offset, "window": [low, high], "tries": self.editor_step.map_or(0, |s| s.tries) }));
                self.editor_follow = None;
                self.editor_step = None;
                return;
            }
        }
        #[cfg(windows)]
        if let Some(hwnd) = self.hwnd {
            if geometry.editor_w <= 0.0 {
                return;
            }
            let now = Instant::now();
            if let Some(step) = self.editor_step {
                if rect.map(|r| r.y) != step.last_y {
                    self.editor_step = Some(EditorStep { last_move: now, last_y: rect.map(|r| r.y), ..step });
                    return;
                }
                if now.duration_since(step.last_move) < Duration::from_millis(350) {
                    return;
                }
                if step.tries >= 40 {
                    self.record("editor.scroll.failed", json!({ "caretY": rect.map(|r| r.y), "caretOffsetY": target, "offset": self.editor_offset, "window": [low, high], "tries": step.tries }));
                    self.editor_follow = None;
                    self.editor_step = None;
                    return;
                }
            }
            let scale = self.dpi as f32 / 96.0;
            let _ = wininput::post_mouse_move(hwnd, ((geometry.nav_w + geometry.editor_w / 2.0) * scale) as i32, ((window_h / 2.0) * scale) as i32);
            let diff = target - self.editor_offset.unwrap_or(0.0) - (low + high) / 2.0;
            let units = (diff / self.scroll_px_per_unit).clamp(-1200.0, 1200.0);
            wininput::post_wheel(hwnd, -(units.round() as i32));
            // 按投递量预估偏移；光标进入可见区域后用矩形读数校正。
            self.editor_offset = Some((self.editor_offset.unwrap_or(0.0) + units * self.scroll_px_per_unit).max(0.0));
            let tries = self.editor_step.map_or(1, |s| s.tries + 1);
            self.record("editor.scroll.step", json!({ "units": units, "caretY": rect.map(|r| r.y), "caretOffsetY": target, "offset": self.editor_offset, "tries": tries }));
            self.editor_step = Some(EditorStep { last_move: now, last_y: rect.map(|r| r.y), tries });
        }
    }

    /// 光标所在的来源映射下标（源稿 → 页面块）。
    fn caret_block_index(&self, line: usize, col: usize) -> Option<usize> {
        let offset = utf16_of(&self.doc.text, line, col);
        origin_for_offset(self.preview.origins(), offset as u64)
    }

    fn is_document_range(&self, range: &SourceOrigin) -> bool {
        range.kind == "source" && self.preview.source_path.as_deref() == Some(Path::new(&range.file))
    }

    fn linked_block(&self, selection: Option<EditorRange>, line: usize, col: usize) -> Option<usize> {
        if let Some(selection) = selection {
            let start = text_byte(&self.doc.text, selection.start)?;
            let end = text_byte(&self.doc.text, selection.end)?;
            let origins = self.preview.origins();
            let contains = |origin: &Origin| {
                origin.origin.as_ref().is_some_and(|range| {
                    self.is_document_range(range) && range.start.utf8 <= start && end <= range.end.utf8
                })
            };
            return self.selected.filter(|&index| origins.get(index).is_some_and(contains))
                .or_else(|| origins.iter().enumerate().filter(|(_, origin)| contains(origin))
                    .min_by(|(_, left), (_, right)| left.page.cmp(&right.page)
                        .then(left.y.total_cmp(&right.y)).then(left.x.total_cmp(&right.x)))
                    .map(|(index, _)| index));
        }
        self.caret_block_index(line, col)
    }

    /// 工作台几何。窄窗口由 [`App::poll`] 折叠导航栏。
    fn geometry(&self) -> Geometry {
        let window_w = style::theme::window_width().max(320.0);
        let narrow = window_w < NARROW_BELOW;
        let nav_w = if self.nav_open { NAV_W } else { 0.0 };
        let room = window_w - nav_w;
        let (editor_w, preview_w) = if narrow {
            if self.narrow_preview { (0.0, room) } else { (room, 0.0) }
        } else {
            let editor_w = (room * self.editor_fraction.unwrap_or(0.38)).clamp(360.0, (room - 320.0).clamp(360.0, 960.0));
            (editor_w, room - editor_w)
        };
        Geometry { window_w, narrow, nav_w, editor_w, preview_x: nav_w + editor_w, preview_w }
    }

    /// 工具栏显示的当前页：顶端落在视口上部 35% 以内的最后一页。
    fn current_page(&self) -> Option<u32> {
        let display = self.preview.display.as_ref()?;
        if self.viewport_h <= 0.0 {
            return None;
        }
        let threshold = self.scroll_y + self.viewport_h * 0.35;
        let mut top = PAGE_GAP;
        let mut current = None;
        for page in &display.pages {
            if top <= threshold {
                current = Some(page.number);
            }
            top += page.height * self.zoom + PAGE_GAP;
        }
        current
    }

    /// 源稿 → 页面：光标所在块在当前显示版本上的位置。
    fn jump_to_page(&mut self) {
        let Some((line, col, _)) = self.writing_cursor() else { return };
        let offset = utf16_of(&self.doc.text, line, col);
        let selection = self.writing_selection();
        let Some(index) = self.linked_block(selection, line, col)
            .filter(|_| selection.is_none() || self.preview.display_is_current()) else { return };
        self.set_selected(index);
        let origin = &self.preview.origins()[index];
        self.record(
            "jump.page",
            json!({ "cursor": [line, col], "utf16": offset, "key": origin.key, "node": origin.node, "occurrence": origin.occurrence, "page": origin.page,
                "anchorPt": [origin.x, origin.y], "displayRevision": self.preview.display.as_ref().map(|d| d.revision), "displayIsCurrent": self.preview.display_is_current() }),
        );
    }

    /// 大纲 → 源稿光标，并把页面滚到该标题。
    fn outline_pick(&mut self, index: usize) {
        let Some(outline) = self.outline.clone() else { return };
        let Some(heading) = outline.headings.get(index).cloned() else { return };
        let located = outline.locate(&heading, &self.doc.text);
        let (line, col) = line_col(&self.doc.text, located.range.start);
        self.focus_source(line, col);
        let origins = self.preview.origins().to_vec();
        let page = origins.iter().position(|o| o.node == heading.id).map(|i| (i, origins[i].page, origins[i].y));
        if let Some((i, page, y)) = page {
            self.selected = Some(i);
            self.reveal(page, y);
        }
        self.record(
            "outline.jump",
            json!({ "id": heading.id, "text": heading.text, "line0": line, "col": col, "cursor": self.writing_cursor(),
                "page": page.map(|p| p.1), "outlineRevision": outline.revision, "docRevision": self.doc.revision }),
        );
    }

    fn page_click(&mut self, page: u32, path: &str) {
        let Some((_, x, y)) = self.pointer.filter(|(p, _, _)| *p == page) else { return };
        let (event_epoch, event_rev) = self
            .pointer_meta
            .unwrap_or((self.viewport_epoch, self.preview.display.as_ref().map(|d| d.revision)));
        self.page_click_with_binding(page, x, y, event_epoch, event_rev, path);
    }

    fn page_click_with_binding(
        &mut self,
        page: u32,
        x: f32,
        y: f32,
        event_epoch: u64,
        event_display_rev: Option<u64>,
        path: &str,
    ) {
        let current_rev = self.preview.display.as_ref().map(|d| d.revision);
        if let Err(reason) = validate_frame_binding(event_epoch, event_display_rev, self.viewport_epoch, current_rev) {
            self.record(
                "stale_frame.rejected",
                json!({
                    "path": path,
                    "reason": reason,
                    "page": page,
                    "pt": [x, y],
                    "eventEpoch": event_epoch,
                    "currentEpoch": self.viewport_epoch,
                    "eventDisplayRevision": event_display_rev,
                    "currentDisplayRevision": current_rev,
                }),
            );
            return;
        }
        let origins = self.preview.origins().to_vec();
        let Some((index, dy)) = hit_anchor(&origins, page, x, y) else {
            self.record("hit.miss", json!({ "path": path, "page": page, "pt": [x, y] }));
            return;
        };
        let origin = &origins[index];
        self.record(
            "hit",
            json!({ "path": path, "page": page, "pt": [x, y], "dy": dy, "key": origin.key, "node": origin.node, "occurrence": origin.occurrence, "anchorPt": [origin.x, origin.y],
                "displayRevision": current_rev, "viewportEpoch": self.viewport_epoch }),
        );
        self.jump_from_page(index, path);
    }

    /// 诊断 → 源稿：出版层的诊断不带源位置，只有消息里的线索。先在当前稿里找
    /// 消息点名的东西（未知节点名、缺失的图片路径、重复的文献键），找不到再按
    /// 消息里的块出现号去旧页面的来源映射里找。返回是否定位到了当前稿。
    /// 诊断的级别：出版层不带级别字段，按代码前缀判定。
    fn diag_level(diag: &Diag) -> &'static str {
        match diag.code.chars().next() {
            Some('E') => "error",
            Some('W') => "warning",
            _ => "info",
        }
    }

    /// 诊断的文字：错误在 `message`，警告多数在 `detail`；带具体对象时附在后面。
    fn diag_text(diag: &Diag) -> String {
        let body = if !diag.message.is_empty() {
            diag.message.clone()
        } else {
            diag.detail.as_str().unwrap_or(&diag.code).to_string()
        };
        match &diag.key {
            Some(key) => format!("{body}（{key}）"),
            None => body,
        }
    }

    /// 诊断 → 源稿的可靠位置。出版层诊断不带源位置（上游观察 O-04）：先在当前稿里
    /// 找消息点名的东西（未知节点名、缺失的图片路径、重复的文献键），找不到再按
    /// 消息里的块出现号去旧页面的来源映射里找。都不可靠时返回原因，不编造行号。
    fn diagnostic_target(&self, diag: &Diag) -> Result<(&'static str, (usize, usize)), String> {
        let message = Self::diag_text(diag);
        if let Some(key) = &diag.key {
            if let Some((byte, _)) = self.doc.text.match_indices(key.as_str()).next() {
                let utf16 = self.doc.text[..byte].encode_utf16().count();
                return Ok(("key", line_col(&self.doc.text, utf16)));
            }
        }
        if let Some(token) = diagnostic_token(&message) {
            if let Some((byte, _)) = self.doc.text.match_indices(&token).next() {
                let utf16 = self.doc.text[..byte].encode_utf16().count();
                return Ok(("token", line_col(&self.doc.text, utf16)));
            }
        }
        if let Some(occurrence) = block_occurrence(&message) {
            let origins = self.preview.origins();
            if let Some(range) = origins.iter().find(|o| o.occurrence == occurrence || occurrence.ends_with(&o.occurrence)).and_then(|o| o.origin.clone()) {
                let snapshot = self.preview.display.as_ref().and_then(|d| self.preview.peek_snapshot_text(d.revision));
                if let Some(snapshot) = snapshot {
                    if same_range(&self.doc.text, &snapshot, &range) {
                        return Ok(("block", line_col(&self.doc.text, range.start.utf16 as usize)));
                    }
                }
            }
        }
        Err("诊断不带源位置，消息里也没有能在当前稿里找到的名字".into())
    }

    fn locate_diagnostic(&mut self, index: usize) {
        let Some(diag) = self.preview.diagnostics.get(index).cloned() else { return };
        let target = self.diagnostic_target(&diag);
        let (how, line) = match &target {
            Ok((how, line)) => {
                self.focus_source(line.0, line.1);
                (*how, Some(*line))
            }
            Err(_) => ("none", None),
        };
        self.record("diag.locate", json!({ "index": index, "code": diag.code, "text": Self::diag_text(&diag), "level": Self::diag_level(&diag), "how": how, "line0": line.map(|l| l.0),
            "reason": target.err(), "cursor": self.writing_cursor(), "located": line.is_some() }));
    }

    /// 当前修订能否导出：按钮与快捷键共用。不能时给出原因。
    fn export_blocker(&self) -> Option<String> {
        match self.preview.display.as_ref() {
            None => Some("还没有成功排版的结果".into()),
            Some(display) if !self.preview.display_is_current() => {
                Some(format!("当前稿没有成功排版（{:?}），显示的是第 {} 版的旧页面", self.preview.status, display.revision))
            }
            Some(_) => None,
        }
    }

    fn export_json(&self) -> Value {
        match &self.export {
            None => Value::Null,
            Some(check) => json!({ "docRevision": check.doc_revision, "dirty": check.dirty, "preset": check.preset, "displayRevision": check.display_revision,
                "blocked": check.blocked, "pdfHash": check.pdf_hash, "manifestHash": check.manifest_hash, "pages": check.pages, "warnings": check.warnings, "checks": check.checks,
                "pdfReady": self.pdf.as_ref().map(|p| p.revision) == Some(check.display_revision), "saveFocused": self.export_save_focused,
                "thumbReady": self.pdf.as_ref().map(|p| p.revision) == Some(check.display_revision) && self.preview.page(1).is_some() }),
        }
    }

    fn export_ready(&self) -> bool {
        self.export.as_ref().is_some_and(|check| {
            check.blocked.is_none() && self.pdf.as_ref().map(|pdf| pdf.revision) == Some(check.display_revision)
        })
    }

    fn focus_export(&mut self, save: bool) {
        let target = if save { EXPORT_SAVE } else { EXPORT_CANCEL };
        let epoch = self.export_focus_epoch.fetch_add(1, Ordering::Relaxed) + 1;
        self.export_focus_request = Some(FocusRequest::new(target.to_owned(), self.export_focus_epoch.clone(), epoch));
        self.age_export_focus_target = Some(save);
    }

    fn close_export(&mut self) {
        self.export = None;
        self.export_save_focused = false;
        self.export_focus_request = None;
        self.age_export_focus_target = None;
        self.export_focus_epoch.fetch_add(1, Ordering::Relaxed);
    }

    pub(crate) fn is_export_open(&self) -> bool {
        self.export.is_some()
    }

    pub(crate) fn is_export_save_focused(&self) -> bool {
        self.export_save_focused
    }

    pub(crate) fn take_age_export_focus_target(&mut self) -> Option<bool> {
        self.age_export_focus_target.take()
    }

    pub(crate) fn take_age_dirty(&mut self) -> bool {
        std::mem::take(&mut self.age_dirty)
    }

    pub(crate) fn on_viewport_geometry_changed(&mut self, width: f32, _height: f32) {
        self.viewport_epoch += 1;
        self.age_dirty = true;
        if self.fit_width {
            let nav_w = if self.nav_open { NAV_W } else { 0.0 };
            let narrow = width < NARROW_BELOW;
            let room = (width - nav_w).max(320.0);
            let preview_w = if narrow {
                if self.narrow_preview { room } else { 0.0 }
            } else {
                let editor_w = (room * self.editor_fraction.unwrap_or(0.38)).clamp(360.0, (room - 320.0).clamp(360.0, 960.0));
                room - editor_w
            };
            if preview_w > PAGE_CHROME {
                let (w, _) = self.page_geometry(1);
                self.zoom = ((preview_w - PAGE_CHROME) / w).clamp(0.1, 4.0);
            }
        }
    }

    pub(crate) fn shutdown_preview(&mut self) {
        self.preview.shutdown();
    }

    fn export_start(&mut self) {
        let Some(display) = self.preview.display.as_ref().map(|d| (d.revision, d.pages.len(), d.pdf_hash.clone(), d.manifest_hash.clone())) else {
            self.export = None;
            self.notice("export", "还没有成功排版的结果，暂不能导出。", vec![("取消", Action::Cancel)]);
            return;
        };
        let (display_revision, pages, pdf_hash, manifest_hash) = display;
        let blocked = (!self.preview.display_is_current())
            .then(|| format!("当前稿没有成功排版（{:?}），显示的是第 {display_revision} 版的旧页面", self.preview.status));
        let warnings = self.preview.diagnostics.iter().filter(|d| !d.is_error()).map(|d| d.text()).collect();
        let checks = self.publish_checks();
        self.export = Some(ExportCheck {
            doc_revision: self.doc.revision,
            dirty: self.doc.is_dirty(),
            preset: self.presets.selected.clone(),
            display_revision,
            pages,
            pdf_hash,
            manifest_hash,
            blocked,
            warnings,
            checks,
        });
        if self.pdf.as_ref().map(|p| p.revision) != Some(display_revision) {
            self.pdf = None;
            self.preview.request_pdf();
        }
        self.notice = None;
        self.export_save_focused = false;
        self.focus_export(false);
        self.record("export.opened", self.export_json());
    }

    /// 弹窗里的出版检查：只用能核实的依据——当前修订的诊断与资源清单。
    /// 引用没有专门的清单，「排版成功且无悬空引用」就是能证明的全部。
    fn publish_checks(&self) -> Vec<Value> {
        let diagnostics = &self.preview.diagnostics;
        let has = |codes: &[&str]| diagnostics.iter().find(|d| codes.contains(&d.code.as_str()));
        let current = self.preview.display_is_current();
        let manifest = self.preview.display.as_ref().filter(|_| current).map(|d| &d.manifest);
        let array = |key: &str| manifest.and_then(|m| m.get(key)).and_then(|v| v.as_array());
        let row = |name: &str, state: &str, detail: String| json!({ "name": name, "state": state, "detail": detail });
        let mut checks = vec![];
        checks.push(match has(&["E_REF_DANGLING", "E_CITE_AMBIGUOUS", "E_BIB_ENTRY"]) {
            Some(d) => row("引用", "blocked", format!("{}：{}", d.code, Self::diag_text(d))),
            None if current => row("引用", "pass", "当前修订排版成功，没有悬空引用".into()),
            None => row("引用", "unknown", "当前修订没有可供核对的排版结果".into()),
        });
        checks.push(match has(&["W_FONT_MISSING"]) {
            Some(d) => row("字体", "warn", Self::diag_text(d)),
            None => match (array("requestedFonts"), array("fontsUsed")) {
                (Some(requested), used) => row("字体", "pass", format!(
                    "请求的 {} 个字族都在 Typst 字体清单里；PDF 实际用到 {} 个",
                    requested.len(),
                    used.map_or(0, |used| used.len()))),
                (None, _) => row("字体", "unknown", "资源清单里没有字体信息".into()),
            },
        });
        checks.push(match has(&["E_RESOURCE_MISSING"]) {
            Some(d) => row("图片", "blocked", Self::diag_text(d)),
            None => match has(&["W_RESOURCE_MISSING", "W_RESOURCE_PATH_ILLEGAL"]) {
                Some(d) => row("图片", "warn", Self::diag_text(d)),
                None => match array("images") {
                    Some(images) if !images.is_empty() => row("图片", "pass", format!("清单记录 {} 个图片，均带内容散列", images.len())),
                    Some(_) => row("图片", "unknown", "稿件没有图片".into()),
                    None => row("图片", "unknown", "资源清单里没有图片信息".into()),
                },
            },
        });
        let others: Vec<String> = diagnostics
            .iter()
            .filter(|d| !d.is_error() && !matches!(d.code.as_str(), "W_FONT_MISSING" | "W_RESOURCE_MISSING" | "W_RESOURCE_PATH_ILLEGAL"))
            .map(|d| format!("{}：{}", d.code, Self::diag_text(d)))
            .collect();
        if !others.is_empty() {
            checks.push(row("其他警告", "warn", others.join("；")));
        }
        checks
    }

    /// 确认写入前重新核对稿件、方案、排版结果与 PDF 字节。
    fn recheck(&self, check: &ExportCheck) -> Result<(), String> {
        if self.doc.revision != check.doc_revision {
            return Err("稿件在确认前被修改".into());
        }
        if self.presets.selected != check.preset {
            return Err("版式方案已切换".into());
        }
        let Some(display) = &self.preview.display else { return Err("排版结果已失效".into()) };
        if display.revision != check.display_revision || display.pdf_hash != check.pdf_hash || display.manifest_hash != check.manifest_hash {
            return Err("排版结果已更新（正文、资源或版式发生变化）".into());
        }
        if !self.preview.display_is_current() {
            return Err("当前稿没有成功排版".into());
        }
        let Some(pdf) = &self.pdf else { return Err("PDF 尚未取回".into()) };
        if pdf.revision != check.display_revision || sha256_hex(&pdf.bytes) != check.pdf_hash {
            return Err("PDF 字节与预览的散列不一致".into());
        }
        verify_export_images(self.preview.source_path.as_deref(), &display.manifest)
    }

    fn export_stop(&mut self, reason: String) {
        self.close_export();
        self.notice("export", format!("导出已停止：{reason}。请重新打开导出并确认。"), vec![("知道了", Action::Cancel)]);
        self.record("export.stopped", json!({ "reason": reason }));
    }

    fn export_confirm(&mut self) {
        let Some(check) = self.export.clone() else { return };
        if let Err(reason) = self.recheck(&check) {
            self.export_stop(reason);
            return;
        }
        let stem = self.doc.path.as_ref().and_then(|p| p.file_stem()).map(|s| s.to_string_lossy().into_owned()).unwrap_or_else(|| "未命名".into());
        let answer = run_save_dialog(&format!("{stem}.pdf"));
        self.record("dialog", json!({ "kind": "export", "path": answer, "cancelled": answer.is_empty() }));
        if answer.is_empty() {
            self.close_export();
            self.record("export.cancelled", json!({}));
            return;
        }
        // 对话框打开期间稿件、方案或排版可能已经变化：写盘前再核对一次。
        if let Err(reason) = self.recheck(&check) {
            self.export_stop(reason);
            return;
        }
        let Some(pdf) = self.pdf.clone() else {
            self.export_stop("PDF 尚未取回".into());
            return;
        };
        let target = PathBuf::from(&answer);
        self.close_export();
        match write_atomic(&target, &pdf.bytes).and_then(|_| DiskStamp::of(&target)) {
            Ok(written) => {
                let ok = written.hash == check.pdf_hash;
                if ok {
                    self.notice = None;
                } else {
                    self.notice("export", "导出文件已写入，但回读的散列与预览不一致。", vec![("知道了", Action::Cancel)]);
                }
                self.record("export.written", json!({ "path": target, "sha256": written.hash, "expected": check.pdf_hash, "bytes": written.len, "ok": ok, "pdfRevision": check.display_revision, "docRevision": check.doc_revision, "preset": check.preset }));
            }
            Err(error) => {
                self.notice("export", format!("导出失败：{error}"), vec![("知道了", Action::Cancel)]);
                self.record("export.failed", json!({ "path": target, "error": error.to_string() }));
            }
        }
    }

    fn choose(&mut self, index: usize) {
        let Some(notice) = self.notice.take() else { return };
        let Some((_, action)) = notice.choices.get(index).copied() else { return };
        self.record("notice.choice", json!({ "kind": notice.kind, "choice": notice.choices.get(index).map(|c| c.0), "index": index }));
        match action {
            Action::Cancel => {}
            Action::Save => self.save(),
            Action::SaveAs => self.save_as(),
            Action::Overwrite => match self.doc.force_save() {
                SaveResult::Saved(path) => {
                    self.persist_notes();
                    let _ = self.recovery.discard(Some(&path));
                    self.draft_dirty = false;
                    self.notice = None;
                    self.record("doc.overwrote", json!({ "path": path, "confirmed": true }));
                }
                SaveResult::Failed(message) => self.notice("error", format!("保存失败：{message}"), vec![("取消", Action::Cancel)]),
                _ => {}
            },
            Action::Reload => {
                let path = self.doc.path.clone();
                if let Some(path) = path {
                    self.load_document(&path);
                    self.record("doc.reloaded", json!({ "path": path, "localEditsDiscarded": true }));
                }
            }
            Action::RestoreDraft => {
                if let Some(draft) = self.pending_draft.take() {
                    self.doc.set_text(&draft.text);
                    self.push_editor_text();
                    self.preview.edit(&draft.text);
                    self.draft_dirty = true;
                    self.notice = None;
                    self.record("draft.restored", json!({ "path": draft.path, "chars": draft.text.chars().count(), "dirty": self.doc.is_dirty() }));
                }
            }
            Action::DiscardDraft => {
                if let Some(draft) = self.pending_draft.take() {
                    let discarded = self.recovery.discard(draft.path.as_deref()).unwrap_or(false);
                    self.notice = None;
                    self.record("draft.discarded", json!({ "path": draft.path, "deleted": discarded }));
                }
            }
            Action::NewUnsaved => {
                let old = self.doc.path.clone();
                if let Some(old) = &old {
                    let _ = self.recovery.discard(Some(old));
                } else {
                    let _ = self.recovery.discard(None);
                }
                self.new_document();
            }
        }
    }

    fn request_outline(&mut self) {
        if self.outline.as_ref().map_or(true, |o| o.revision != self.doc.revision) {
            let text = self.doc.text.clone();
            let revision = self.doc.revision;
            self.preview.request_outline(&text, revision);
        }
    }

    fn handle_event(&mut self, event: PreviewEvent) {
        match event {
            PreviewEvent::Failed { op, error } => {
                // 显示版本换代后，旧版本的页图/快照请求返回过期错误属于正常竞争。
                if op == "snapshot" {
                    self.jump_waiting = None;
                }
                if op == "page" && error.code == "E_PREVIEW_STALE" {
                    return;
                }
                self.record("session.failed", json!({ "op": op, "code": error.code, "message": error.message, "details": error.details }));
            }
            PreviewEvent::Closed { released } => self.record("session.closed", json!({ "released": released, "sidecarPid": self.preview.client.as_ref().map(|c| c.pid) })),
            PreviewEvent::Opened => {
                self.record("session.opened", json!({ "sourcePath": self.preview.source_path, "sidecarPid": self.preview.client.as_ref().map(|c| c.pid),
                    "engine": self.preview.engine, "autoIdentity": self.preview.auto_identity }));
                self.request_outline();
            }
            PreviewEvent::Outline { doc_revision, result } => {
                if doc_revision == self.doc.revision {
                    match Outline::parse(doc_revision, &result) {
                        Ok(outline) => {
                            self.record("outline.ready", json!({ "docRevision": doc_revision, "fallback": outline.fallback, "headings": outline.headings.len() }));
                            self.outline = Some(outline);
                        }
                        Err(error) => self.record("outline.error", json!({ "error": error })),
                    }
                }
            }
            PreviewEvent::Snapshot { revision, source } => {
                if let Some((_waiting, mut base)) = self.jump_waiting.take().filter(|(waiting, _)| *waiting == revision) {
                    let origin = self.selected.and_then(|i| self.preview.origins().get(i).cloned());
                    if let Some(Some(range)) = origin.map(|o| o.origin) {
                        base["snapshotLate"] = json!(true);
                        self.finish_jump(&range, &source, revision, base);
                    }
                }
            }
            PreviewEvent::Pdf { pdf, hash, manifest_hash, revision } => {
                self.record("pdf.ready", json!({ "revision": revision, "hash": hash, "manifestHash": manifest_hash, "bytes": pdf.len() }));
                self.pdf = Some(PdfDoc { revision, bytes: pdf, hash });
            }
            PreviewEvent::State | PreviewEvent::Page { .. } => {}
        }
    }

    fn write_draft(&mut self) {
        if !self.draft_dirty || !self.doc.is_dirty() || self.draft_written.is_some_and(|at| at.elapsed() < Duration::from_millis(1500)) {
            return;
        }
        let path = self.doc.path.clone();
        let disk = path.as_deref().and_then(|p| DiskStamp::of(p).ok());
        let draft = Draft {
            schema: DRAFT_SCHEMA,
            path: path.clone(),
            text: self.doc.text.clone(),
            saved_text: self.doc.saved_text.clone(),
            disk: disk.as_ref().map(Into::into),
            updated_ms: RecoveryStore::now_ms(),
        };
        match self.recovery.write(&draft) {
            Ok(()) => {
                self.draft_dirty = false;
                self.draft_written = Some(Instant::now());
                self.record("draft.written", json!({ "path": path, "chars": draft.text.chars().count(), "updatedMs": draft.updated_ms }));
            }
            Err(error) => self.record("draft.failed", json!({ "error": error.to_string() })),
        }
    }

    /// 滚轮闭环：Rust 组件入口没有程序化滚动通道（AutoUI 缺口 G-01），
    /// 向自己的窗口投递滚轮消息，并用 `on_scroll` 读回的位置逼近目标。
    fn drive_scroll(&mut self) {
        let Some(target) = self.scroll_target else { return };
        let diff = target - self.scroll_y;
        // 滚轮消息的最小粒度约 1.5 px，容差取 2.5 px。
        if diff.abs() <= 2.5 {
            self.scroll_target = None;
            self.scroll_step = None;
            self.record("scroll.reached", json!({ "target": target, "measured": self.scroll_y, "error": self.scroll_y - target }));
            return;
        }
        #[cfg(windows)]
        if let Some(hwnd) = self.hwnd {
            let now = Instant::now();
            if let Some(step) = self.scroll_step {
                if !step.settling {
                    if (self.scroll_y - step.origin).abs() > 0.75 {
                        self.scroll_step = Some(ScrollStep { settling: true, last: now, last_y: self.scroll_y, ..step });
                    } else if now.duration_since(step.since) >= Duration::from_millis(1500) {
                        self.scroll_failures += 1;
                        self.record("scroll.nomove", json!({ "units": step.units, "scroll": self.scroll_y, "failures": self.scroll_failures }));
                        self.scroll_step = None;
                        if self.scroll_failures >= 3 {
                            self.record("scroll.failed", json!({ "target": target, "measured": self.scroll_y }));
                            self.scroll_target = None;
                            self.scroll_failures = 0;
                        }
                    }
                    return;
                }
                if (self.scroll_y - step.last_y).abs() > 0.75 {
                    self.scroll_step = Some(ScrollStep { last: now, last_y: self.scroll_y, ..step });
                    return;
                }
                if now.duration_since(step.last) < Duration::from_millis(350) {
                    return;
                }
                let moved = self.scroll_y - step.origin;
                self.record("scroll.step", json!({ "units": step.units, "moved": moved, "scroll": self.scroll_y, "failures": self.scroll_failures }));
                if moved.abs() > 0.75 {
                    self.scroll_px_per_unit = (moved / step.units).abs().clamp(0.3, 200.0);
                    self.scroll_failures = 0;
                }
                self.scroll_step = None;
            }
            let scale = self.dpi as f32 / 96.0;
            let geometry = self.geometry();
            if geometry.preview_w <= 0.0 {
                return;
            }
            let _ = wininput::post_mouse_move(hwnd, ((geometry.preview_x + geometry.preview_w / 2.0) * scale) as i32, (420.0 * scale) as i32);
            // One Windows wheel message carries a signed 16-bit delta. Calibrate
            // from ScrollMetrics and keep large jumps inside the signed range.
            let units = (diff / self.scroll_px_per_unit).clamp(-30000.0, 30000.0);
            wininput::post_wheel(hwnd, -(units.round() as i32));
            self.scroll_step = Some(ScrollStep { units, origin: self.scroll_y, since: Instant::now(), last: Instant::now(), last_y: self.scroll_y, settling: false });
        }
    }

    fn discover_window(&mut self) {
        if self.hwnd.is_some() {
            return;
        }
        #[cfg(windows)]
        if let Some(hwnd) = wininput::find_main_window() {
            let installed = wininput::install_counter(hwnd);
            #[cfg(feature = "ui-age")]
            let dpi_override = age_host::scale_override().map(|s| (s * 96.0).round() as u32);
            #[cfg(not(feature = "ui-age"))]
            let dpi_override: Option<u32> = None;
            self.dpi = dpi_override.unwrap_or_else(|| wininput::window_dpi(hwnd));
            self.hwnd = Some(hwnd);
            let size = wininput::client_size(hwnd);
            self.shared.lock().map(|mut s| {
                s.hwnd = Some(hwnd);
                s.dpi = self.dpi;
                s.client = (size.width, size.height);
            }).ok();
            self.record("window", json!({ "dpi": self.dpi, "scale": self.dpi as f32 / 96.0, "clientPhysical": [size.width, size.height], "messageCounterInstalled": installed }));
        }
    }

    fn poll(&mut self) {
        let prev_display_rev = self.preview.display.as_ref().map(|d| d.revision);
        let events = self.preview.tick();
        if !events.is_empty() {
            self.age_dirty = true;
        }
        for event in events {
            self.handle_event(event);
        }
        let next_display_rev = self.preview.display.as_ref().map(|d| d.revision);
        if next_display_rev != prev_display_rev {
            self.viewport_epoch += 1;
            self.age_dirty = true;
        }
        let settled = Some((self.preview.revision, self.preview.status)).filter(|(_, s)| !s.in_progress() && *s != Status::Idle);
        if settled.is_some() && settled != self.settled {
            self.age_dirty = true;
            self.settled = settled;
            // 新一版排版带来错误时自动展开诊断抽屉。
            if self.preview.diagnostics.iter().any(|d| d.is_error()) && !self.diag_open {
                self.diag_open = true;
                self.record("diag.drawer", json!({ "open": true, "auto": true, "revision": self.preview.revision }));
            }
            self.record(
                "layout.settled",
                json!({ "revision": self.preview.revision, "status": format!("{:?}", self.preview.status), "displayRevision": self.preview.display.as_ref().map(|d| d.revision),
                    "pages": self.preview.display.as_ref().map(|d| d.pages.len()), "pdfHash": self.preview.display.as_ref().map(|d| d.pdf_hash.clone()),
                    "diagnostics": self.preview.diagnostics.iter().map(|d| d.code.clone()).collect::<Vec<_>>(),
                    "timingsMs": self.preview.display.as_ref().map(|d| d.timings["total"]["ms"].clone()),
                    "engine": self.preview.engine,
                    "autoEngine": self.preview.display.as_ref().and_then(|d| d.manifest.get("autoEngine").cloned()),
                    "autoVersion": self.preview.display.as_ref().and_then(|d| d.manifest.get("autoVersion").cloned()),
                    "autoSha256": self.preview.auto_identity.get("sha256").cloned().unwrap_or(Value::Null) }),
            );
            self.request_outline();
        }
        let window = self.preview.display.as_ref().map_or_else(PageWindow::default, |d|
            PageWindow::at(&d.pages, self.scroll_y, self.viewport_h, self.zoom, PAGE_GAP));
        let mut wanted = window.wanted.clone();
        if self.export.is_some() && !wanted.contains(&1) && !wanted.is_empty() {
            wanted.push(1); // PDF export panel pins its own first-page thumbnail.
        }
        if wanted != self.preview.wanted_pages {
            self.age_dirty = true;
            self.preview.wanted_pages = wanted;
        }
        self.preview.request_visible_pages();
        let ready = window.ready(&self.preview);
        let mut tags: Vec<_> = self.preview.wanted_pages.iter().filter_map(|&n|
            self.preview.page(n).map(|image| (n,image.tag.trim_matches('"').to_string()))).collect();
        tags.sort_by_key(|(n,_)| *n);
        self.write_draft();
        self.drive_scroll();
        self.drive_editor_scroll();
        self.discover_window();
        let geometry = self.geometry();
        if geometry.narrow != self.was_narrow {
            self.was_narrow = geometry.narrow;
            self.nav_open = !geometry.narrow;
            self.viewport_epoch += 1;
            self.age_dirty = true;
            self.record("ui.narrow", json!({ "narrow": geometry.narrow, "windowW": geometry.window_w }));
        }
        let geometry = self.geometry();
        // 联动高亮绑定文档与显示修订；任一变化或显示版本失效即清除。
        let prev_sel = self.editor_selection;
        let prev_range = self.range_revision;
        self.editor_selection = self.writing_selection();
        if self.range_revision.is_some()
            && (self.range_revision != self.current_display_revision().map(|revision| (self.doc.revision, revision))
                || self.editor_selection.is_some()) {
            self.clear_range();
        }
        if self.editor_selection != prev_sel || self.range_revision != prev_range {
            self.age_dirty = true;
        }
        let cursor = self.writing_cursor();
        let caret_block = cursor.and_then(|(line, col, _)| self.linked_block(self.editor_selection, line, col))
            .filter(|_| self.preview.display_is_current());
        if caret_block != self.caret_block {
            self.caret_block = caret_block;
            self.age_dirty = true;
            let origin = caret_block.and_then(|i| self.preview.origins().get(i));
            self.record("link.block", json!({ "cursor": cursor.map(|(l, c, _)| [l, c]), "key": origin.map(|o| o.key.clone()), "node": origin.map(|o| o.node.clone()),
                "occurrence": origin.map(|o| o.occurrence.clone()), "page": origin.map(|o| o.page), "anchorPt": origin.map(|o| [o.x, o.y]),
                "displayRevision": self.preview.display.as_ref().map(|d| d.revision), "displayIsCurrent": self.preview.display_is_current(),
                "cleared": origin.is_none() }));
        }
        let caret_heading = cursor.and_then(|(line, _, _)| self.outline.as_ref().and_then(|o| o.headings.iter().rposition(|h| h.line <= line)));
        if caret_heading != self.caret_heading {
            self.caret_heading = caret_heading;
            self.age_dirty = true;
            let heading = caret_heading.and_then(|i| self.outline.as_ref().and_then(|o| o.headings.get(i)));
            self.record("link.heading", json!({ "cursor": cursor.map(|(l, c, _)| [l, c]), "id": heading.map(|h| h.id.clone()), "line0": heading.map(|h| h.line), "outlineRevision": self.outline.as_ref().map(|o| o.revision) }));
        }
        let total_pages = self.preview.display.as_ref().map_or(0, |d| d.pages.len() as u32);
        if let Some(page) = self.current_page() {
            self.page_index = page;
        } else if self.page_index > total_pages {
            self.page_index = total_pages;
        }
        let selection = self.editor_selection.map(|range| json!({
            "start": [range.start.line, range.start.byte], "end": [range.end.line, range.end.byte],
        }));
        let ui = json!({ "workspace": if self.workspace_layout { "layout" } else { "writing" }, "navOpen": self.nav_open, "navTab": if self.nav_tab_files { "files" } else { "outline" },
            "narrow": geometry.narrow, "narrowPreview": self.narrow_preview, "windowW": geometry.window_w, "navW": geometry.nav_w, "editorW": geometry.editor_w,
            "previewX": geometry.preview_x, "previewW": geometry.preview_w, "pageIndex": self.page_index, "viewportH": self.viewport_h, "viewportEpoch": self.viewport_epoch,
            "caretBlock": self.caret_block.and_then(|i| self.preview.origins().get(i)).map(|o| json!({ "key": o.key, "node": o.node, "occurrence": o.occurrence, "page": o.page })),
            "caretMarkerShown": self.caret_marker_shown(), "rangeHighlight": self.range_revision.is_some(), "query": self.query,
            "editorFollow": self.editor_follow.is_some(), "caretY": code_editor::code_editor_with(EDITOR_KEY, |core| core.caret_rect()).flatten().map(|r| r.y) });
        let config = self.preview.display.as_ref().and_then(|d| d.manifest.get("config")).cloned().unwrap_or(Value::Null);
        let layout_json = json!({ "template": self.selected_preset().template, "templateVersion": self.selected_preset().template_version, "params": self.selected_preset().params,
            "drafts": self.layout_drafts, "errors": self.layout_errors, "effective": { "paper": config["paper"], "columns": config["columns"], "fontSize": config["font_size"] },
            "pageWidth": self.preview.display.as_ref().and_then(|d| d.pages.first()).map(|p| p.width), "presetsFile": self.doc.path.as_deref().map(auto_pub::presets::PresetsFile::path_for) });
        let diag_json = json!({ "open": self.diag_open, "exportEligible": self.export_blocker().is_none(), "exportReason": self.export_blocker(), "revision": self.preview.revision, "status": format!("{:?}", self.preview.status),
            "items": self.preview.diagnostics.iter().enumerate().map(|(index, d)| json!({ "index": index, "code": d.code, "level": Self::diag_level(d), "text": Self::diag_text(d),
                "locatable": self.diagnostic_target(d).is_ok(), "how": self.diagnostic_target(d).ok().map(|(how, _)| how), "line0": self.diagnostic_target(d).ok().map(|(_, line)| line.0),
                "reason": self.diagnostic_target(d).err() })).collect::<Vec<_>>() });
        let caret_heading_json = caret_heading.and_then(|i| self.outline.as_ref().and_then(|o| o.headings.get(i))).map(|h| json!({ "id": h.id, "line0": h.line }));
        let mut state = json!({
            "notes": self.notes.state(),
            "web": self.web.state(),
            "pageWindow": { "total": total_pages, "visible": window.visible, "wanted": self.preview.wanted_pages,
                "cached": tags.iter().map(|(n,_)| *n).collect::<Vec<_>>(), "ready": ready },
            "docPath": self.doc.path, "docRevision": self.doc.revision, "dirty": self.doc.is_dirty(), "saveStatus": self.save_status(), "layoutRevision": self.preview.revision, "status": format!("{:?}", self.preview.status), "selection": selection, "findOpen": self.find_open, "query": self.query,
            "layoutStatus": self.layout_status(), "preset": self.presets.selected, "diagnostics": self.preview.diagnostics.iter().map(|d| json!({ "code": d.code, "message": d.message, "error": d.is_error() })).collect::<Vec<_>>(),
            "notice": self.notice.as_ref().map(|n| json!({ "kind": n.kind, "text": n.text, "choices": n.choices.iter().map(|c| c.0).collect::<Vec<_>>() })),
            "export": self.export_json(), "draftPending": self.pending_draft.is_some(), "draftWritten": self.draft_written.is_some(),
            "outline": self.outline.as_ref().map(|o| json!({ "revision": o.revision, "fallback": o.fallback,
                "headings": o.headings.iter().map(|h| json!({ "id": h.id, "level": h.level, "text": h.text, "line": h.line })).collect::<Vec<_>>() })),
            "origins": self.preview.origins().iter().map(|o| json!({ "key": o.key, "node": o.node, "occurrence": o.occurrence, "page": o.page, "x": o.x, "y": o.y })).collect::<Vec<_>>(),
            "displayIsCurrent": self.preview.display_is_current(), "sourcePath": self.preview.source_path, "zoom": self.zoom, "recoveryRoot": self.recovery.root(),
            "engine": self.preview.engine, "autoIdentity": self.preview.auto_identity,
            "caretHeading": caret_heading_json,
            "layout": layout_json,
            "diag": diag_json,
            "ui": ui,
        });
        let mut shared = self.shared.lock().expect("shared");
        state["scroll"] = json!({ "x": self.scroll_x_holder, "y": self.scroll_y, "target": self.scroll_target, "viewport": shared.viewport });
        if self.writing.visual() {
            let core = auto_ui_runtime::ui::autodown_editor::autodown_editor(&self.writing.key());
            state["visual"] = json!({"epoch":self.writing.epoch(), "blocks":core.block_rects().len(),
                "focus":core.focused_block(), "palette":self.writing.palette,
                "range":core.text_selection().map(|(a,b)| [a.block,a.offset,b.block,b.offset])});
        }
        shared.ticks += 1;
        shared.pages_loaded = ready;
        shared.display_revision = self.preview.display.as_ref().map(|d| d.revision);
        shared.page_tags = tags;
        shared.pointer = self.pointer;
        shared.editor_text = self.editor_text.clone();
        shared.cursor = cursor;
        shared.scroll_y = self.scroll_y;
        shared.scroll_x = self.scroll_x_holder;
        shared.sidecar_pid = self.preview.client.as_ref().map(|c| c.pid).unwrap_or(0);
        shared.selected = self.selected.and_then(|i| self.preview.origins().get(i)).map(|o| o.occurrence.clone());
        shared.state = state;
        shared.geometry = Some((geometry.window_w, geometry.nav_w, geometry.editor_w, geometry.preview_x, geometry.preview_w));
    }

    fn run_commands(&mut self) {
        let commands: Vec<Cmd> = std::mem::take(&mut *self.commands.lock().expect("commands"));
        if !commands.is_empty() {
            self.age_dirty = true;
        }
        for command in commands {
            match command {
                Cmd::Note(action) => self.on(Msg::Note(action)),
                Cmd::Web(action) => self.on(Msg::Web(action)),
                Cmd::Open(path) => self.load_document(&path),
                Cmd::New => self.on(Msg::New),
                Cmd::SetText(text) => {
                    self.doc.set_text(&text);
                    self.push_editor_text();
                    self.preview.edit(&text);
                    self.draft_dirty = true;
                    self.record("script.text", json!({ "chars": text.chars().count(), "docRevision": self.doc.revision }));
                }
                Cmd::Save => self.on(Msg::Save),
                Cmd::SaveAs => self.on(Msg::SaveAsDialog),
                Cmd::ExportStart => self.on(Msg::ExportStart),
                Cmd::ExportConfirm => self.on(Msg::ExportConfirm),
                Cmd::ExportClose => self.close_export(),
                Cmd::Preset(id) => self.on(Msg::Preset(id)),
                Cmd::SavePresets => self.on(Msg::SavePresets),
                Cmd::OutlinePick(index) => self.on(Msg::OutlinePick(index)),
                Cmd::Notice(index) => self.on(Msg::Notice(index)),
                Cmd::PageClick(page, x, y) => {
                    let rev = self.preview.display.as_ref().map(|d| d.revision);
                    self.pointer = Some((page, x, y));
                    self.pointer_meta = Some((self.viewport_epoch, rev));
                    self.page_click(page, "command");
                }
                Cmd::StalePageClick {
                    page,
                    x,
                    y,
                    stale_display_revision,
                    stale_epoch,
                } => {
                    self.page_click_with_binding(
                        page,
                        x,
                        y,
                        stale_epoch,
                        stale_display_revision,
                        "stale-command",
                    );
                }
                Cmd::Zoom(zoom) => {
                    self.zoom = zoom;
                    self.fit_width = false;
                    self.viewport_epoch += 1;
                    self.record("zoom", json!({ "zoom": self.zoom, "displayRevision": self.preview.display.as_ref().map(|d| d.revision), "viewportEpoch": self.viewport_epoch }));
                }
                Cmd::FitWidth => self.on(Msg::FitWidth),
                Cmd::PageStep(step) => self.on(Msg::PageStep(step)),
                Cmd::SetCursor(line, col) => self.focus_source(line, col),
                Cmd::ExtendSelection(keys) => {
                    code_editor::code_editor_with(EDITOR_KEY, |core| {
                        code_editor::with_font_system(|fonts| {
                            let mut clipboard = NullClipboard;
                            let shift = EditorModifiers { shift: true, ..EditorModifiers::none() };
                            core.handle_input(fonts, EditorInput::ModifiersChanged(shift), &mut clipboard);
                            for key in keys {
                                core.handle_input(fonts, EditorInput::KeyPressed { key, text: None, modifiers: shift }, &mut clipboard);
                            }
                            core.handle_input(fonts, EditorInput::ModifiersChanged(EditorModifiers::none()), &mut clipboard);
                        });
                    });
                }
                Cmd::NavToggle => self.on(Msg::NavToggle),
                Cmd::NavTab(files) => self.on(Msg::NavTab(files)),
                Cmd::Workspace(layout) => self.on(Msg::Workspace(layout)),
                Cmd::NarrowPane(preview) => self.on(Msg::NarrowPane(preview)),
                Cmd::LayoutField(key, value) => self.set_layout_field(&key, &value),
                Cmd::Reveal(page, y) => self.reveal(page, y),
                Cmd::DiagPick(index) => self.locate_diagnostic(index),
                Cmd::Diagnostics => self.on(Msg::DiagToggle),
                Cmd::Find(query) => {
                    self.find_open = true;
                    self.on(Msg::Query(query));
                }
                Cmd::FindNext => self.on(Msg::FindNext),
                Cmd::SwitchEditor => self.on(Msg::SwitchEditor),
                Cmd::FocusEditor => {
                    let _ = code_editor::code_editor_with(EDITOR_KEY, |core| core.set_focused(true));
                }
                Cmd::Exit => {
                    self.record("app.exit", json!({ "dirty": self.doc.is_dirty(), "backend": active_backend_name() }));
                    self.preview.shutdown();
                    #[cfg(feature = "ui-age")]
                    if age_host::is_active() {
                        age_host::request_exit();
                        return;
                    }
                    std::process::exit(0);
                }
            }
        }
    }
}

impl Component for App {
    type Msg = Msg;

    fn on(&mut self, msg: Self::Msg) {
        if !matches!(msg, Msg::Tick | Msg::PageMove(_, _, _)) {
            self.age_dirty = true;
        }
        match msg {
            Msg::Tick => {
                self.run_commands();
                self.poll_notes();
                self.poll_web();
                self.poll();
            }
            Msg::Web(action) => self.web_action(action),
            Msg::Note(action) => self.note_action(action),
            Msg::EditorChanged(epoch) => self.editor_changed(epoch),
            Msg::SwitchEditor => self.switch_editor(),
            Msg::Bold => self.style_selection(visual::palette::Style::Strong),
            Msg::Palette => self.toggle_palette(),
            Msg::InlineStyle(style) => self.style_selection(style),
            Msg::Zoom(delta) => {
                self.zoom = (self.zoom * delta).clamp(0.25, 4.0);
                self.fit_width = false;
                self.viewport_epoch += 1;
                self.record("zoom", json!({ "zoom": self.zoom, "displayRevision": self.preview.display.as_ref().map(|d| d.revision), "viewportEpoch": self.viewport_epoch }));
            }
            Msg::FitWidth => {
                self.fit_width = true;
                self.viewport_epoch += 1;
                let (w, _) = self.page_geometry(1);
                if self.viewport_w > 0.0 {
                    self.zoom = ((self.viewport_w - PAGE_CHROME) / w).clamp(0.1, 4.0);
                }
            }
            Msg::Actual => {
                self.zoom = 1.0;
                self.fit_width = false;
                self.viewport_epoch += 1;
            }
            Msg::PageMove(page, x, y) => {
                self.shared.lock().map(|mut s| s.moves += 1).ok();
                self.pointer = Some((page, x, y));
                let rev = self.preview.display.as_ref().map(|d| d.revision);
                self.pointer_meta = Some((self.viewport_epoch, rev));
                self.shared.lock().map(|mut s| s.pointer = Some((page, x, y))).ok();
            }
            Msg::PageClick(page) => self.page_click(page, "mouse"),
            Msg::DividerStart => self.divider_dragging = true,
            Msg::DividerMove(x) => {
                let geometry = self.geometry();
                if self.divider_dragging && !geometry.narrow && !self.workspace_layout {
                    let room = geometry.window_w - geometry.nav_w;
                    self.editor_fraction = Some((x - geometry.nav_w + DIVIDER_W / 2.0) / room);
                    self.viewport_epoch += 1;
                    if self.fit_width {
                        let (page_width, _) = self.page_geometry(1);
                        self.zoom = ((self.geometry().preview_w - PAGE_CHROME) / page_width).clamp(0.1, 4.0);
                    }
                }
            }
            Msg::DividerStop => {
                if self.divider_dragging {
                    self.divider_dragging = false;
                    self.record("ui.divider", json!({ "editorWidth": self.geometry().editor_w }));
                }
            }
            Msg::Scrolled(metrics) => {
                // 只读实测滚动位置；程序化滚动由滚轮闭环维护。
                self.viewport_w = metrics.viewport_w;
                self.scroll_y = metrics.offset_y.max(0.0);
                self.scroll_x_holder = metrics.offset_x;
                self.viewport_h = metrics.viewport_h;
                self.shared.lock().map(|mut s| s.viewport = Some((metrics.viewport_w, metrics.viewport_h, metrics.content_w, metrics.content_h))).ok();
                if self.fit_width {
                    let (w, _) = self.page_geometry(1);
                    self.zoom = ((metrics.viewport_w - PAGE_CHROME) / w).clamp(0.1, 4.0);
                }
            }
            Msg::OpenDialog => {
                let answer = run_open_dialog(".ad, .md");
                self.record("dialog", json!({ "kind": "open", "path": answer, "cancelled": answer.is_empty() }));
                if !answer.is_empty() {
                    self.load_document(Path::new(&answer));
                }
            }
            Msg::New => {
                if self.doc.is_dirty() {
                    self.notice("confirm", "当前稿件有未保存的修改。", vec![("保存…", Action::Save), ("不保存", Action::NewUnsaved), ("取消", Action::Cancel)]);
                } else {
                    self.new_document();
                }
            }
            Msg::Save => self.save(),
            Msg::SaveAsDialog => self.save_as(),
            Msg::ExportStart => self.export_start(),
            Msg::ExportConfirm => self.export_confirm(),
            Msg::ExportClose => self.close_export(),
            Msg::ExportTab => {
                if self.export.is_some() {
                    self.focus_export(self.export_ready() && !self.export_save_focused);
                }
            }
            Msg::ExportFocused(save) => {
                if self.export.is_some() {
                    self.export_save_focused = save;
                    self.record("export.focus", json!({ "control": if save { "save" } else { "cancel" } }));
                }
            }
            Msg::Notice(index) => self.choose(index),
            Msg::Preset(id) => self.switch_preset(&id),
            Msg::SavePresets => self.save_presets(),
            Msg::LayoutToggle => self.layout_open = !self.layout_open,
            Msg::DiagToggle => {
                self.diag_open = !self.diag_open;
                self.record("diag.drawer", json!({ "open": self.diag_open, "auto": false }));
            }
            Msg::DiagPick(index) => self.locate_diagnostic(index),
            Msg::FindToggle => self.find_open = !self.find_open,
            Msg::Query(query) => self.query = query,
            Msg::FindNext => {
                let found = if self.writing.visual() { self.visual_find_next() } else { code_editor::code_editor_find(EDITOR_KEY) };
                let cursor = self.writing_cursor();
                let line_has = cursor.and_then(|(line, _, _)| self.doc.text.lines().nth(line)).is_some_and(|l| !self.query.is_empty() && l.contains(&self.query));
                self.record("find.next", json!({ "query": self.query, "found": found, "cursor": cursor, "lineHasQuery": line_has }));
            }
            Msg::OutlinePick(index) => self.outline_pick(index),
            Msg::Workspace(layout) => {
                self.workspace_layout = layout;
                self.record("ui.workspace", json!({ "workspace": if layout { "layout" } else { "writing" } }));
            }
            Msg::NavToggle => {
                self.nav_open = !self.nav_open;
                self.record("ui.nav", json!({ "open": self.nav_open }));
            }
            Msg::NavTab(files) => { self.nav_tab_files = files; self.notes.open = false; }
            Msg::LayoutField(key, value) => self.set_layout_field(&key, &value),
            Msg::NarrowPane(preview) => {
                self.narrow_preview = preview;
                self.record("ui.narrowPane", json!({ "preview": preview }));
            }
            Msg::PageStep(step) => {
                let total = self.preview.display.as_ref().map_or(0, |d| d.pages.len() as u32);
                let from = self.page_index;
                let page = (from as i32 + step).clamp(1, total.max(1) as i32) as u32;
                self.page_index = page;
                self.reveal(page, 0.0);
                self.record("page.step", json!({ "step": step, "page": page, "from": from, "zoom": self.zoom, "displayRevision": self.preview.display.as_ref().map(|d| d.revision) }));
            }
            Msg::ToPage => self.jump_to_page(),
            Msg::ToSource => {
                if let Some(index) = self.selected {
                    self.jump_from_page(index, "keyboard");
                }
            }
            Msg::PrevAnchor => self.move_selection(-1),
            Msg::NextAnchor => self.move_selection(1),
        }
    }

    fn tick_interval_ms(&self) -> Option<u32> {
        Some(40)
    }

    fn take_focus_request(&mut self) -> Option<FocusRequest> {
        self.export_focus_request.take()
    }

    fn tick_msg(&self) -> Option<Self::Msg> {
        Some(Msg::Tick)
    }

    fn key_bindings(&self) -> std::collections::HashMap<String, String> {
        [
            ("Ctrl+O", "open"), ("Ctrl+N", "new"), ("Ctrl+S", "save"), ("Ctrl+E", "export"), ("Ctrl+B", "toPage"), ("Ctrl+G", "toSource"),
            ("Ctrl+J", "nextAnchor"), ("Ctrl+K", "prevAnchor"), ("Ctrl+D", "diagnostics"), ("Ctrl+L", "layout"), ("Ctrl+F", "find"),
            ("Tab", "exportTab"), ("Shift+Tab", "exportTab"),
        ]
        .into_iter()
        .map(|(k, v)| (k.to_string(), v.to_string()))
        .collect()
    }

    fn key_message(&self, key: &str) -> Option<Self::Msg> {
        Some(match key {
            "Ctrl+O" => Msg::OpenDialog,
            "Ctrl+N" => Msg::New,
            "Ctrl+S" => Msg::Save,
            "Ctrl+E" => Msg::ExportStart,
            "Ctrl+B" => Msg::ToPage,
            "Ctrl+G" => Msg::ToSource,
            "Ctrl+J" => Msg::NextAnchor,
            "Ctrl+K" => Msg::PrevAnchor,
            "Ctrl+D" => Msg::DiagToggle,
            "Ctrl+L" => Msg::LayoutToggle,
            "Ctrl+F" => Msg::FindToggle,
            "Tab" | "Shift+Tab" if self.export.is_some() => Msg::ExportTab,
            _ => return None,
        })
    }

    fn view(&self) -> View<Self::Msg> {
        self.app_view()
    }
}

static SHARED: std::sync::OnceLock<Arc<Mutex<Shared>>> = std::sync::OnceLock::new();
static COMMANDS: std::sync::OnceLock<Arc<Mutex<Vec<Cmd>>>> = std::sync::OnceLock::new();
static EVIDENCE: std::sync::OnceLock<Option<Arc<Evidence>>> = std::sync::OnceLock::new();
static BACKEND_NAME: std::sync::OnceLock<String> = std::sync::OnceLock::new();

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Backend {
    Age,
    Iced,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum LaunchMode {
    Gui {
        backend: Backend,
        age_scale: Option<f32>,
        with_age: bool,
    },
    #[cfg_attr(not(feature = "ui-age"), allow(dead_code))]
    AgeHost {
        pipe: String,
        report: PathBuf,
        with_age: bool,
        age_scale: Option<f32>,
    },
    #[cfg_attr(not(feature = "ui-age"), allow(dead_code))]
    AgeClient {
        pipe: String,
        report: PathBuf,
    },
}

fn flag(name: &str, args: &[String]) -> Option<String> {
    args.iter().position(|a| a == name).and_then(|i| args.get(i + 1).cloned())
}

pub(crate) fn parse_launch_mode(
    args: &[String],
    env_backend: Option<&str>,
    windows_default_age: bool,
) -> Result<LaunchMode, String> {
    let age_scale = flag("--age-scale", args)
        .map(|raw| {
            raw.parse::<f32>()
                .ok()
                .filter(|s| s.is_finite() && *s >= 0.5 && *s <= 4.0)
                .ok_or_else(|| format!("无效的 --age-scale：{raw}"))
        })
        .transpose()?;
    let with_age = !args.iter().any(|a| a == "--no-age");
    if let Some(pipe) = flag("--age-host", args) {
        let report = flag("--report", args)
            .map(PathBuf::from)
            .unwrap_or_else(|| std::env::temp_dir().join("autopub-age-host"));
        return Ok(LaunchMode::AgeHost {
            pipe,
            report,
            with_age,
            age_scale,
        });
    }
    if let Some(pipe) = flag("--age-client", args) {
        let report = flag("--report", args)
            .map(PathBuf::from)
            .unwrap_or_else(|| std::env::temp_dir().join("autopub-age-client"));
        return Ok(LaunchMode::AgeClient { pipe, report });
    }
    let backend_raw = flag("--backend", args)
        .or_else(|| env_backend.filter(|v| !v.trim().is_empty()).map(str::to_string));
    let backend = match backend_raw.as_deref() {
        Some("age") => Backend::Age,
        Some("iced") => Backend::Iced,
        Some(other) => return Err(format!("未知的 --backend / AUTOPUB_BACKEND 值：{other}（支持 age / iced）")),
        None if windows_default_age => Backend::Age,
        None => Backend::Iced,
    };
    Ok(LaunchMode::Gui {
        backend,
        age_scale,
        with_age,
    })
}

pub(crate) fn validate_frame_binding(
    event_epoch: u64,
    event_display_rev: Option<u64>,
    current_epoch: u64,
    current_display_rev: Option<u64>,
) -> Result<(), &'static str> {
    if current_display_rev.is_none() {
        return Err("no-display");
    }
    if event_display_rev != current_display_rev {
        return Err("stale-display-revision");
    }
    if event_epoch != current_epoch {
        return Err("stale-viewport-epoch");
    }
    Ok(())
}

fn active_backend_name() -> &'static str {
    BACKEND_NAME.get().map(String::as_str).unwrap_or("iced")
}

pub(crate) fn record_host_event(kind: &str, data: Value) {
    if let Some(Some(evidence)) = EVIDENCE.get() {
        evidence.log(kind, data.clone());
    }
    if let Some(shared) = SHARED.get() {
        shared
            .lock()
            .map(|mut s| s.events.push(json!({ "kind": kind, "data": data })))
            .ok();
    }
}

fn run_open_dialog(filter: &str) -> String {
    #[cfg(feature = "ui-age")]
    if let Some(ans) = age_host::open_dialog_via_host(filter) {
        return ans;
    }
    auto_ui_runtime::ui::dialog::open(filter)
}

fn run_save_dialog(default_name: &str) -> String {
    #[cfg(feature = "ui-age")]
    if let Some(ans) = age_host::save_dialog_via_host(default_name) {
        return ans;
    }
    auto_ui_runtime::ui::dialog::save(default_name)
}

fn ensure_auto_session(backend: &str, age_cap: Option<&str>) {
    let _ = BACKEND_NAME.set(backend.to_string());
    EVIDENCE.get_or_init(|| {
        let args: Vec<String> = std::env::args().collect();
        let out = flag("--out", &args).map(PathBuf::from).unwrap_or_else(std::env::temp_dir);
        let evidence = Evidence::create(&out.join("events.jsonl")).ok().map(Arc::new);
        if let Some(evidence) = &evidence {
            evidence.log(
                "app.start",
                json!({
                    "args": args,
                    "pid": std::process::id(),
                    "backend": active_backend_name(),
                    "ageCapability": age_cap,
                }),
            );
        }
        if args.iter().any(|a| a == "--auto") {
            let shared = Arc::clone(SHARED.get_or_init(Default::default));
            let commands = Arc::clone(COMMANDS.get_or_init(Default::default));
            let evidence = evidence.clone();
            let stage = flag("--stage", &args).unwrap_or_else(|| "main".into());
            std::thread::Builder::new()
                .name("autopub-app-script".into())
                .spawn(move || script::run(shared, commands, evidence, out.clone(), &stage))
                .expect("spawn script thread");
        }
        evidence
    });
}

impl Default for App {
    fn default() -> Self {
        #[cfg(not(test))]
        ensure_auto_session(active_backend_name(), None);
        let mut app = App {
            notes: notes_panel::Panel::default(),
            web: web::Panel::default(),
            doc: DocumentState::new_untitled(),
            presets: PresetsFile::defaults(),
            recovery: RecoveryStore::new(auto_pub::recover::RecoveryStore::default_location().unwrap_or_else(|| std::env::temp_dir().join("AutoPub").join("recovery"))),
            pending_draft: None,
            preview: PreviewModel::default(),
            outline: None,
            pdf: None,
            export: None,
            export_save_focused: false,
            export_focus_request: None,
            export_focus_epoch: Arc::new(AtomicU64::new(0)),
            age_export_focus_target: None,
            notice: None,
            zoom: 1.0,
            fit_width: false,
            scroll_y: 0.0,
            scroll_x_holder: 0.0,
            scroll_target: None,
            scroll_step: None,
            scroll_failures: 0,
            scroll_px_per_unit: if active_backend_name() == "age" { 40.0/120.0 } else { 1.5 },
            viewport_w: 0.0,
            pointer: None,
            pointer_meta: None,
            viewport_epoch: 1,
            age_dirty: true,
            selected: None,
            caret_block: None,
            caret_heading: None,
            range_revision: None,
            editor_selection: None,
            page_index: 1,
            viewport_h: 0.0,
            workspace_layout: false,
            nav_open: true,
            nav_tab_files: false,
            was_narrow: false,
            narrow_preview: false,
            editor_fraction: None,
            divider_dragging: false,
            editor_follow: None,
            editor_step: None,
            editor_offset: None,
            diag_open: false,
            layout_drafts: Default::default(),
            layout_errors: Default::default(),
            layout_open: false,
            diagnostics_open: false,
            find_open: false,
            query: String::new(),
            editor_text: String::new(),
            writing: visual::Writing::default(),
            draft_dirty: false,
            draft_written: None,
            jump_waiting: None,
            settled: None,
            hwnd: None,
            dpi: 96,
            evidence: EVIDENCE.get().cloned().flatten(),
            shared: Arc::clone(SHARED.get_or_init(Default::default)),
            commands: Arc::clone(COMMANDS.get_or_init(Default::default)),
        };
        let args = std::env::args().collect::<Vec<_>>();
        app.writing.mount(&app.doc.text, !args.iter().any(|arg| arg == "--source"));
        if let Some(path) = flag("--file", &args) {
            app.load_document(Path::new(&path));
        }
        app
    }
}

/// 启动入口：`main.rs` 调用。
pub fn main() -> auto_ui_runtime::ui::AppResult<()> {
    let args: Vec<String> = std::env::args().collect();
    if args.iter().any(|a| a == "--dpi-unaware") {
        eprintln!("dpi-unaware={}", wininput::set_dpi_unaware());
    }
    if let Ok(filter) = std::env::var("AUTOPUB_LOG") {
        let _ = tracing_subscriber::fmt().with_env_filter(filter).with_writer(std::io::stderr).try_init();
    }
    auto_host_runtime::set_ui_host_install_hook(auto_ui_runtime::install_ui_host_capabilities);
    auto_ui_runtime::install_ui_host_capabilities();
    // 组件入口不会自动桥接主题：工作台与编辑器都用浅色。
    style::theme::set_dark_mode(false);
    style::theme::set_accent_name("emerald");
    code_editor::set_theme_source(false, "emerald");

    let env_backend = std::env::var("AUTOPUB_BACKEND").ok();
    let mode = parse_launch_mode(
        &args,
        env_backend.as_deref(),
        cfg!(all(windows, feature = "ui-age")),
    )?;
    match mode {
        LaunchMode::Gui {
            backend: Backend::Age,
            age_scale,
            with_age,
        } => {
            ensure_auto_session("age", Some("age/static-scene/1"));
            #[cfg(feature = "ui-age")]
            {
                return age_host::run_embedded(age_scale, with_age);
            }
            #[cfg(not(feature = "ui-age"))]
            {
                let _ = (age_scale, with_age);
                Err("此构建未启用 ui-age 特性".into())
            }
        }
        LaunchMode::Gui {
            backend: Backend::Iced,
            ..
        } => {
            ensure_auto_session("iced", None);
            auto_ui_runtime::ui::iced::run_app_with_title::<App>(Some("AutoPub"))
        }
        LaunchMode::AgeHost {
            pipe,
            report,
            with_age,
            age_scale,
        } => {
            #[cfg(feature = "ui-age")]
            {
                return age_host::run_standalone_host(&pipe, &report, with_age, age_scale);
            }
            #[cfg(not(feature = "ui-age"))]
            {
                let _ = (pipe, report, with_age, age_scale);
                Err("此构建未启用 ui-age 特性".into())
            }
        }
        LaunchMode::AgeClient { pipe, report } => {
            ensure_auto_session("age-client", Some("age/static-scene/1"));
            #[cfg(feature = "ui-age")]
            {
                return age_host::run_standalone_client(&pipe, &report);
            }
            #[cfg(not(feature = "ui-age"))]
            {
                let _ = (pipe, report);
                Err("此构建未启用 ui-age 特性".into())
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frame_binding_rejects_stale_epoch_and_display_revision() {
        assert_eq!(validate_frame_binding(3, Some(2), 3, Some(2)), Ok(()));
        assert_eq!(
            validate_frame_binding(2, Some(2), 3, Some(2)),
            Err("stale-viewport-epoch")
        );
        assert_eq!(
            validate_frame_binding(3, Some(1), 3, Some(2)),
            Err("stale-display-revision")
        );
        assert_eq!(
            validate_frame_binding(1, Some(1), 1, None),
            Err("no-display")
        );
    }

    #[test]
    fn launch_mode_selection_respects_flags_env_and_windows_default() {
        let empty: Vec<String> = vec!["auto-pub".into()];
        assert_eq!(
            parse_launch_mode(&empty, None, true).unwrap(),
            LaunchMode::Gui {
                backend: Backend::Age,
                age_scale: None,
                with_age: true,
            }
        );
        assert_eq!(
            parse_launch_mode(&empty, Some("iced"), true).unwrap(),
            LaunchMode::Gui {
                backend: Backend::Iced,
                age_scale: None,
                with_age: true,
            }
        );
        let flag_iced: Vec<String> = vec!["auto-pub".into(), "--backend".into(), "iced".into()];
        assert_eq!(
            parse_launch_mode(&flag_iced, Some("age"), true).unwrap(),
            LaunchMode::Gui {
                backend: Backend::Iced,
                age_scale: None,
                with_age: true,
            }
        );
        let scaled: Vec<String> = vec![
            "auto-pub".into(),
            "--backend".into(),
            "age".into(),
            "--age-scale".into(),
            "1.25".into(),
        ];
        assert_eq!(
            parse_launch_mode(&scaled, None, false).unwrap(),
            LaunchMode::Gui {
                backend: Backend::Age,
                age_scale: Some(1.25),
                with_age: true,
            }
        );
        assert!(parse_launch_mode(&["auto-pub".into(), "--backend".into(), "unknown".into()], None, true).is_err());
    }

    #[test]
    fn source_lang_uses_autodown_grammar() {
        use auto_ui_runtime::ui::code_editor::core::highlight::highlight_segments;
        let sample = "标题 ^sec-a 与 $x_1$ 及 ==文字=={fg=red} 完";
        let segs = highlight_segments(SOURCE_EDITOR_LANG, sample, false, "indigo");
        assert_eq!(segs.iter().map(|(s, _)| s.as_str()).collect::<String>(), sample);
        assert!(segs.iter().find(|(s, _)| s.contains("sec-a")).is_some_and(|(_, c)| c.is_some()));
        assert!(segs.iter().find(|(s, _)| s.contains("fg=red")).is_some_and(|(_, c)| c.is_some()));
        let md = highlight_segments("markdown", sample, false, "indigo");
        assert!(md.iter().find(|(s, _)| s.contains("sec-a")).is_none_or(|(_, c)| c.is_none()));
        assert!(md.iter().find(|(s, _)| s.contains("fg=red")).is_none_or(|(_, c)| c.is_none()));
    }
}
