//! 排版会话的应用端模型：把旁车应答归并为「文档身份 × 方案 × 版本」的状态，
//! 合并相邻编辑、按可见页取页图、隔离过期结果，并给出定位所需的来源映射。
//! 本模块不依赖界面，探针（001）与工作台（004）共用。

use crate::anchors::Origin;
use crate::session::{HostError, SessionClient};
use serde::Deserialize;
use serde_json::json;
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

#[derive(Clone, Copy, PartialEq, Eq, Debug, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Status {
    Idle,
    Pending,
    Running,
    Success,
    Warning,
    Error,
}

impl Status {
    pub fn in_progress(self) -> bool {
        matches!(self, Status::Pending | Status::Running)
    }

    pub fn exportable(self) -> bool {
        matches!(self, Status::Success | Status::Warning)
    }
}

#[derive(Clone, Debug, Deserialize)]
pub struct Diag {
    pub code: String,
    #[serde(default)]
    pub message: String,
    #[serde(default)]
    pub node_id: Option<String>,
    #[serde(default)]
    pub detail: serde_json::Value,
    /// 部分警告带的具体对象，如未知的前言键名。
    #[serde(default)]
    pub key: Option<String>,
}

impl Diag {
    pub fn text(&self) -> String {
        let mut text = if self.message.is_empty() { self.code.clone() } else { self.message.clone() };
        if let Some(node) = &self.node_id {
            text.push_str(&format!("（节点 {node}）"));
        }
        text
    }

    pub fn is_error(&self) -> bool {
        self.code.starts_with('E')
    }
}

#[derive(Clone, Debug, Deserialize)]
pub struct PageInfo {
    pub number: u32,
    pub width: f32,
    pub height: f32,
}

/// Actual page order matters. Ask for visible pages before speculative neighbours.
#[derive(Default, Debug, PartialEq)]
pub struct PageWindow {
    pub visible: Vec<u32>,
    pub wanted: Vec<u32>,
}

impl PageWindow {
    pub fn at(pages: &[PageInfo], scroll: f32, height: f32, zoom: f32, gap: f32) -> Self {
        if pages.is_empty() { return Self::default(); }
        let top = scroll.max(0.0);
        let end = top + height.max(1.0);
        let mut y = gap; // p-6 outer padding in the native scroll region
        let mut first = None;
        let mut last = 0;
        let mut nearest = 0;
        let mut distance = f32::INFINITY;
        for (i,page) in pages.iter().enumerate() {
            let bottom = y + page.height * zoom;
            let delta = (y - end).max(top - bottom).max(0.0);
            if delta < distance { distance = delta; nearest = i; }
            if bottom > top && y < end {
                first.get_or_insert(i);
                last = i;
            }
            if y >= end { break; }
            y = bottom + gap;
        }
        let start = first.unwrap_or(nearest);
        if first.is_none() { last = nearest; }
        let visible: Vec<_> = pages[start..=last].iter().map(|p| p.number).collect();
        let mut wanted = visible.clone();
        if start > 0 { wanted.push(pages[start-1].number); }
        if let Some(next) = pages.get(last+1) { wanted.push(next.number); }
        Self { visible, wanted }
    }

    pub fn ready(&self, model: &PreviewModel) -> bool {
        !self.visible.is_empty() && self.visible.iter().all(|&n| model.page(n).is_some())
    }
}

/// 最近一次成功排版（last-good）的产物身份。
#[derive(Clone, Debug)]
pub struct Display {
    pub revision: u64,
    pub pages: Vec<PageInfo>,
    pub origins: Vec<Origin>,
    pub manifest_hash: String,
    pub pdf_hash: String,
    pub timings: serde_json::Value,
    /// 排版所用资源清单：源稿与模板散列、图片、字体及生效的版式配置。
    pub manifest: serde_json::Value,
}

impl Display {
    pub fn page(&self, number: u32) -> Option<&PageInfo> {
        self.pages.iter().find(|p| p.number == number)
    }
}

#[derive(Clone, Debug, Deserialize)]
pub struct Heading {
    pub id: String,
    pub level: u32,
    pub text: String,
    #[serde(default)]
    pub line: u32,
    #[serde(default)]
    pub start: Offset16,
    #[serde(default)]
    pub end: Offset16,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq)]
pub struct Offset16 {
    #[serde(default)]
    pub utf16: u64,
}

#[derive(Clone)]
pub struct Page {
    pub tag: String,
    pub data_url: Arc<str>,
}

#[derive(Debug)]
pub enum PreviewEvent {
    Opened,
    State,
    Page { number: u32 },
    Pdf { pdf: Vec<u8>, hash: String, manifest_hash: String, revision: u64 },
    Closed { released: bool },
    Failed { op: &'static str, error: HostError },
    /// 源稿大纲（AutoDown 解析的标题与源范围），对应请求时的文档修订号。
    Outline { doc_revision: u64, result: serde_json::Value },
    /// 某个排版修订对应的源稿快照，用于把旧页面定位回源稿。
    Snapshot { revision: u64, source: String },
}

#[derive(Debug)]
enum Pending {
    Open,
    Edit { text: String },
    State,
    Page { revision: u64, number: u32 },
    Pdf { revision: u64 },
    Close,
    Outline { doc_revision: u64 },
    Snapshot { revision: u64 },
}

pub struct PreviewModel {
    pub client: Option<SessionClient>,
    /// 每次打开新文档身份递增；旧纪元的应答一律丢弃。
    pub epoch: u64,
    pub source_path: Option<PathBuf>,
    pub filename: String,
    pub template: String,
    pub params: serde_json::Value,
    pub outline: Vec<Heading>,
    pub outline_fallback: bool,
    pub outline_diags: Vec<Diag>,
    pub revision: u64,
    pub status: Status,
    pub diagnostics: Vec<Diag>,
    pub display: Option<Display>,
    pub pages: HashMap<(u64, u32), Page>,
    /// 待提交的源稿（合并相邻编辑）。
    pending_text: Option<String>,
    // Keep the old PDF unavailable until the newest local edit is accepted.
    // A failed submission must not become exportable on a later state poll.
    awaiting_edit: Option<u64>,
    edited_at: Option<Instant>,
    last_poll: Option<Instant>,
    pending: HashMap<u64, Pending>,
    requested: HashSet<(u64, u32)>,
    pub wanted_pages: Vec<u32>,
    /// 每个排版修订提交时的源稿文本（只保留显示版本前后若干个）。
    pub revision_texts: HashMap<u64, String>,
    pub debounce: Duration,
    pub poll_interval: Duration,
    /// 当前会话使用的执行端标识与 `auto` 二进制身份。
    pub engine: Option<String>,
    pub auto_identity: serde_json::Value,
    /// 旁车侧是否有打开的会话（打开应答成功后为真，关闭后为假）。
    session_open: bool,
}

impl Default for PreviewModel {
    fn default() -> Self {
        Self {
            client: None,
            epoch: 0,
            source_path: None,
            filename: "untitled.ad".into(),
            template: "academic".into(),
            params: json!({}),
            outline: vec![],
            outline_fallback: false,
            outline_diags: vec![],
            revision: 0,
            status: Status::Idle,
            diagnostics: vec![],
            display: None,
            pages: HashMap::new(),
            pending_text: None,
            awaiting_edit: None,
            edited_at: None,
            last_poll: None,
            pending: HashMap::new(),
            requested: HashSet::new(),
            revision_texts: HashMap::new(),
            wanted_pages: vec![1],
            debounce: Duration::from_millis(260),
            poll_interval: Duration::from_millis(200),
            engine: None,
            auto_identity: serde_json::Value::Null,
            session_open: false,
        }
    }
}

impl PreviewModel {
    /// 启动旁车进程（幂等）。失败给出可诊断错误。
    pub fn ensure_client(&mut self) -> Result<(), String> {
        if self.client.as_ref().is_some_and(SessionClient::is_alive) {
            return Ok(());
        }
        self.client = None;
        let script = crate::resources::session_host().ok_or("找不到 tools/session-host.mjs；请在 AutoPub 仓库内启动或设置 AUTOPUB_SESSION_HOST_FILE")?;
        let node = crate::resources::node();
        let client = SessionClient::spawn(&node, &script, &crate::resources::sidecar_env())
            .map_err(|error| format!("无法启动出版会话旁车（{node} {}）：{error}", script.display()))?;
        self.client = Some(client);
        Ok(())
    }

    fn send(&mut self, op: &'static str, args: serde_json::Value, kind: Pending) -> Option<u64> {
        let client = self.client.as_ref()?;
        let id = client.send(op, args);
        self.pending.insert(id, kind);
        Some(id)
    }

    /// 打开一份文档：`source` 为 None 时旁车从 `source_path` 读取。资源根为
    /// `source_path` 所在目录；未命名稿用调用方给的草稿目录里的占位路径。
    pub fn open(&mut self, source_path: PathBuf, source: Option<String>, filename: Option<String>, template: &str, params: serde_json::Value) {
        if let Err(error) = self.ensure_client() {
            self.status = Status::Error;
            self.diagnostics = vec![Diag { code: "E_HOST_SPAWN".into(), message: error, node_id: None, detail: json!({}), key: None }];
            return;
        }
        let reopening = self.session_open;
        self.session_open = false;
        self.epoch += 1;
        self.pending.clear();
        if reopening {
            self.send("close", json!({}), Pending::Close);
        }
        self.requested.clear();
        self.pages.clear();
        self.wanted_pages = vec![1];
        self.revision_texts.clear();
        self.pending_text = None;
        self.awaiting_edit = None;
        self.edited_at = None;
        self.revision = 0;
        self.status = Status::Pending;
        self.diagnostics = vec![];
        self.display = None;
        self.outline = vec![];
        self.engine = None;
        self.auto_identity = serde_json::Value::Null;
        self.source_path = Some(source_path.clone());
        self.filename = filename.unwrap_or_else(|| source_path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| "untitled.ad".into()));
        self.template = template.to_string();
        self.params = params.clone();
        self.send(
            "open",
            json!({ "sourcePath": source_path, "source": source, "template": template, "params": params }),
            Pending::Open,
        );
        self.last_poll = Some(Instant::now());
    }

    /// 记录源稿变更；相邻编辑在 `debounce` 内合并，由 `tick` 发出。
    pub fn edit(&mut self, text: &str) {
        if self.pending_text.as_deref() == Some(text) {
            return;
        }
        self.pending_text = Some(text.to_string());
        if self.edited_at.is_none() {
            self.edited_at = Some(Instant::now());
        }
    }

    /// 立即提交待发送的源稿。
    pub fn flush_edit(&mut self) {
        self.edited_at = None;
    }

    /// 切换方案：正文不变，模板或参数变化产生新版本。
    pub fn set_preset(&mut self, template: &str, params: serde_json::Value, text: Option<&str>) {
        if self.template == template && self.params == params && text.is_none() {
            return;
        }
        self.template = template.to_string();
        self.params = params;
        if let Some(text) = text {
            self.pending_text = Some(text.to_string());
        }
        self.edited_at = None;
    }

    /// 周期驱动：提交合并后的编辑、轮询状态、按需取页。
    pub fn tick(&mut self) -> Vec<PreviewEvent> {
        let now = Instant::now();
        let mut events = vec![];
        if let (Some(client), Some(text)) = (self.client.as_ref(), self.pending_text.clone()) {
            let due = self.edited_at.map_or(true, |at| now.duration_since(at) >= self.debounce);
            if due {
                let id = client.send(
                    "edit",
                    json!({ "source": text, "filename": self.filename, "template": self.template, "params": self.params }),
                );
                self.pending.insert(id, Pending::Edit { text });
                self.awaiting_edit = Some(id);
                self.pending_text = None;
                self.edited_at = None;
                self.status = Status::Pending;
            }
        }
        if self.session_open && self.last_poll.map_or(true, |at| now.duration_since(at) >= self.poll_interval) {
            self.last_poll = Some(now);
            self.send("state", json!({}), Pending::State);
        }
        let replies = self.drain_replies();
        events.extend(self.on_reply(replies));
        events
    }

    fn drain_replies(&mut self) -> Vec<crate::session::Reply> {
        match self.client.as_ref() {
            Some(client) => client.drain(),
            None => vec![],
        }
    }

    /// 处理旁车应答；不认识或过期纪元的请求号直接丢弃。
    pub fn on_reply(&mut self, replies: Vec<crate::session::Reply>) -> Vec<PreviewEvent> {
        let mut events = vec![];
        for reply in replies {
            let Some(kind) = self.pending.remove(&reply.id) else { continue };
            if let Pending::Page { revision, number } = &kind {
                if !self.wanted_pages.contains(number)
                    || self.display.as_ref().map(|d| d.revision) != Some(*revision) {
                    continue;
                }
            }
            let revision_before = self.display.as_ref().map(|d| d.revision);
            match (kind, reply.result) {
                (Pending::Open, Ok(result)) => {
                    self.session_open = true;
                    self.engine = result["engine"].as_str().map(str::to_string);
                    if !result["autoIdentity"].is_null() {
                        self.auto_identity = result["autoIdentity"].clone();
                    }
                    self.apply_outline(&result["outline"]);
                    self.revision = u64::try_from(result["revision"].as_i64().unwrap_or(0)).unwrap_or(0);
                    self.status = Status::Pending;
                    self.last_poll = None;
                    events.push(PreviewEvent::Opened);
                }
                (Pending::Edit { text }, Ok(result)) => {
                    let Some(revision) = result["revision"].as_u64() else { continue };
                    self.revision_texts.insert(revision, text);
                    if self.awaiting_edit != Some(reply.id) {
                        continue;
                    }
                    self.awaiting_edit = None;
                    self.revision = revision;
                    self.status = Status::Pending;
                    self.last_poll = None;
                }
                (Pending::State, Ok(result)) => {
                    self.apply_state(&result);
                }
                (Pending::Page { revision, number }, Ok(result)) => {
                    if self.display.as_ref().map(|d| d.revision) == Some(revision) {
                        if let Some(png) = result["png"].as_str() {
                            self.pages.insert(
                                (revision, number),
                                Page { tag: result["tag"].as_str().unwrap_or("").to_string(), data_url: format!("data:image/png;base64,{png}").into() },
                            );
                        }
                        events.push(PreviewEvent::Page { number });
                    }
                }
                (Pending::Pdf { revision }, Ok(result)) => {
                    if self.display_is_current() && self.revision == revision {
                        use base64::Engine as _;
                        let pdf = base64::engine::general_purpose::STANDARD.decode(result["pdf"].as_str().unwrap_or("")).unwrap_or_default();
                        events.push(PreviewEvent::Pdf {
                            pdf,
                            hash: result["hash"].as_str().unwrap_or("").to_string(),
                            manifest_hash: result["manifestHash"].as_str().unwrap_or("").to_string(),
                            revision,
                        });
                    }
                }
                (Pending::Close, Ok(result)) => events.push(PreviewEvent::Closed { released: result["released"].as_bool().unwrap_or(false) }),
                (Pending::Outline { doc_revision }, Ok(result)) => events.push(PreviewEvent::Outline { doc_revision, result }),
                (Pending::Snapshot { revision }, Ok(result)) => {
                    if let Some(source) = result["source"].as_str() {
                        self.revision_texts.insert(revision, source.to_string());
                        events.push(PreviewEvent::Snapshot { revision, source: source.to_string() });
                    }
                }
                (kind, Err(error)) => {
                    let op = match kind {
                        Pending::Open => "open",
                        Pending::Edit { .. } => "edit",
                        Pending::State => "state",
                        Pending::Page { .. } => "page",
                        Pending::Pdf { .. } => "pdf",
                        Pending::Close => "close",
                        Pending::Outline { .. } => "outline",
                        Pending::Snapshot { .. } => "snapshot",
                    };
                    events.push(PreviewEvent::Failed { op, error });
                }
            }
            if self.display.as_ref().map(|d| d.revision) != revision_before {
                events.push(PreviewEvent::State);
            }
        }
        events
    }

    fn apply_outline(&mut self, outline: &serde_json::Value) {
        self.outline = serde_json::from_value(outline["headings"].clone()).unwrap_or_default();
        self.outline_fallback = outline["fallback"].as_bool().unwrap_or(false);
        self.outline_diags = serde_json::from_value(outline["diagnostics"].clone()).unwrap_or_default();
    }

    fn apply_state(&mut self, state: &serde_json::Value) {
        let Some(revision) = state["revision"].as_u64() else { return };
        if revision < self.revision {
            return;
        }
        self.revision = revision;
        self.status = serde_json::from_value(state["status"].clone()).unwrap_or(Status::Idle);
        self.diagnostics = serde_json::from_value(state["diagnostics"].clone()).unwrap_or_default();
        if let Some(engine) = state["engine"].as_str() {
            self.engine = Some(engine.to_string());
        }
        if !state["autoIdentity"].is_null() {
            self.auto_identity = state["autoIdentity"].clone();
        }
        if !state["display"].is_null() {
            if let Ok(display) = serde_json::from_value::<DisplayRaw>(state["display"].clone()) {
                let changed = self.display.as_ref().map_or(true, |d| d.revision != display.revision);
                self.display = Some(Display {
                    revision: display.revision,
                    pages: display.pages,
                    origins: display.origins,
                    manifest_hash: display.manifest_hash,
                    pdf_hash: display.pdf_hash,
                    timings: display.timings,
                    manifest: display.manifest,
                });
                if changed {
                    // 版本换代：旧版本页图整体失效，缓存只保留当前版本。
                    self.pages.retain(|(revision, _), _| *revision == display.revision);
                    self.requested.retain(|(revision, _)| *revision == display.revision);
                }
            }
        }
    }

    /// 请求源稿大纲；`doc_revision` 原样带回，调用方据此丢弃过期结果。
    pub fn request_outline(&mut self, text: &str, doc_revision: u64) -> bool {
        self.send("outline", json!({ "source": text, "filename": self.filename }), Pending::Outline { doc_revision }).is_some()
    }

    /// 某个排版修订对应的源稿快照；没有缓存时向旁车请求，结果以
    /// `PreviewEvent::Snapshot` 返回，过期修订返回 `Failed { op: "snapshot" }`。
    pub fn snapshot_text(&mut self, revision: u64) -> Option<String> {
        self.revision_texts.get(&revision).cloned()
    }

    /// 只读查看某个修订的源稿快照（视图里判断诊断能否定位时用）。
    pub fn peek_snapshot_text(&self, revision: u64) -> Option<String> {
        self.revision_texts.get(&revision).cloned()
    }

    pub fn request_snapshot(&mut self, revision: u64) -> bool {
        self.send("snapshot", json!({ "revision": revision }), Pending::Snapshot { revision }).is_some()
    }

    /// 为当前显示版本的所需页发起页图请求（去重）。
    pub fn request_visible_pages(&mut self) {
        let Some(display) = &self.display else { return };
        let revision = display.revision;
        let total = display.pages.len() as u32;
        let wanted: Vec<u32> = self.wanted_pages.iter().copied().filter(|n| *n >= 1 && *n <= total).collect();
        let keep = |r: u64, n: u32| r == revision && wanted.contains(&n);
        self.pages.retain(|&(r,n),_| keep(r,n));
        self.requested.retain(|&(r,n)| keep(r,n));
        // Drop old request IDs as well. A page may leave and re-enter while its
        // original render is still in flight, even within the same revision.
        self.pending.retain(|_,p| !matches!(p,Pending::Page{revision:r,number:n} if !keep(*r,*n)));
        for number in wanted {
            if self.pages.contains_key(&(revision, number)) || self.requested.contains(&(revision, number)) {
                continue;
            }
            let etag = self.pages.get(&(revision, number)).map(|p| p.tag.clone());
            let args = json!({ "revision": revision, "number": number, "etag": etag });
            if self.send("page", args, Pending::Page { revision, number }).is_some() {
                self.requested.insert((revision, number));
            }
        }
    }

    pub fn page(&self, number: u32) -> Option<&Page> {
        let revision = self.display.as_ref()?.revision;
        self.pages.get(&(revision, number))
    }

    /// 当前显示是否就是当前请求版本（否则展示的是旧版本）。
    pub fn display_is_current(&self) -> bool {
        self.pending_text.is_none() && self.awaiting_edit.is_none()
            && self.display.as_ref().map(|d| d.revision) == Some(self.revision) && self.status.exportable()
    }

    /// 请求当前显示版本的 PDF；结果以 `PreviewEvent::Pdf` 返回。
    pub fn request_pdf(&mut self) -> bool {
        let Some(revision) = self.display.as_ref().map(|d| d.revision) else { return false };
        if !self.display_is_current() {
            return false;
        }
        self.send("pdf", json!({ "revision": revision }), Pending::Pdf { revision }).is_some()
    }

    /// 关闭会话：会话、工作进程与本次临时产物由旁车回收。
    pub fn close(&mut self) {
        self.epoch += 1;
        self.pending.clear();
        if self.session_open {
            self.session_open = false;
            self.send("close", json!({}), Pending::Close);
        }
        self.pending_text = None;
        self.edited_at = None;
        self.awaiting_edit = None;
        self.pages.clear();
        self.requested.clear();
        self.display = None;
        self.engine = None;
        self.auto_identity = serde_json::Value::Null;
        self.status = Status::Idle;
    }

    pub fn shutdown(&mut self) {
        self.close();
        if let Some(client) = self.client.as_mut() {
            client.shutdown();
        }
        self.client = None;
    }

    /// 当前显示版本的来源映射。
    pub fn origins(&self) -> &[Origin] {
        self.display.as_ref().map(|d| d.origins.as_slice()).unwrap_or(&[])
    }

    pub fn headings(&self) -> &[Heading] {
        &self.outline
    }

    /// 测试用：不经旁车直接登记一个待应答请求，返回请求号。
    #[cfg(test)]
    fn test_enqueue(&mut self, kind: Pending) -> u64 {
        static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1_000_000);
        let id = NEXT.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        self.pending.insert(id, kind);
        id
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn state(revision: u64, status: &str, display_revision: u64, pages: usize) -> serde_json::Value {
        json!({
            "revision": revision, "status": status, "diagnostics": [],
            "display": { "revision": display_revision, "manifestHash": "m", "pdfHash": "p",
                "pages": (1..=pages).map(|n| json!({ "number": n, "width": 595.28, "height": 841.89 })).collect::<Vec<_>>(),
                "origins": [] }
        })
    }

    fn page_reply(id: u64, tag: &str, png: Option<&str>) -> crate::session::Reply {
        crate::session::Reply { id, result: Ok(json!({ "tag": tag, "revision": 1, "number": 1, "png": png })) }
    }

    /// P-02（客户端）：版本换代后，旧修订晚到的页图与 PDF 一律丢弃。
    #[test]
    fn stale_page_and_pdf_replies_are_dropped_after_the_display_moves() {
        let mut model = PreviewModel::default();
        model.apply_state(&state(1, "success", 1, 4));
        let old_page = model.test_enqueue(Pending::Page { revision: 1, number: 1 });
        let old_pdf = model.test_enqueue(Pending::Pdf { revision: 1 });
        let new_page = model.test_enqueue(Pending::Page { revision: 2, number: 1 });

        // 新版本完成排版，显示切到修订 2。
        model.apply_state(&state(2, "success", 2, 4));
        assert!(model.display_is_current());
        let events = model.on_reply(vec![
            page_reply(old_page, "\"old\"", Some("b2xk")),
            page_reply(new_page, "\"new\"", Some("bmV3")),
            crate::session::Reply { id: old_pdf, result: Ok(json!({ "pdf": "", "hash": "h", "manifestHash": "m" })) },
        ]);
        assert!(model.page(1).is_some());
        assert_eq!(model.page(1).unwrap().tag, "\"new\"", "旧修订的页图不能覆盖当前页");
        assert!(!events.iter().any(|e| matches!(e, PreviewEvent::Pdf { .. })), "旧修订的 PDF 不能导出");
        assert!(model.pages.keys().all(|(revision, _)| *revision == 2), "缓存只保留当前版本");
    }

    /// P-03（客户端）：当前版失败时显示仍是上次成功页，但不可导出。
    #[test]
    fn failed_revision_keeps_last_good_pages_and_blocks_export() {
        let mut model = PreviewModel::default();
        model.apply_state(&state(1, "success", 1, 4));
        let page = model.test_enqueue(Pending::Page { revision: 1, number: 1 });
        model.on_reply(vec![page_reply(page, "\"v1\"", Some("dg=="))]);
        assert!(model.display_is_current());
        assert!(!model.request_pdf(), "没有旁车时不发请求");

        model.apply_state(&json!({ "revision": 2, "status": "error",
            "diagnostics": [{ "code": "E_REF_DANGLING", "message": "unknown node" }] }));
        assert_eq!(model.display.as_ref().unwrap().revision, 1, "显示保留上次成功版");
        assert!(!model.display_is_current(), "当前版失败，旧页必须带版本标记");
        assert!(!model.request_pdf(), "失败版不可导出");
        assert_eq!(model.diagnostics[0].code, "E_REF_DANGLING");
        assert!(model.page(1).is_some(), "上次成功页仍可查看");

        // 修复后进入新成功版。
        model.apply_state(&state(3, "success", 3, 4));
        assert!(model.display_is_current());
        assert!(model.page(1).is_none(), "版本换代后旧页图失效，等待新页");
    }

    /// 处理中的修订同样不可导出。
    #[test]
    fn pending_revision_is_not_exportable() {
        let mut model = PreviewModel::default();
        model.apply_state(&state(1, "success", 1, 4));
        assert!(model.display_is_current());
        model.apply_state(&state(2, "pending", 1, 4));
        assert!(!model.display_is_current());
        assert!(!model.request_pdf());
    }

    #[test]
    fn local_edit_blocks_old_pdf_before_debounce_and_until_acknowledged() {
        use crate::session::Reply;
        let mut model = PreviewModel::default();
        model.apply_state(&state(1, "success", 1, 4));
        let pdf = model.test_enqueue(Pending::Pdf { revision: 1 });
        model.edit("修订🙂");
        assert!(!model.display_is_current());
        assert!(model.on_reply(vec![Reply { id: pdf, result: Ok(json!({"pdf":"b2xk"})) }]).is_empty());
        let text = model.pending_text.take().unwrap();
        let first = model.test_enqueue(Pending::Edit { text });
        let last = model.test_enqueue(Pending::Edit { text: "新稿".into() });
        model.awaiting_edit = Some(last);
        model.apply_state(&state(1, "success", 1, 4));
        assert!(!model.display_is_current());
        model.on_reply(vec![Reply { id: last, result: Ok(json!({"revision": 4})) }]);
        assert!(!model.display_is_current());
        model.on_reply(vec![Reply { id: first, result: Ok(json!({"revision": 3})) }]);
        model.apply_state(&state(3, "success", 3, 4));
        assert_eq!(model.revision, 4);
        assert!(!model.display_is_current());
        model.apply_state(&state(4, "success", 4, 4));
        assert_eq!(model.peek_snapshot_text(3).as_deref(), Some("修订🙂"));
        assert_eq!(model.peek_snapshot_text(4).as_deref(), Some("新稿"));
        assert!(model.display_is_current());
    }

    /// P-02（客户端）：换文件后旧会话的迟回应答被忽略。
    #[test]
    fn replies_from_the_previous_document_are_ignored() {
        let mut model = PreviewModel::default();
        model.apply_state(&state(7, "success", 7, 2));
        let late = model.test_enqueue(Pending::Page { revision: 7, number: 1 });
        model.pending_text = Some("旧文档的未发送编辑".into());
        model.close();
        assert!(model.pending.is_empty(), "旧会话的请求号全部作废");
        assert_eq!(model.pending_text, None);
        assert!(model.display.is_none());
        let events = model.on_reply(vec![page_reply(late, "\"old\"", Some("b2xk"))]);
        assert!(!events.iter().any(|e| matches!(e, PreviewEvent::Page { .. })));
        assert!(model.pages.is_empty());
        assert_eq!(model.epoch, 1);
    }

    /// 页图缓存有界：只为需要的页发请求，已缓存的页不重复请求。
    #[test]
    fn page_window_handles_padding_zoom_gap_and_mixed_sizes() {
        let mut pages: Vec<_> = (1..=30).map(|number| PageInfo {number,width:600.,height:800.}).collect();
        let view = PageWindow::at(&pages, 14.*824.+24., 800., 1.,24.);
        assert_eq!(view.visible,vec![15]);
        assert_eq!(view.wanted,vec![15,14,16]);
        assert_eq!(PageWindow::at(&pages,0.,0.,1.,24.).wanted,vec![1,2]);
        assert_eq!(PageWindow::at(&pages,90000.,500.,1.,24.).wanted,vec![30,29]);
        assert_eq!(PageWindow::at(&pages,826.,2.,1.,24.).visible,vec![1]);
        assert_eq!(PageWindow::at(&pages,0.,900.,0.5,24.).visible,vec![1,2,3]);
        pages[0].height = 100.;
        assert_eq!(PageWindow::at(&pages,148.,800.,1.,24.).visible,vec![2]);
        assert_eq!(PageWindow::at(&[],0.,900.,1.,24.),PageWindow::default());
    }

    #[test]
    fn page_window_visible_ready_before_neighbours_and_late_responses_are_discarded() {
        let mut model = PreviewModel::default();
        model.apply_state(&state(1,"success",1,30));
        let view = PageWindow {visible:vec![15], wanted:vec![15,14,16]};
        model.wanted_pages = view.wanted.clone();
        let take = |model:&mut PreviewModel,n|model.test_enqueue(Pending::Page{revision:1,number:n});
        let focus = take(&mut model,15);
        let late = take(&mut model,16);
        assert!(!view.ready(&model));
        model.on_reply(vec![page_reply(focus,"current",Some("dg=="))]);
        assert!(view.ready(&model));
        model.requested.insert((1,16));
        model.wanted_pages = vec![30,29];
        model.request_visible_pages();
        assert!(model.pages.is_empty() && model.requested.is_empty());
        model.wanted_pages = view.wanted.clone();
        let again = take(&mut model,16);
        model.on_reply(vec![page_reply(again,"new",Some("dg==")),page_reply(late,"stale",Some("cw=="))]);
        assert_eq!(model.page(16).unwrap().tag,"new");
        model.apply_state(&state(2,"success",2,30));
        assert!(model.pages.is_empty());
        assert!(!view.ready(&model));
    }

    #[test]
    fn page_cache_is_bounded_to_wanted_pages_of_the_display_revision() {
        let mut model = PreviewModel::default();
        model.wanted_pages = vec![1, 2, 99];
        model.apply_state(&state(1, "success", 1, 4));
        model.request_visible_pages();
        assert!(model.requested.is_empty(), "没有旁车时不登记请求");
        let page = model.test_enqueue(Pending::Page { revision: 1, number: 2 });
        model.on_reply(vec![page_reply(page, "\"v1\"", Some("dg=="))]);
        assert!(model.page(2).is_some());
    }
}

#[derive(Deserialize)]
struct DisplayRaw {
    revision: u64,
    pages: Vec<PageInfo>,
    #[serde(default)]
    origins: Vec<Origin>,
    #[serde(rename = "manifestHash", default)]
    manifest_hash: String,
    #[serde(rename = "pdfHash", default)]
    pdf_hash: String,
    #[serde(default)]
    timings: serde_json::Value,
    #[serde(default)]
    manifest: serde_json::Value,
}
