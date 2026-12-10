//! PLAN-001 AutoUI 原生预览与定位探针。
//!
//! 在 AutoUI 原生窗口里展示 AutoDown 085 会话的真实页图，验证翻页/滚动/倍率、
//! 鼠标与键盘锚点回跳、编辑器文本与撤销、原生打开/保存对话框及关闭回收。
//! `--auto --out <dir>` 时由独立脚本线程通过 Win32 消息驱动同一窗口并把证据
//! 写入 `<dir>/events.jsonl`；不带参数时是可手动操作的同界面探针。

use auto_pub::anchors::{hit_anchor, page_top, Origin};
use auto_pub::evidence::Evidence;
use auto_pub::preview::{PreviewEvent, PreviewModel, Status};
use auto_pub::wininput;
use auto_ui_runtime::ui::code_editor;
use auto_ui_runtime::ui::view::{PointerMoveHandler, ScrollMetrics};
use auto_ui_runtime::ui::{Component, View};
use serde_json::json;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const EDITOR_KEY: &str = "autopub-probe-editor";
const PAGE_GAP: f32 = 24.0;

#[derive(Clone, Debug)]
enum Msg {
    Tick,
    Zoom(f32),
    FitWidth,
    Actual,
    PageMove(u32, f32, f32),
    RootMove(f32, f32),
    PageClick(u32),
    Scrolled(ScrollMetrics),
    EditorChanged,
    PrevAnchor,
    NextAnchor,
    AnchorToSource,
    DialogOpen,
    DialogSave,
    Reopen,
}

#[derive(Clone, Copy, Debug)]
enum Script {
    SetZoom(f32),
    SetScroll(f32),
    DialogOpen,
    DialogSave,
    EditAndClose,
    FocusEditor,
    Exit,
}

/// 脚本线程与界面线程共享的观测量。
#[derive(Default)]
struct Shared {
    hwnd: Option<isize>,
    dpi: u32,
    client: (i32, i32),
    sidecar_pid: u32,
    pages_loaded: bool,
    display_revision: Option<u64>,
    page_tags: Vec<(u32, String)>,
    pointer: Option<(u32, f32, f32)>,
    hits: Vec<serde_json::Value>,
    selected: Option<String>,
    editor_len: usize,
    cursor: Option<(usize, usize, usize)>,
    preedit: Option<String>,
    dialog: Option<serde_json::Value>,
    events: Vec<serde_json::Value>,
    status: String,
    moves: u32,
    ticks: u32,
    root_moves: u32,
    scroll_y: f32,
    editor_focused: bool,
    root_last: Option<(f32, f32)>,
}

struct Probe {
    model: PreviewModel,
    zoom: f32,
    fit_width: bool,
    scroll_y: f32,
    viewport_w: f32,
    pointer: Option<(u32, f32, f32)>,
    selected: Option<usize>,
    editor_text: String,
    log: String,
    settled: Option<(u64, Status)>,
    evidence: Option<Arc<Evidence>>,
    shared: Arc<Mutex<Shared>>,
    commands: Arc<Mutex<Vec<Script>>>,
    reopen_at: Option<Instant>,
}

impl std::fmt::Debug for Probe {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Probe").field("zoom", &self.zoom).finish()
    }
}

/// 带文字的按钮（`View::button` 接受 `(String, Msg)`）。
fn btn(label: &str, msg: Msg) -> View<Msg> {
    View::button_styled(label.to_string(), msg, "text-neutral-900")
}

fn page_geometry(model: &PreviewModel, number: u32) -> (f32, f32) {
    model.display.as_ref().and_then(|d| d.page(number)).map(|p| (p.width, p.height)).unwrap_or((595.28, 841.89))
}

/// UTF-16 偏移 →（0 起行号，行内字符列）。
fn locate(text: &str, utf16_offset: u64) -> (usize, usize) {
    let mut start = 0u64;
    for (index, line) in text.split_inclusive('\n').enumerate() {
        let end = start + line.encode_utf16().count() as u64;
        if utf16_offset < end || line.ends_with('\n') == false && index + 1 == text.split_inclusive('\n').count() {
            let units: Vec<u16> = line.encode_utf16().take((utf16_offset.saturating_sub(start)) as usize).collect();
            return (index, String::from_utf16_lossy(&units).chars().count());
        }
        start = end;
    }
    (0, 0)
}

impl Probe {
    fn record(&mut self, kind: &str, data: serde_json::Value) {
        self.note(format!("{kind}: {data}"));
        let event = json!({ "kind": kind, "data": data });
        if let Some(evidence) = &self.evidence {
            evidence.log(kind, data.clone());
        }
        self.shared.lock().map(|mut s| s.events.push(event)).ok();
    }

    fn note(&mut self, line: impl AsRef<str>) {
        self.log = format!("{}\n{}", line.as_ref(), self.log);
        if self.log.len() > 5000 {
            self.log.truncate(5000);
        }
    }

    fn apply_hit(&mut self, page: u32, x: f32, y: f32, path: &str) {
        let origins: Vec<Origin> = self.model.origins().to_vec();
        let Some((index, dy)) = hit_anchor(&origins, page, x, y) else {
            self.record("hit.miss", json!({ "path": path, "page": page, "pt": [x, y] }));
            return;
        };
        let origin = origins[index].clone();
        self.selected = Some(index);
        let record = json!({
            "path": path, "page": page, "pt": [x, y], "dy": dy,
            "key": origin.key, "node": origin.node, "occurrence": origin.occurrence,
            "anchorPt": [origin.x, origin.y],
            "source": origin.origin.as_ref().map(|o| json!({ "file": o.file, "precision": o.precision, "line": o.line,
                "start": o.start, "end": o.end })),
            "displayRevision": self.model.display.as_ref().map(|d| d.revision),
        });
        self.record("hit", record.clone());
        self.shared.lock().map(|mut s| s.hits.push(record)).ok();
    }

    fn move_selection(&mut self, step: i32) {
        let total = self.model.origins().len();
        if total == 0 {
            return;
        }
        let current = self.selected.map_or(if step > 0 { total - 1 } else { 0 }, |i| i);
        let next = (current as i32 + step).rem_euclid(total as i32) as usize;
        self.selected = Some(next);
        let origin = self.model.origins()[next].clone();
        self.shared.lock().map(|mut s| s.selected = Some(origin.occurrence.clone())).ok();
        self.record("select.keyboard", json!({ "key": origin.key, "occurrence": origin.occurrence, "page": origin.page, "anchorPt": [origin.x, origin.y] }));
        self.reveal(origin.page, origin.y);
    }

    fn reveal(&mut self, page: u32, y_pt: f32) {
        let (_, h) = page_geometry(&self.model, page);
        self.scroll_y = page_top(page, h, self.zoom, PAGE_GAP) + (y_pt * self.zoom - 160.0).max(0.0);
    }

    fn anchor_to_source(&mut self) {
        let Some(origin) = self.selected.and_then(|i| self.model.origins().get(i).cloned()) else { return };
        let Some(range) = origin.origin else { return };
        let text = code_editor::code_editor_text(EDITOR_KEY).unwrap_or_default();
        // AutoDown 的 `range.line` 是 1 起的行号；按 `start` 偏移定位到标题行首。
        let (line, col) = (locate(&text, range.start.utf16).0, 0);
        let line = line.min(text.lines().count().saturating_sub(1));
        code_editor::code_editor_set_cursor(EDITOR_KEY, line, col);
        self.record("jump.source", json!({ "from": { "key": origin.key, "occurrence": origin.occurrence, "page": origin.page },
            "sourceStart": range.start, "line0": line, "col": col, "cursor": code_editor::code_editor_cursor(EDITOR_KEY) }));
    }

    fn dialog(&mut self, save: bool) {
        let answer = if save { auto_ui_runtime::ui::dialog::save("probe.ad") } else { auto_ui_runtime::ui::dialog::open(".ad, .md") };
        let result = json!({ "kind": if save { "save" } else { "open" }, "path": answer, "cancelled": answer.is_empty() });
        self.record("dialog", result.clone());
        self.shared.lock().map(|mut s| s.dialog = Some(result)).ok();
    }

    fn poll(&mut self) {
        if let Some(deadline) = self.reopen_at {
            if Instant::now() >= deadline {
                self.reopen_at = None;
                self.open_sample();
            }
        }
        for event in self.model.tick() {
            match event {
                PreviewEvent::Failed { op, error } => {
                    // 显示版本换代后，旧版本的页图请求返回 E_PREVIEW_STALE 属于正常竞争。
                    if op == "page" && error.code == "E_PREVIEW_STALE" {
                        continue;
                    }
                    self.record("session.failed", json!({ "op": op, "code": error.code, "message": error.message, "details": error.details }));
                }
                PreviewEvent::Closed { released } => self.record("session.closed", json!({ "released": released, "sidecarPid": self.model.client.as_ref().map(|c| c.pid) })),
                _ => {}
            }
        }
        let settled = Some((self.model.revision, self.model.status)).filter(|(_, s)| !s.in_progress() && *s != Status::Idle);
        if settled.is_some() && settled != self.settled {
            self.settled = settled;
            self.record("layout.settled", json!({ "revision": self.model.revision, "status": format!("{:?}", self.model.status),
                "pages": self.model.display.as_ref().map(|d| d.pages.len()),
                "pdfHash": self.model.display.as_ref().map(|d| d.pdf_hash.clone()),
                "timingsMs": self.model.display.as_ref().map(|d| d.timings["total"]["ms"].clone()),
                "diagnostics": self.model.diagnostics.iter().map(|d| d.code.clone()).collect::<Vec<_>>() }));
        }
        let total = self.model.display.as_ref().map_or(0, |d| d.pages.len() as u32);
        self.model.wanted_pages = (1..=total).collect();
        self.model.request_visible_pages();
        let mut tags = vec![];
        let mut ready = total > 0;
        for page in self.model.display.iter().flat_map(|d| d.pages.iter()) {
            match self.model.page(page.number) {
                Some(image) => tags.push((page.number, image.tag.trim_matches('"').to_string())),
                None => ready = false,
            }
        }
        let text = code_editor::code_editor_text(EDITOR_KEY).unwrap_or_default();
        let preedit = code_editor::code_editor_with(EDITOR_KEY, |core| core.preedit()).flatten();
        let mut found_window = None;
        if self.shared.lock().map(|s| s.hwnd.is_none()).unwrap_or(false) {
            if let Some(hwnd) = wininput::find_main_window() {
                let counter_installed = wininput::install_counter(hwnd);
                let dpi = wininput::window_dpi(hwnd);
                let size = wininput::client_size(hwnd);
                found_window = Some((hwnd, dpi, (size.width, size.height)));
                self.record("window", json!({ "dpi": dpi, "scale": dpi as f32 / 96.0, "clientPhysical": [size.width, size.height],
                    "backend": "auto-ui-runtime HostBackend::Iced", "messageCounterInstalled": counter_installed }));
            }
        }
        let mut shared = self.shared.lock().expect("shared");
        if let Some((hwnd, dpi, size)) = found_window {
            shared.hwnd = Some(hwnd);
            shared.dpi = dpi;
            shared.client = size;
        }
        shared.pages_loaded = ready;
        shared.page_tags = tags;
        shared.status = self.status_line();
        shared.pointer = self.pointer;
        shared.editor_len = text.chars().count();
        shared.cursor = code_editor::code_editor_cursor(EDITOR_KEY);
        shared.preedit = preedit;
        shared.scroll_y = self.scroll_y;
        shared.editor_focused = code_editor::code_editor_with(EDITOR_KEY, |core| core.is_focused()).unwrap_or(false);
        shared.sidecar_pid = self.model.client.as_ref().map(|c| c.pid).unwrap_or(0);
        shared.display_revision = self.model.display.as_ref().map(|d| d.revision);
    }

    fn status_line(&self) -> String {
        let model = &self.model;
        format!(
            "rev {} {:?}{} · 页 {} · 缩放 {:.0}%{} · 滚动 {:.0}",
            model.revision,
            model.status,
            if model.display_is_current() || model.display.is_none() { String::new() } else { format!("（显示的是 rev {} 的旧页面）", model.display.as_ref().map_or(0, |d| d.revision)) },
            model.display.as_ref().map_or(0, |d| d.pages.len()),
            self.zoom * 100.0,
            if self.fit_width { " 适合宽度" } else { "" },
            self.scroll_y,
        )
    }

    fn open_sample(&mut self) {
        let sample = auto_pub::resources::sample("paper.ad").expect("找不到 AutoDown 样稿 paper.ad");
        self.model.open(sample, None, None, "academic", json!({ "columns": "2" }));
    }
}

impl Component for Probe {
    type Msg = Msg;

    fn on(&mut self, msg: Self::Msg) {
        match msg {
            Msg::Tick => {
                self.shared.lock().map(|mut s| s.ticks += 1).ok();
                let commands: Vec<Script> = std::mem::take(&mut *self.commands.lock().expect("commands"));
                for command in commands {
                    match command {
                        Script::SetZoom(zoom) => self.zoom = zoom,
                        Script::SetScroll(y) => auto_pub::scroll_page_pane_to(0.0, y),
                        Script::FocusEditor => {
                            let _ = code_editor::code_editor_with(EDITOR_KEY, |core| core.set_focused(true));
                            self.record("editor.focus", json!({ "explicit": true }));
                        }
                        Script::DialogOpen => self.dialog(false),
                        Script::DialogSave => self.dialog(true),
                        Script::EditAndClose => {
                            let text = format!("{}<!-- probe -->\n", self.editor_text);
                            code_editor::code_editor_set_text(EDITOR_KEY, &text);
                            self.editor_text = text.clone();
                            self.model.edit(&text);
                            self.model.flush_edit();
                            self.model.tick();
                            self.model.close();
                            self.reopen_at = Some(Instant::now() + Duration::from_millis(1500));
                            self.record("session.editing", json!({ "revisionBeforeClose": self.model.revision, "chars": text.chars().count() }));
                        }
                        Script::Exit => {
                            self.model.shutdown();
                            std::process::exit(0);
                        }
                    }
                }
                self.poll();
            }
            Msg::Zoom(delta) => {
                self.zoom = (self.zoom * delta).clamp(0.25, 4.0);
                self.fit_width = false;
                self.record("zoom", json!({ "zoom": self.zoom, "revision": self.model.display.as_ref().map(|d| d.revision) }));
            }
            Msg::FitWidth => {
                self.fit_width = true;
                let (w, _) = page_geometry(&self.model, 1);
                if self.viewport_w > 0.0 {
                    self.zoom = ((self.viewport_w - 72.0) / w).clamp(0.1, 4.0);
                }
                let _ = w;
            }
            Msg::Actual => {
                self.zoom = 1.0;
                self.fit_width = false;
            }
            Msg::RootMove(x, y) => {
                self.shared.lock().map(|mut s| {
                    s.root_moves += 1;
                    s.root_last = Some((x, y));
                }).ok();
            }
            Msg::PageMove(page, x, y) => {
                self.shared.lock().map(|mut s| s.moves += 1).ok();
                self.pointer = Some((page, x, y));
                self.shared.lock().map(|mut s| s.pointer = Some((page, x, y))).ok();
            }
            Msg::PageClick(page) => {
                let (x, y) = self.pointer.filter(|(p, _, _)| *p == page).map_or((0.0, 0.0), |(_, x, y)| (x, y));
                self.apply_hit(page, x, y, "mouse");
            }
            Msg::Scrolled(metrics) => {
                // 只读实测滚动位置；程序化滚动由 page_pane_scroll 单独维护，避免互相覆盖。
                self.viewport_w = metrics.viewport_w;
                self.scroll_y = metrics.offset_y.max(0.0);
                if self.fit_width {
                    let (w, _) = page_geometry(&self.model, 1);
                    self.zoom = ((metrics.viewport_w - 72.0) / w).clamp(0.1, 4.0);
                }
            }
            Msg::EditorChanged => {
                let text = code_editor::code_editor_text(EDITOR_KEY).unwrap_or_default();
                self.editor_text = text.clone();
                self.model.edit(&text);
            }
            Msg::PrevAnchor => self.move_selection(-1),
            Msg::NextAnchor => self.move_selection(1),
            Msg::AnchorToSource => self.anchor_to_source(),
            Msg::DialogOpen => self.dialog(false),
            Msg::DialogSave => self.dialog(true),
            Msg::Reopen => {
                self.model.close();
                self.reopen_at = Some(Instant::now() + Duration::from_millis(1500));
            }
        }
    }

    fn tick_interval_ms(&self) -> Option<u32> {
        Some(40)
    }

    fn tick_msg(&self) -> Option<Self::Msg> {
        Some(Msg::Tick)
    }

    fn key_bindings(&self) -> std::collections::HashMap<String, String> {
        [("Ctrl+J", "next"), ("Ctrl+K", "prev"), ("Ctrl+G", "toSource"), ("Ctrl+D", "reopen")]
            .into_iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect()
    }

    fn key_message(&self, key: &str) -> Option<Self::Msg> {
        match key {
            "Ctrl+J" => Some(Msg::NextAnchor),
            "Ctrl+K" => Some(Msg::PrevAnchor),
            "Ctrl+G" => Some(Msg::AnchorToSource),
            "Ctrl+D" => Some(Msg::Reopen),
            _ => None,
        }
    }

    fn view(&self) -> View<Self::Msg> {
        let page_pane = View::scrollable(
            View::col().spacing(PAGE_GAP as u16).style("p-6 items-start").children(self.page_views()).build(),
        )
        .auto_scroll()
        .offset(auto_pub::page_pane_scroll())
        .on_scroll(Msg::Scrolled)
        .build();
        let left = View::col()
            .style("w-[400px] shrink-0 h-full gap-2 p-3 border-r text-neutral-900")
            .child(View::text_styled("AutoPub 原生探针 · PLAN-001", "text-sm font-bold text-neutral-900"))
            .child(View::text_styled(self.status_line(), "text-xs text-neutral-800"))
            .child(
                View::row()
                    .spacing(6)
                    .child(btn("−", Msg::Zoom(0.8)))
                    .child(btn("+", Msg::Zoom(1.25)))
                    .child(btn("适合宽度", Msg::FitWidth))
                    .child(btn("实际 100%", Msg::Actual))
                    .build(),
            )
            .child(
                View::row()
                    .spacing(6)
                    .child(btn("上一个锚点", Msg::PrevAnchor))
                    .child(btn("下一个锚点", Msg::NextAnchor))
                    .child(btn("锚点→源稿", Msg::AnchorToSource))
                    .build(),
            )
            .child(
                View::row()
                    .spacing(6)
                    .child(btn("打开…", Msg::DialogOpen))
                    .child(btn("保存…", Msg::DialogSave))
                    .child(btn("关闭并重开", Msg::Reopen))
                    .build(),
            )
            .child(View::scrollable(View::text_styled(self.log.clone(), "text-[11px] text-neutral-800 whitespace-pre")).style("flex-1 min-h-0").build())
            .child(
                View::code_editor(EDITOR_KEY)
                    .value(self.editor_text.clone())
                    .lang("none")
                    .line_numbers(true)
                    .font_size(13.0)
                    .on_change(Msg::EditorChanged)
                    .style("h-[240px] border")
                    .build(),
            )
            .build();
        let content = View::row()
            .style("h-full")
            .child(left)
            .child(View::col().style("flex-1 h-full min-w-0").child(page_pane).build())
            .build();
        // 根级指针观察：窗口相对逻辑坐标，用于标定与诊断。
        View::MouseArea {
            content: Box::new(content),
            on_enter: None,
            on_exit: None,
            on_double_click: None,
            on_click: None,
            on_context_menu: None,
            on_release: None,
            on_move: Some(PointerMoveHandler::new(|x, y| Msg::RootMove(x, y))),
            logical_extent: None,
            style: None,
        }
    }
}

impl Probe {
    fn page_views(&self) -> Vec<View<Msg>> {
        let Some(display) = &self.model.display else {
            return vec![View::text_styled("等待首次排版…", "text-neutral-500 p-6")];
        };
        display
            .pages
            .iter()
            .map(|page| {
                let number = page.number;
                let (w, h) = (page.width * self.zoom, page.height * self.zoom);
                let marker_y = self
                    .selected
                    .and_then(|i| self.model.origins().get(i))
                    .filter(|o| o.page == page.number)
                    .map(|o| o.y * self.zoom);
                let mut marker = View::col().style("w-2 shrink-0");
                if let Some(y) = marker_y {
                    marker = marker.child(View::SpacePx { width: 8.0, height: y.max(0.0) });
                    marker = marker.child(View::col().style("w-2 h-[3px] bg-emerald-600").build());
                }
                let content = match self.model.page(page.number) {
                    Some(image) => View::image_styled(image.data_url.to_string(), &format!("w-[{w:.2}px] h-[{h:.2}px] bg-white shadow")),
                    None => View::col()
                        .style(&format!("w-[{w:.2}px] h-[{h:.2}px] bg-muted items-center justify-center"))
                        .child(View::text_styled(format!("第 {} 页渲染中…", page.number), "text-xs text-neutral-500"))
                        .build(),
                };
                let hit = View::MouseArea {
                    content: Box::new(content),
                    on_enter: None,
                    on_exit: None,
                    on_double_click: None,
                    on_click: Some(Msg::PageClick(page.number)),
                    on_context_menu: None,
                    on_release: None,
                    on_move: Some(PointerMoveHandler::new(move |x, y| Msg::PageMove(number, x, y))),
                    logical_extent: Some((page.width, page.height)),
                    style: None,
                };
                View::row().style("items-start gap-2").child(marker.build()).child(hit).build()
            })
            .collect()
    }
}

/// 启动期一次性创建的共享对象（`Default` 可能被运行时多次调用，副作用只做一次）。
static SHARED: std::sync::OnceLock<Arc<Mutex<Shared>>> = std::sync::OnceLock::new();
static COMMANDS: std::sync::OnceLock<Arc<Mutex<Vec<Script>>>> = std::sync::OnceLock::new();
static EVIDENCE: std::sync::OnceLock<Option<Arc<Evidence>>> = std::sync::OnceLock::new();

impl Default for Probe {
    fn default() -> Self {
        EVIDENCE.get_or_init(|| {
            let args: Vec<String> = std::env::args().collect();
            let flag = |name: &str| args.iter().position(|a| a == name).and_then(|i| args.get(i + 1).cloned());
            let out = flag("--out").map(PathBuf::from).unwrap_or_else(std::env::temp_dir);
            let evidence = Evidence::create(&out.join("events.jsonl")).ok().map(Arc::new);
            if let Some(evidence) = &evidence {
                evidence.log("probe.start", json!({ "args": args, "pid": std::process::id() }));
            }
            if args.iter().any(|a| a == "--auto") {
                let shared = Arc::clone(SHARED.get_or_init(Default::default));
                let commands = Arc::clone(COMMANDS.get_or_init(Default::default));
                let evidence = evidence.clone();
                std::thread::Builder::new()
                    .name("autopub-probe-script".into())
                    .spawn(move || script::run(shared, commands, evidence, out.clone()))
                    .expect("spawn script thread");
            }
            evidence
        });
        let mut probe = Probe {
            model: PreviewModel::default(),
            zoom: 1.0,
            fit_width: false,
            scroll_y: 0.0,
            viewport_w: 0.0,
            pointer: None,
            selected: None,
            editor_text: auto_pub::resources::sample("paper.ad").and_then(|p| std::fs::read_to_string(p).ok()).unwrap_or_default(),
            log: String::new(),
            settled: None,
            evidence: EVIDENCE.get().cloned().flatten(),
            shared: Arc::clone(SHARED.get_or_init(Default::default)),
            commands: Arc::clone(COMMANDS.get_or_init(Default::default)),
            reopen_at: None,
        };
        probe.open_sample();
        probe
    }
}

fn main() -> auto_ui_runtime::ui::AppResult<()> {
    // DPI 不感知必须在任何窗口/事件循环初始化之前设置，系统才会按 96 DPI 虚拟化。
    if std::env::args().any(|a| a == "--dpi-unaware") {
        eprintln!("dpi-unaware={}", wininput::set_dpi_unaware());
    }
    // 可选追踪：AUTOPUB_LOG=winit=trace,iced_winit=trace 时输出到 stderr。
    if let Ok(filter) = std::env::var("AUTOPUB_LOG") {
        let _ = tracing_subscriber::fmt().with_env_filter(filter).with_writer(std::io::stderr).try_init();
    }
    auto_host_runtime::set_ui_host_install_hook(auto_ui_runtime::install_ui_host_capabilities);
    auto_ui_runtime::install_ui_host_capabilities();
    auto_ui_runtime::ui::HostBackend::Iced.run::<Probe>()
}

/// 脚本线程：等待条件成立后向窗口投递输入，全部结果写入证据。
mod script {
    use super::*;

    fn get<T: Clone>(shared: &Arc<Mutex<Shared>>, f: impl Fn(&Shared) -> T) -> T {
        shared.lock().map(|s| f(&s)).unwrap_or_else(|e| f(&e.into_inner()))
    }

    fn wait(shared: &Arc<Mutex<Shared>>, ready: impl Fn(&Shared) -> bool, timeout_ms: u64) -> bool {
        let started = Instant::now();
        while !get(shared, &ready) {
            if started.elapsed().as_millis() as u64 > timeout_ms {
                return false;
            }
            std::thread::sleep(Duration::from_millis(30));
        }
        true
    }

    fn children(pid: u32) -> Vec<String> {
        std::process::Command::new("powershell")
            .args(["-NoProfile", "-Command", &format!(
                "Get-CimInstance Win32_Process -Filter \"ParentProcessId={pid}\" | ForEach-Object {{ \"$($_.Name):$($_.ProcessId)\" }}",
            )])
            .output()
            .map(|o| String::from_utf8_lossy(&o.stdout).split_whitespace().map(str::to_string).collect())
            .unwrap_or_default()
    }

    pub fn run(shared: Arc<Mutex<Shared>>, commands: Arc<Mutex<Vec<Script>>>, evidence: Option<Arc<Evidence>>, out: PathBuf) {
        let log = |kind: &str, data: serde_json::Value| {
            if let Some(evidence) = &evidence {
                evidence.log(kind, data);
            }
        };
        let command = |c: Script| commands.lock().map(|mut q| q.push(c)).unwrap_or(());
        let sleep = |ms: u64| std::thread::sleep(Duration::from_millis(ms));
        let shot = |name: &str| {
            if let Some(hwnd) = get(&shared, |s| s.hwnd) {
                let script = auto_pub::resources::repo_root().map(|r| r.join("tools/shot.ps1")).unwrap_or_else(|| PathBuf::from("tools/shot.ps1"));
                let result = wininput::capture(hwnd, &script, &out.join(name));
                log("screenshot", json!({ "file": name, "result": format!("{result:?}") }));
            }
            // PrintWindow 由界面线程同步处理，之后留出恢复时间。
            sleep(1500);
        };
        let abort = |reason: &str| {
            log("script.abort", json!({ "reason": reason, "status": get(&shared, |s| s.status.clone()), "events": get(&shared, |s| s.events.len()) }));
            command(Script::Exit);
        };

        if !wait(&shared, |s| s.hwnd.is_some() && s.pages_loaded, 120_000) {
            abort("pages not loaded");
            return;
        }
        let ticks0 = get(&shared, |s| s.ticks);
        sleep(2000);
        let ticks1 = get(&shared, |s| s.ticks);
        log("frame.rate", json!({ "ticksPerSecond": (ticks1 - ticks0) as f64 / 2.0, "expected": 25.0 }));
        log("script.start", json!({ "sidecarPid": get(&shared, |s| s.sidecar_pid), "pageTags": get(&shared, |s| s.page_tags.clone()),
            "workers": children(get(&shared, |s| s.sidecar_pid)), "status": get(&shared, |s| s.status.clone()) }));
        shot("01-pages.png");

        // N-01：倍率切换保持同一排版版本，页图缓存复用。
        let revision = get(&shared, |s| s.display_revision);
        for zoom in [0.8f32, 1.3, 1.0] {
            command(Script::SetZoom(zoom));
            sleep(400);
            log("zoom.check", json!({ "zoom": zoom, "displayRevision": get(&shared, |s| s.display_revision), "sameRevision": revision == get(&shared, |s| s.display_revision),
                "pageTagsUnchanged": get(&shared, |s| s.page_tags.len()) }));
        }
        shot("02-zoom.png");

        // N-02：屏幕物理像素 ↔ 页内 pt 标定（倍率 1.0、滚动 0，三点，第三点检验残差）。
        let hwnd = get(&shared, |s| s.hwnd.unwrap());
        wininput::post_set_focus(hwnd);
        log("windows", json!({ "list": wininput::list_windows(), "hwnd": hwnd }));
        let (w, h) = get(&shared, |s| s.client);
        // 移动到客户区物理点并等待界面报告新的窗口逻辑坐标。
        let move_to = |cx: i32, cy: i32| -> Option<(f32, f32, Option<(u32, f32, f32)>)> {
            let before = get(&shared, |s| (s.root_moves, s.moves));
            wininput::post_mouse_move(hwnd, cx, cy);
            wait(&shared, |s| s.root_moves > before.0 && s.moves > before.1, 6000);
            sleep(80);
            let s = shared.lock().ok()?;
            s.root_last.map(|(x, y)| (x, y, s.pointer))
        };
        command(Script::SetZoom(1.0));
        command(Script::SetScroll(0.0));
        sleep(800);
        let probes = [(w * 45 / 100, h * 24 / 100), (w * 58 / 100, h * 60 / 100), (w * 46 / 100, h * 42 / 100)];
        let mut observed = vec![];
        for (cx, cy) in probes {
            let seen = move_to(cx, cy);
            log("calibrate.point", json!({ "clientPhysical": [cx, cy], "windowLogicalAndPagePt": seen }));
            observed.push(((cx as f32, cy as f32), seen));
        }
        let logical = |o: &((f32, f32), Option<(f32, f32, Option<(u32, f32, f32)>)>)| o.1.map(|(x, y, _)| (x, y));
        let (Some(r1), Some(r2), Some(r3)) = (logical(&observed[0]), logical(&observed[1]), logical(&observed[2])) else {
            abort("calibration pointer not reported");
            return;
        };
        let (c1, c2, c3) = (observed[0].0, observed[1].0, observed[2].0);
        let (sx, sy) = ((c2.0 - c1.0) / (r2.0 - r1.0), (c2.1 - c1.1) / (r2.1 - r1.1));
        // 窗口逻辑原点的物理坐标（应为 0,0）与第 1 页页面原点的逻辑坐标。
        let (wx, wy) = (c1.0 - sx * r1.0, c1.1 - sy * r1.1);
        let (ox, oy) = observed[0].1.unwrap().2.map(|(_, px, py)| (r1.0 - px, r1.1 - py)).unwrap_or((0.0, 0.0));
        let third = observed[2].1.unwrap().2;
        let residual = third.map(|(_, px, py)| [r3.0 - (ox + px), r3.1 - (oy + py)]);
        let predicted_c3 = (wx + sx * r3.0, wy + sy * r3.1);
        log("calibrate.result", json!({ "physicalPerLogical": [sx, sy], "windowLogicalOriginPhysical": [wx, wy], "page1OriginLogical": [ox, oy],
            "thirdPointPagePt": third, "thirdPointLogicalVsPageResidual": residual,
            "thirdPointPhysicalResidual": [predicted_c3.0 - c3.0, predicted_c3.1 - c3.1],
            "windowDpi": get(&shared, |s| s.dpi), "dpiOver96": get(&shared, |s| s.dpi) as f64 / 96.0 }));

        // 滚轮闭环滚动：Rust 组件入口没有程序化滚动 API（见结果文档 G-01），
        // 投递真实滚轮消息并读回 on_scroll 实测偏移逼近目标。
        let scroll_to = |target: f32| -> f32 {
            // 先让界面认为指针位于页面视口上。
            let _ = move_to((wx + sx * 900.0) as i32, (wy + sy * 400.0) as i32);
            let mut px_per_unit = 1.5f32;
            let mut last = get(&shared, |s| s.scroll_y);
            for _ in 0..8 {
                let diff = target - last;
                if diff.abs() < 2.0 {
                    break;
                }
                let units = (diff / px_per_unit).clamp(-6000.0, 6000.0);
                wininput::post_wheel(hwnd, -(units.round() as i32));
                let before = last;
                wait(&shared, move |s| (s.scroll_y - before).abs() > 0.75, 2500);
                sleep(120);
                let now = get(&shared, |s| s.scroll_y);
                if (now - before).abs() > 0.75 {
                    px_per_unit = ((now - before) / units).abs().max(0.05);
                }
                last = now;
            }
            last
        };
        // 鼠标路径：按标定把锚点 pt 换算成屏幕点，读回残差修正后点击。
        let page_h = 841.89f32;
        let to_client = |page: u32, px: f32, py: f32, scroll: f32| -> (i32, i32) {
            let logical_y = oy + (page - 1) as f32 * (page_h + PAGE_GAP) + py - scroll;
            ((wx + sx * (ox + px)) as i32, (wy + sy * logical_y) as i32)
        };
        let mut mouse_pass = true;
        let anchors = [("sec-method", 2u32, 62.36f32, 423.35f32), ("sec-time", 2, 62.36, 450.42), ("sec-related", 2, 62.36, 229.73)];
        for (occurrence, page, x, y) in anchors {
            let scroll = page_top(page, page_h, 1.0, PAGE_GAP) + y - 260.0;
            let measured = scroll_to(scroll);
            sleep(400);
            let target = (x + 40.0, y + 6.0);
            let (mut cx, mut cy) = to_client(page, target.0, target.1, scroll);
            let first = move_to(cx, cy).and_then(|(_, _, p)| p);
            if let Some((_, lx, ly)) = first {
                cx -= ((lx - target.0) * sx).round() as i32;
                cy -= ((ly - target.1) * sy).round() as i32;
            }
            let aimed = move_to(cx, cy).and_then(|(_, _, p)| p);
            let before = get(&shared, |s| s.hits.len());
            wininput::post_click(hwnd, cx, cy);
            wait(&shared, |s| s.hits.len() > before, 6000);
            let hit = get(&shared, |s| s.hits.get(before).cloned());
            let aimed_ok = aimed.map(|(_, lx, ly)| (lx - target.0).abs() < 3.0 && (ly - target.1).abs() < 3.0).unwrap_or(false);
            let pass = hit.as_ref().map(|h| h["occurrence"] == json!(occurrence)).unwrap_or(false) && aimed_ok;
            mouse_pass &= pass;
            log("click.anchor", json!({ "expectedOccurrence": occurrence, "page": page, "targetPt": target, "scrollLogical": scroll,
                "clientPhysical": [cx, cy], "firstReported": first, "aimedPagePt": aimed, "hit": hit, "pass": pass,
                "scrollRequested": scroll, "scrollMeasured": measured }));
        }
        shot("03-page2-hits.png");

        // N-02 键盘路径：Ctrl+J 步进到 sec-time，Ctrl+G 回跳到源稿范围起点（第 28 行，0 起 27）。
        let mut reached = false;
        for _ in 0..80 {
            let before = get(&shared, |s| s.events.len());
            wininput::post_ctrl_key(hwnd, 0x4A);
            wait(&shared, |s| s.events.len() > before, 4000);
            if get(&shared, |s| s.selected.clone()).as_deref() == Some("sec-time") {
                reached = true;
                break;
            }
        }
        // `## 时间基准` 在 0 起第 26 行（AutoDown 的 range.line 为 27，是 1 起）。
        let line = 26usize;
        let jumps = get(&shared, |s| s.events.iter().filter(|e| e["kind"] == "jump.source").count());
        let mut jump_tries = 0;
        while get(&shared, |s| s.events.iter().filter(|e| e["kind"] == "jump.source").count()) == jumps && jump_tries < 3 {
            jump_tries += 1;
            wininput::post_ctrl_key(hwnd, 0x47);
            wait(&shared, |s| s.events.iter().filter(|e| e["kind"] == "jump.source").count() > jumps, 4000);
        }
        sleep(300);
        let cursor = get(&shared, |s| s.cursor);
        log("keyboard.anchor", json!({ "jumpTries": jump_tries, "reachedSecTime": reached, "selected": get(&shared, |s| s.selected.clone()), "cursorAfterJump": cursor,
            "expectedLine0": line, "pass": reached && cursor.map(|(l, _, _)| l) == Some(line) }));
        shot("04-keyboard-jump.png");

        // N-03：点进编辑器后写入、撤销、重做。
        let len_before = get(&shared, |s| s.editor_len);
        let (ex, ey) = ((wx + sx * 200.0) as i32, (wy + sy * (h as f32 / sy - 110.0)) as i32);
        wininput::post_click(hwnd, ex, ey);
        sleep(800);
        let focused_flag = get(&shared, |s| s.editor_focused);
        let mut focused_by_click = false;
        wininput::post_key(hwnd, 0x41, false);
        focused_by_click = wait(&shared, |s| s.editor_len > len_before, 2500);
        if !focused_by_click {
            command(Script::FocusEditor);
            sleep(500);
        }
        for vk in [0x41u16, 0x42, 0x43, 0x44] {
            if focused_by_click && vk == 0x41 {
                continue;
            }
            let before = get(&shared, |s| s.editor_len);
            wininput::post_key(hwnd, vk, false);
            wait(&shared, |s| s.editor_len > before, 3000);
            sleep(150);
        }
        let len_typed = get(&shared, |s| s.editor_len);
        // 每个键入字符是一步历史；合成按键偶有丢失，未变化时重发，记录实际按键次数。
        let mut undo_presses = 0;
        let mut undo_stuck = 0;
        while get(&shared, |s| s.editor_len) > len_before && undo_presses < 8 {
            let before = get(&shared, |s| s.editor_len);
            sleep(500);
            wininput::post_ctrl_key(hwnd, 0x5A);
            undo_presses += 1;
            if !wait(&shared, move |s| s.editor_len < before, 2500) {
                undo_stuck += 1;
            }
        }
        let len_undo = get(&shared, |s| s.editor_len);
        let mut redo_presses = 0;
        while get(&shared, |s| s.editor_len) < len_typed && redo_presses < 8 {
            let before = get(&shared, |s| s.editor_len);
            sleep(500);
            wininput::post_ctrl_key(hwnd, 0x59);
            redo_presses += 1;
            wait(&shared, move |s| s.editor_len > before, 2500);
        }
        let len_redo = get(&shared, |s| s.editor_len);
        let before_undo = len_redo;
        wininput::post_ctrl_key(hwnd, 0x5A);
        wait(&shared, move |s| s.editor_len < before_undo, 2500);
        let len_after_undo = get(&shared, |s| s.editor_len);
        log("editor.keys", json!({ "focusedByClick": focused_by_click, "focusFlagAfterClick": focused_flag, "clickAtLogical": [200.0, h as f32 / sy - 110.0], "lenBefore": len_before, "lenTyped": len_typed, "lenUndo": len_undo, "lenRedo": len_redo,
            "undoPresses": undo_presses, "undoRetries": undo_stuck, "redoPresses": redo_presses, "lenAfterUndoAgain": len_after_undo,
            "pass": len_typed == len_before + 4 && len_undo == len_before && len_redo == len_typed && len_after_undo == len_typed - 1 }));

        // N-03：原生对话框各确认一次、取消一次。
        let thread = wininput::thread_of(hwnd);
        let temp_copy = out.join("paper-copy.ad");
        if let Some(sample) = auto_pub::resources::sample("paper.ad") {
            let _ = std::fs::copy(sample, &temp_copy);
        }
        let mut dialog_pass = true;
        for (save, accept, name) in [(false, true, "open.confirm"), (false, false, "open.cancel"), (true, true, "save.confirm"), (true, false, "save.cancel")] {
            let target = if save { out.join("probe-out.ad") } else { temp_copy.clone() };
            let expected = if accept { target.to_string_lossy().into_owned() } else { String::new() };
            let seen = get(&shared, |s| s.events.iter().filter(|e| e["kind"] == "dialog").count());
            command(if save { Script::DialogSave } else { Script::DialogOpen });
            let mut found = false;
            for _ in 0..60 {
                sleep(100);
                if wininput::find_dialog(thread).is_some() {
                    found = true;
                    break;
                }
            }
            sleep(900);
            let outcome = if found { wininput::answer_dialog(thread, accept, accept.then(|| target.to_string_lossy()).as_deref()) } else { "not-found".to_string() };
            let appeared = wait(&shared, |s| s.events.iter().filter(|e| e["kind"] == "dialog").count() > seen, 20_000);
            let result = get(&shared, |s| s.dialog.clone());
            let normalize = |value: &str| value.replace('\\', "/").to_lowercase();
            let pass = found && appeared && result.as_ref().map(|d| normalize(d["path"].as_str().unwrap_or("")) == normalize(&expected)).unwrap_or(false);
            dialog_pass &= pass;
            log("dialog.result", json!({ "case": name, "dialogFound": found, "outcome": outcome, "dialogsAfter": wininput::describe_dialogs(thread),
                "result": result, "expected": expected, "pass": pass }));
        }
        shot("05-dialogs.png");

        // N-04：排版期间关闭并重开，核对工作进程与临时目录回收。
        let sidecar = get(&shared, |s| s.sidecar_pid);
        let workers_before = children(sidecar);
        let events_before = get(&shared, |s| s.events.len());
        command(Script::EditAndClose);
        let closed = wait(&shared, |s| s.events.len() > events_before && s.events[events_before..].iter().any(|e| e["kind"] == "session.closed"), 20_000);
        let closed_event = get(&shared, |s| s.events.get(events_before..).and_then(|rest| rest.iter().find(|e| e["kind"] == "session.closed").cloned()));
        let workers_closed = children(sidecar);
        let reopened = wait(&shared, |s| s.pages_loaded && s.display_revision == Some(1), 120_000)
            && get(&shared, |s| s.status.clone()).contains("rev 1");
        let tags = get(&shared, |s| s.page_tags.clone());
        log("close.reopen", json!({ "workersBefore": workers_before, "closedEvent": closed_event, "closedSeen": closed, "workersWhileClosed": workers_closed,
            "workersAfterReopen": children(sidecar), "reopenedWithPages": reopened, "newPageTags": tags, "status": get(&shared, |s| s.status.clone()) }));
        shot("06-reopened.png");
        log("script.done", json!({ "mousePass": mouse_pass, "dialogPass": dialog_pass }));
        sleep(300);
        command(Script::Exit);
    }
}
