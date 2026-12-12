//! PLAN-007 T-01：AGE 页图探针。
//!
//! 把 AutoPub 的真实出版会话（AutoDown 页图）经 AutoUI 的 `View` 组件录制成
//! 显示列表，走 AutoUI PLAN-169 的 RenderQueue 路径交给独立 AGE 宿主在原生
//! 窗口呈现。宿主记录实际前台帧、页图操作数与窗口图像，并做一次坏帧负控
//! （坏帧被拒后上一可见帧保持不变）。
//!
//! ```text
//! auto-pub-age-probe host <pipe> <目录> [--no-age] [--hold]
//! auto-pub-age-probe client <pipe> <目录> [--sample <ad>] [--zoom 0.6]
//! ```
//!
//! 宿主默认在页图帧稳定并完成负控后主动关闭会话；`--hold` 保持窗口。
//! `--no-age` 的宿主不声明 AGE 能力，客户端须以具名原因退出。

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use agp::renderer::{capture::sha256_hex, GpuDevice, WindowTarget};
use auto_pub::preview::{PreviewEvent, PreviewModel, Status};
use auto_ui_runtime::ui::desktop_protocol::{
    age_render_host::AgeRenderHost,
    age_scene::{AgeMesh, AgeScene, CAP_AGE_SCENE},
    client_runtime::{ClientConfig, ClientExit, ClientPump},
    endpoint::{BitmapUpload, FrameSource},
    headless::HeadlessFrameSource,
    message::{CapabilitySet, ControlMsg, DisplayList, DisplayOp, InputMsg, MouseButton, WRect},
    rqhost::{self, RqClient, RqIds, RqServe},
    transport::PipeClaim,
};
use auto_ui_runtime::ui::view::{PointerMoveHandler, ScrollMetrics};
use auto_ui_runtime::ui::{code_editor, Component, View};
use serde_json::{json, Value};
use winit::{
    application::ApplicationHandler,
    dpi::LogicalSize,
    event::{ElementState, MouseButton as WinitButton, WindowEvent},
    event_loop::{ActiveEventLoop, ControlFlow, EventLoop},
    window::{Window, WindowId},
};

const APP: &str = "autopub-age-probe";
const EDITOR_KEY: &str = "autopub-age-probe-editor";
const WINDOW: [f32; 2] = [1100.0, 860.0];
const PAGE_GAP: f32 = 24.0;

#[derive(Clone, Debug)]
enum Msg {
    PageMove(u32, f32, f32),
    PageClick(u32),
    Scrolled(ScrollMetrics),
    EditorChanged,
}

/// 页图组件：与 PLAN-001 探针相同的页图视图，走 `View::image_styled`。
struct Pages {
    model: PreviewModel,
    zoom: f32,
    /// AGE 宿主要求每帧带一条场景命令；页图走 UI 载荷，场景只占左上角 1×1。
    scene: AgeScene,
    /// (页码, 相对页面的逻辑坐标)，供探针核对指针回传。
    pointer: Vec<(u32, f32, f32)>,
    /// 页面视口每次变化后的 (纵向偏移, 视口高, 内容高)。
    scroll: Vec<(f32, f32, f32)>,
    ticks: u32,
    /// 编辑器每次变化后的文本。
    editor: Vec<String>,
    cursor: Option<(usize, usize, usize)>,
    editor_focused: bool,
    dirty: bool,
    last_tick: Option<Instant>,
}

impl std::fmt::Debug for Pages {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Pages").field("zoom", &self.zoom).finish()
    }
}

fn identity() -> [f32; 16] {
    let mut m = [0.0; 16];
    m[0] = 1.0;
    m[5] = 1.0;
    m[10] = 1.0;
    m[15] = 1.0;
    m
}

fn triangle() -> AgeMesh {
    AgeMesh {
        vertices: vec![
            [0.0, 0.0, 0.0, 0.0, 0.0, 1.0],
            [1.0, 0.0, 0.0, 0.0, 0.0, 1.0],
            [0.0, 1.0, 0.0, 0.0, 0.0, 1.0],
        ],
        indices: vec![0, 1, 2],
        color: [0.2, 0.3, 0.4, 1.0],
    }
}

impl Pages {
    fn new(model: PreviewModel, zoom: f32) -> Self {
        Self {
            model,
            zoom,
            scene: AgeScene {
                viewport: WRect { x: 0.0, y: 0.0, w: 1.0, h: 1.0 },
                mesh_generation: 1,
                mesh: Some(Arc::new(triangle())),
                transform: identity(),
                view_projection: identity(),
            },
            pointer: vec![],
            scroll: vec![],
            ticks: 0,
            editor: vec![],
            cursor: None,
            editor_focused: false,
            dirty: true,
            last_tick: None,
        }
    }

    /// 脏门控 tick：仅在出版状态变化、页图载入、焦点/光标或场景代次变化时请求重绘，
    /// 避免每 40 ms 无条件重复编码整页 PNG。
    fn poll_tick(&mut self) -> bool {
        let now = Instant::now();
        if self.last_tick.is_some_and(|t| now.duration_since(t) < Duration::from_millis(40)) {
            return false;
        }
        self.last_tick = Some(now);
        let before_rev = self.model.display.as_ref().map(|d| d.revision);
        let before_loaded: usize = self
            .model
            .display
            .as_ref()
            .map(|d| (1..=d.pages.len() as u32).filter(|n| self.model.page(*n).is_some()).count())
            .unwrap_or(0);
        let before_gen = self.scene.mesh_generation;
        let before_focused = self.editor_focused;
        let before_cursor = self.cursor;
        let mut changed = false;
        self.ticks += 1;
        if self.ticks % 25 == 1 {
            eprintln!("[pages] tick {} {}", self.ticks, self.status());
        }
        for event in self.model.tick() {
            changed = true;
            match event {
                PreviewEvent::State => {
                    let Some(display) = &self.model.display else { continue };
                    self.model.wanted_pages = (1..=display.pages.len() as u32).collect();
                }
                PreviewEvent::Failed { op, error } => {
                    eprintln!("旁车 {op} 失败：{error:?}");
                }
                _ => {}
            }
        }
        self.model.request_visible_pages();
        self.scene.mesh_generation = if self.ready() { 2 } else { 1 };
        if self.ready() && !self.editor_focused {
            let _ = code_editor::code_editor_with(EDITOR_KEY, |core| core.set_focused(true));
        }
        self.editor_focused = code_editor::code_editor_with(EDITOR_KEY, |core| core.is_focused()).unwrap_or(false);
        self.cursor = code_editor::code_editor_cursor(EDITOR_KEY);
        let after_rev = self.model.display.as_ref().map(|d| d.revision);
        let after_loaded: usize = self
            .model
            .display
            .as_ref()
            .map(|d| (1..=d.pages.len() as u32).filter(|n| self.model.page(*n).is_some()).count())
            .unwrap_or(0);
        if changed
            || before_rev != after_rev
            || before_loaded != after_loaded
            || before_gen != self.scene.mesh_generation
            || before_focused != self.editor_focused
            || before_cursor != self.cursor
        {
            self.dirty = true;
        }
        std::mem::take(&mut self.dirty)
    }

    fn status(&self) -> String {
        let Some(display) = &self.model.display else {
            return "等待首次排版…".into();
        };
        format!(
            "修订 {} · {} 页 · 已载入 {}/{} · 状态 {:?}",
            display.revision,
            display.pages.len(),
            (1..=display.pages.len() as u32).filter(|n| self.model.page(*n).is_some()).count(),
            display.pages.len(),
            self.model.status
        )
    }

    /// 当前显示版本的全部页图都已到位。
    fn ready(&self) -> bool {
        let Some(display) = &self.model.display else {
            return false;
        };
        self.model.display_is_current()
            && (1..=display.pages.len() as u32).all(|n| self.model.page(n).is_some())
    }
}

impl Component for Pages {
    type Msg = Msg;

    fn on(&mut self, msg: Self::Msg) {
        match msg {
            Msg::PageMove(number, x, y) => self.pointer.push((number, x, y)),
            Msg::PageClick(number) => self.pointer.push((number, f32::NAN, f32::NAN)),
            Msg::EditorChanged => {
                let text = code_editor::code_editor_text(EDITOR_KEY).unwrap_or_default();
                if self.editor.last() != Some(&text) {
                    self.editor.push(text);
                }
                self.dirty = true;
            }
            Msg::Scrolled(metrics) => {
                let last = self.scroll.last().copied();
                if last != Some((metrics.offset_y, metrics.viewport_h, metrics.content_h)) {
                    self.scroll.push((metrics.offset_y, metrics.viewport_h, metrics.content_h));
                    eprintln!("[pages] scroll {}", metrics.offset_y);
                    self.dirty = true;
                }
            }
        }
    }

    fn tick_interval_ms(&self) -> Option<u32> {
        None
    }

    fn tick_msg(&self) -> Option<Self::Msg> {
        None
    }

    fn view(&self) -> View<Self::Msg> {
        let pages = match &self.model.display {
            None => vec![View::text_styled("等待首次排版…", "text-neutral-500 p-6")],
            Some(display) => display
                .pages
                .iter()
                .map(|page| {
                    let number = page.number;
                    let (w, h) = (page.width * self.zoom, page.height * self.zoom);
                    let content = match self.model.page(number) {
                        Some(image) => View::image_styled(
                            image.data_url.to_string(),
                            &format!("w-[{w:.2}px] h-[{h:.2}px] bg-white shadow"),
                        ),
                        None => View::col()
                            .style(&format!("w-[{w:.2}px] h-[{h:.2}px] bg-muted"))
                            .child(View::text_styled(format!("第 {number} 页渲染中…"), "text-xs"))
                            .build(),
                    };
                    View::MouseArea {
                        content: Box::new(content),
                        on_enter: None,
                        on_exit: None,
                        on_double_click: None,
                        on_click: Some(Msg::PageClick(number)),
                        on_context_menu: None,
                        on_release: None,
                        on_move: Some(PointerMoveHandler::new(move |x, y| Msg::PageMove(number, x, y))),
                        logical_extent: Some((page.width, page.height)),
                        style: None,
                    }
                })
                .collect::<Vec<_>>(),
        };
        let pane = View::scrollable(
            View::col().spacing(PAGE_GAP as u16).style("p-6 items-start").children(pages).build(),
        )
        .style("flex-1 min-h-0")
        .on_scroll(Msg::Scrolled)
        .build();
        View::col()
            .style("h-full")
            .child(View::text_styled(
                format!("AutoPub AGE 页图探针 · PLAN-007 · {}", self.status()),
                "text-xs p-3",
            ))
            .child(
                View::code_editor(EDITOR_KEY)
                    .value("")
                    .lang("none")
                    .line_numbers(true)
                    .font_size(13.0)
                    .on_change(Msg::EditorChanged)
                    .style("h-[120px] border")
                    .build(),
            )
            .child(pane)
            .build()
    }
}

fn write_json(path: &Path, value: &Value) -> Result<(), String> {
    let stage = path.with_extension("tmp");
    std::fs::write(&stage, value.to_string()).map_err(|e| e.to_string())?;
    std::fs::rename(&stage, path).map_err(|e| e.to_string())
}

/// 显示列表里各类操作的计数（图像、文本等），按判别式名称汇总。
fn op_counts(list: &DisplayList) -> BTreeMap<String, usize> {
    let mut counts = BTreeMap::new();
    for op in &list.ops {
        let name = format!("{op:?}");
        let name = name.split([' ', '{', '(']).next().unwrap_or("").to_string();
        *counts.entry(name).or_insert(0) += 1;
    }
    counts
}

fn flag_value(name: &str) -> Option<String> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    args.iter().position(|a| a == name).and_then(|i| args.get(i + 1).cloned())
}

fn open_pages() -> Result<Pages, String> {
    let zoom: f32 = flag_value("--zoom").and_then(|z| z.parse().ok()).unwrap_or(0.6);
    let mut model = PreviewModel::default();
    let sample = flag_value("--sample").map(PathBuf::from)
        .or_else(|| auto_pub::resources::sample("paper.ad"))
        .ok_or("找不到 AutoDown 样稿 paper.ad；请用 --sample 指定")?;
    model.open(sample, None, None, "academic", json!({ "columns": "2" }));
    if model.status == Status::Error {
        return Err(format!(
            "打开样稿失败：{}",
            model.diagnostics.first().map(|d| d.message.clone()).unwrap_or_default()
        ));
    }
    Ok(Pages::new(model, zoom))
}

fn capabilities(with_age: bool) -> CapabilitySet {
    let mut caps = CapabilitySet::all_optional();
    if with_age {
        caps.optional.push(CAP_AGE_SCENE.into());
    }
    caps
}

// ---------------------------------------------------------------------------
// 客户端：页图组件 → RenderClient → 会话泵 → RenderQueue 管道
// ---------------------------------------------------------------------------

struct ProbeSource {
    ui: HeadlessFrameSource<Pages>,
    rev: u64,
    bitmap_followup: bool,
    pending_mesh: Option<u64>,
    sent_mesh: Option<(u64, u8, u64)>,
    mesh_acknowledged: Option<u64>,
}

impl ProbeSource {
    fn new(pages: Pages) -> Self {
        let mut ui = HeadlessFrameSource::new(pages, WINDOW[0], WINDOW[1]);
        // 多页 774x1095 PNG 在首帧合计约 10 MiB，放宽上传预算避免默认 8 MiB/s 死锁。
        ui.set_upload_budget_bytes_per_window(128 * 1024 * 1024);
        Self {
            ui,
            rev: 1,
            bitmap_followup: false,
            pending_mesh: None,
            sent_mesh: None,
            mesh_acknowledged: None,
        }
    }

    fn component(&self) -> &Pages {
        self.ui.component()
    }
}

impl FrameSource for ProbeSource {
    fn required_capabilities(&self) -> &[&str] {
        &[CAP_AGE_SCENE]
    }

    fn revision(&self) -> u64 {
        self.rev
    }

    fn on_host_caps(&mut self, caps: &CapabilitySet) {
        self.ui.on_host_caps(caps);
        self.pending_mesh = None;
        self.sent_mesh = None;
        self.mesh_acknowledged = None;
    }

    fn on_frame_sent(&mut self, frame_id: u64, slot: u8) {
        if let Some(generation) = self.pending_mesh.take() {
            self.sent_mesh = Some((frame_id, slot, generation));
        }
    }

    fn on_frame_ack(&mut self, frame_id: u64, returned_slot: u8) {
        if let Some((sent, submitted_slot, generation)) = self.sent_mesh {
            if frame_id == sent {
                if returned_slot != submitted_slot {
                    self.mesh_acknowledged = Some(generation);
                }
                self.sent_mesh = None;
            }
        }
    }

    fn render_frame(&mut self) -> auto_ui_runtime::ui::desktop_protocol::message::DrawList {
        self.ui.render_frame()
    }

    fn render_frame_v2(&mut self) -> DisplayList {
        self.bitmap_followup = false;
        let mut list = self.ui.render_frame_v2();
        let mut scene = self.ui.component().scene.clone();
        if self.mesh_acknowledged == Some(scene.mesh_generation) {
            scene.mesh = None;
        }
        self.pending_mesh = scene.mesh.as_ref().map(|_| scene.mesh_generation);
        list.ops.push(DisplayOp::AgeScene(Box::new(scene)));
        list
    }

    fn on_input(&mut self, input: &InputMsg) {
        let before = self.ui.revision();
        self.ui.on_input(input);
        if self.ui.revision() != before || std::mem::take(&mut self.ui.component_mut().dirty) {
            self.rev += 1;
        }
    }

    fn on_control(&mut self, control: &ControlMsg) {
        let before = self.ui.revision();
        self.ui.on_control(control);
        if self.ui.revision() != before {
            self.rev += 1;
        }
    }

    fn poll_tick(&mut self) {
        let dirty = self.ui.component_mut().poll_tick();
        if dirty || std::mem::take(&mut self.bitmap_followup) {
            self.rev += 1;
        }
    }

    fn drain_bitmap_uploads(&mut self) -> Vec<BitmapUpload> {
        let uploads = self.ui.drain_bitmap_uploads();
        if !uploads.is_empty() {
            self.bitmap_followup = true;
        }
        uploads
    }

    fn take_upload_budget_overrun(&mut self) -> bool {
        self.ui.take_upload_budget_overrun()
    }

    fn drain_resource_releases(&mut self) -> Vec<String> {
        self.ui.drain_resource_releases()
    }

    fn drain_window_controls(&mut self) -> Vec<ControlMsg> {
        self.ui.drain_window_controls()
    }
}

fn run_client(pipe: &str, report: &Path) -> Result<(), String> {
    std::fs::create_dir_all(report).map_err(|e| e.to_string())?;
    let pages = open_pages()?;
    let ui = ProbeSource::new(pages);
    let (_, end) = rqhost::adopt(pipe, APP, 5000).map_err(|error| format!("AGE RenderHost 连接失败：{error:?}"))?;
    let mut pump = ClientPump::new(
        end,
        ui,
        ClientConfig {
            app_name: APP.into(),
            title: "AutoPub AGE 页图探针 (PLAN-007)".into(),
            width: WINDOW[0],
            height: WINDOW[1],
        },
        None,
    );
    pump.set_v2(true);
    pump.set_glyphrun_optin(false);
    let deadline = Instant::now() + Duration::from_secs(5);
    while !pump.peer_caps().supports(CAP_AGE_SCENE) {
        if pump.step().is_some() || Instant::now() >= deadline {
            break;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    let advertised = pump.peer_caps().supports(CAP_AGE_SCENE);
    if !advertised {
        // 宿主未声明所需能力：具名退出，不等也不会被关窗。
        let summary = json!({ "exit": "CapabilityMissing", "hostAdvertisedAge": false, "required": CAP_AGE_SCENE });
        write_json(&report.join("client.json"), &summary)?;
        return Err(format!("AGE RenderHost 未声明所需能力 {CAP_AGE_SCENE}"));
    }
    let (exit, client) = pump.run();
    let pages = client.component();
    let summary = json!({
        "exit": format!("{exit:?}"),
        "hostAdvertisedAge": advertised,
        "required": CAP_AGE_SCENE,
        "status": pages.status(),
        "ready": pages.ready(),
        "pages": pages.model.display.as_ref().map(|d| d.pages.len()).unwrap_or(0),
        "pointerReturns": pages.pointer.len(),
        "pointerSample": pages.pointer.iter().take(8).collect::<Vec<_>>(),
        "scroll": pages.scroll,
        "editor": pages.editor,
        "cursor": pages.cursor,
        "editorFocused": pages.editor_focused,
    });
    write_json(&report.join("client.json"), &summary)?;
    if exit != ClientExit::Closed {
        return Err(format!("AGE RenderHost 关闭或缺少所需能力：{exit:?}"));
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// 宿主：AGE RenderHost 窗口
// ---------------------------------------------------------------------------

struct Live {
    window: Arc<Window>,
    renderer: AgeRenderHost,
    target: WindowTarget,
    revision: Option<u64>,
    last_png: Option<Vec<u8>>,
}

impl Live {
    fn new(loop_: &ActiveEventLoop) -> Result<Self, String> {
        let window = Arc::new(
            loop_
                .create_window(
                    Window::default_attributes()
                        .with_title("AutoPub AGE 页图探针 (PLAN-007)")
                        .with_inner_size(LogicalSize::new(WINDOW[0], WINDOW[1])),
                )
                .map_err(|e| e.to_string())?,
        );
        window.focus_window();
        let gpu = GpuDevice::new().map_err(|e| e.to_string())?;
        let size = window.inner_size();
        let target = WindowTarget::new(&gpu, window.clone(), size.width, size.height).map_err(|e| e.to_string())?;
        let renderer = AgeRenderHost::new(gpu, WINDOW, target.format())?;
        Ok(Self { window, renderer, target, revision: None, last_png: None })
    }
}

struct Runner {
    pipe: String,
    serve: Arc<RqServe>,
    _claim: PipeClaim,
    ids: RqIds,
    client: Option<RqClient>,
    close_by: Option<Instant>,
    live: Option<Live>,
    report: PathBuf,
    with_age: bool,
    hold: bool,
    with_pointer: bool,
    notes: Vec<Value>,
    error: Option<String>,
    controls_done: bool,
    stable: Option<(Vec<u8>, Instant)>,
    last_check: Option<Instant>,
    pointer_sent: bool,
    control_at: Option<Instant>,
    reclaimed_at: Option<Instant>,
    cursor: [f32; 2],
    modifiers: u8,
    started: Instant,
}

impl Runner {
    fn note(&mut self, kind: &str, data: Value) {
        let unix_ms = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_millis() as u64)
            .unwrap_or_default();
        println!("{kind}: {data}");
        self.notes.push(json!({ "kind": kind, "data": data, "unixMs": unix_ms }));
    }

    /// 捕获当前窗口目标；`name` 为 Some 时落盘。
    fn capture(&mut self, name: Option<&str>) -> Result<(String, Vec<u8>, u32, u32), String> {
        let (sha, pixels, w, h) = self
            .live
            .as_mut()
            .and_then(|live| live.renderer.capture_window())
            .ok_or("窗口目标未捕获")?;
        if let Some(name) = name {
            std::fs::write(self.report.join(name), &pixels).map_err(|e| e.to_string())?;
        }
        Ok((sha, pixels, w, h))
    }

    fn present(&mut self, frame: &DisplayList, revision: u64) -> Result<(), String> {
        let mut bytes = Vec::new();
        frame.encode(&mut bytes);
        let counts = op_counts(frame);
        let command_sha = sha256_hex(&bytes);
        let live = self.live.as_mut().ok_or("缺少宿主窗口")?;
        let before = live.target.presented_frames();
        let uploads = live.renderer.uploads();
        if let Err(error) = live.renderer.submit(frame) {
            live.revision = Some(revision);
            self.note("frame.host-rejected", json!({ "revision": revision, "error": error, "commandSha256": command_sha }));
            return Ok(());
        }
        live.renderer.present(&mut live.target)?;
        live.revision = Some(revision);
        if live.target.presented_frames() == before {
            return Ok(());
        }
        let (sha, pixels, w, h) = self.capture(None)?;
        let changed = self.live.as_ref().and_then(|live| live.last_png.as_ref()).is_none_or(|last| last != &pixels);
        let saved = changed.then(|| format!("frame-{revision}-target.png"));
        if let Some(name) = saved.as_deref() {
            std::fs::write(self.report.join(name), &pixels).map_err(|e| e.to_string())?;
        }
        if let Some(live) = self.live.as_mut() {
            live.last_png = Some(pixels);
        }
        let scale = self.live.as_ref().map(|live| live.window.scale_factor());
        self.note(
            "frame.presented",
            json!({ "revision": revision, "frame": before + 1, "ops": counts, "scale": scale,
                "width": w, "height": h, "targetPngSha256": sha, "commandSha256": command_sha,
                "saved": saved, "meshUploads": uploads }),
        );
        Ok(())
    }

    fn poll(&mut self, loop_: &ActiveEventLoop) -> Result<(), String> {
        if self.client.is_none() && self.live.is_none() {
            let pending = self.serve.pending.lock().map_err(|error| error.to_string())?.pop();
            if let Some((app, end)) = pending {
                self.client = rqhost::adopt_one_with_capabilities(app, end, &mut self.ids, 1000, capabilities(self.with_age))
                    .map(|(client, _)| client);
                self.note("client.adopted", json!({ "adopted": self.client.is_some(), "hostDeclaresAge": self.with_age }));
                if self.client.is_some() {
                    self.live = Some(Live::new(loop_)?);
                } else if !self.with_age {
                    return Err("__finish__".into());
                }
            } else if self.started.elapsed() > Duration::from_secs(30) {
                return Err("30 秒内没有客户端接入".into());
            }
        }
        let Some(rq) = self.client.as_mut() else { return Ok(()) };
        let (events, alive) = rqhost::pump_client(rq, &mut self.ids);
        if events.iter().any(|event| matches!(event, rqhost::RqEvent::Reclaimed { .. })) && self.reclaimed_at.is_none() {
            self.reclaimed_at = Some(Instant::now());
        }
        let reclaimed_flushed = self
            .reclaimed_at
            .is_some_and(|at| at.elapsed() >= Duration::from_millis(150));
        if !alive || reclaimed_flushed {
            self.note("client.disconnected", json!({ "alive": alive, "events": events.len() }));
            return Err("__finish__".into());
        }
        let revision = rq.last_revision;
        if let Some(front) = rqhost::composed_v2(rq) {
            let front = front.clone();
            if self.live.as_ref().is_none_or(|live| live.revision != Some(revision)) {
                self.present(&front, revision)?;
            }
        }
        if self.close_by.is_some_and(|deadline| Instant::now() > deadline) {
            return Err("RenderHost 关闭握手超时".into());
        }
        self.step()
    }

    /// 页图帧出现且画面稳定（页图异步解码，连续两次捕获一致）后：投递指针、
    /// 跑坏帧负控，然后（非 `--hold`）发起关闭握手。
    fn step(&mut self) -> Result<(), String> {
        if self.close_by.is_some() || self.hold && self.controls_done {
            return Ok(());
        }
        if !self.with_age {
            // 能力缺失对照：客户端拿不到所需能力，由宿主发起关闭握手收场。
            self.close_by = Some(Instant::now() + Duration::from_secs(3));
            if let Some(rq) = self.client.as_mut() {
                if let Ok(close) = rq.inner.endpoint.close() {
                    let _ = rq.inner.end.send(&close);
                }
            }
            return Ok(());
        }
        // 页图到齐：客户端把场景代次置 2（编辑器行号栏的位图不算页图）。
        let pages_ready = self
            .client
            .as_ref()
            .and_then(|rq| rqhost::composed_v2(rq))
            .and_then(|front| front.age_scene())
            .is_some_and(|scene| scene.mesh_generation >= 2);
        if !pages_ready {
            self.stable = None;
            return Ok(());
        }
        if self.started.elapsed() > Duration::from_secs(60) {
            return Err("60 秒内页图帧未稳定".into());
        }
        let now = Instant::now();
        if self.last_check.is_some_and(|at| now - at < Duration::from_millis(150)) {
            return Ok(());
        }
        self.last_check = Some(now);
        let (_, pixels, _, _) = self.capture(None)?;
        match &self.stable {
            Some((previous, _)) if previous == &pixels => {}
            _ => {
                self.stable = Some((pixels, now));
                return Ok(());
            }
        }
        let stable_since = self.stable.as_ref().map(|(_, at)| *at).unwrap_or(now);
        if now.duration_since(stable_since) < Duration::from_millis(800) {
            return Ok(());
        }
        if !self.pointer_sent {
            self.pointer_sent = true;
            if self.with_pointer {
                self.post_pointer()?;
            }
            if !self.with_pointer {
                self.note("pointer.skipped", json!({}));
            }
            self.control_at = Some(now + Duration::from_millis(1000));
            return Ok(());
        }
        if self.control_at.is_some_and(|at| now < at) {
            return Ok(());
        }
        if !self.controls_done {
            self.controls_done = true;
            self.bad_frame_control()?;
        }
        if !self.hold {
            if let Some(rq) = self.client.as_mut() {
                if let Ok(close) = rq.inner.endpoint.close() {
                    let _ = rq.inner.end.send(&close);
                    self.close_by = Some(now + Duration::from_secs(3));
                }
            }
        }
        Ok(())
    }

    /// 向宿主窗口投递几次指针移动（客户区物理像素），经 RenderQueue 回传到
    /// 客户端的页图组件；坐标与回传由客户端汇总记录。
    fn post_pointer(&mut self) -> Result<(), String> {
        #[cfg(windows)]
        {
            let scale = self.live.as_ref().map(|live| live.window.scale_factor()).unwrap_or(1.0) as f32;
            let Some(hwnd) = auto_pub::wininput::find_main_window() else { return Err("找不到宿主窗口".into()) };
            auto_pub::wininput::install_counter(hwnd);
            let client = auto_pub::wininput::client_size(hwnd);
            // 指针点位取自 AUTOPUB_AGE_POINTS（"x,y;x,y"，窗口逻辑坐标）。
            let points: Vec<(f32, f32)> = std::env::var("AUTOPUB_AGE_POINTS")
                .unwrap_or_else(|_| "200,550;220,600;240,650;260,700".into())
                .split(';')
                .map(|pair| {
                    let mut it = pair.split(',');
                    let x = it.next().and_then(|v| v.parse::<f32>().ok()).unwrap_or(0.0);
                    let y = it.next().and_then(|v| v.parse::<f32>().ok()).unwrap_or(0.0);
                    (x, y)
                })
                .collect();
            let mut sent = Vec::new();
            for (x, y) in points {
                let (px, py) = ((x * scale) as i32, (y * scale) as i32);
                auto_pub::wininput::post_mouse_move(hwnd, px, py).ok();
                sent.push(json!({ "logical": [x, y], "physical": [px, py] }));
                std::thread::sleep(Duration::from_millis(40));
            }
            self.note("pointer.posted", json!({ "client": [client.width, client.height], "scale": scale, "moves": sent }));
            // 滚轮：向下 3 格 ×3 次，每次间隔 120 ms。
            // 滚轮规格取自 AUTOPUB_AGE_WHEEL（"次数,每次格数"，负值向下），默认 "3,-3"。
            let spec = std::env::var("AUTOPUB_AGE_WHEEL").unwrap_or_else(|_| "3,-3".into());
            let mut parts = spec.split(',');
            let (times, notches): (i32, i32) = (
                parts.next().and_then(|v| v.parse().ok()).unwrap_or(3),
                parts.next().and_then(|v| v.parse().ok()).unwrap_or(3),
            );
            for _ in 0..times {
                auto_pub::wininput::post_wheel(hwnd, notches * 120);
                std::thread::sleep(Duration::from_millis(120));
            }
            self.note("wheel.posted", json!({ "notches": notches, "times": times }));
            // 键盘：字符 a、c、e，退格一次，再字符 p；预期编辑器文本 "acp"。
            // winit 0.30 需要 WM_KEYDOWN 才能触发 KeyboardInput（单独 WM_CHAR 不会投递）。
            for vk in [0x41u16, 0x43, 0x45] {
                auto_pub::wininput::post_key(hwnd, vk, false);
                std::thread::sleep(Duration::from_millis(60));
            }
            auto_pub::wininput::post_key(hwnd, 0x08, false);
            std::thread::sleep(Duration::from_millis(60));
            auto_pub::wininput::post_key(hwnd, 0x50, false);
            self.note("keys.posted", json!({ "chars": "ace", "backspace": 1, "then": "p", "expected": "acp" }));
        }
        Ok(())
    }

    /// 坏帧：网格索引越界。宿主须拒绝，前台帧计数与像素保持上一可见帧。
    fn bad_frame_control(&mut self) -> Result<(), String> {
        let mut bad = self.client.as_ref().and_then(|rq| rqhost::composed_v2(rq)).ok_or("缺少前台帧")?.clone();
        let mut mesh = triangle();
        mesh.indices = vec![0, 1, 9];
        for op in &mut bad.ops {
            if let DisplayOp::AgeScene(scene) = op {
                scene.mesh_generation += 10;
                scene.mesh = Some(Arc::new(mesh.clone()));
            }
        }
        let live = self.live.as_mut().ok_or("缺少宿主窗口")?;
        let before = live.target.presented_frames();
        let uploads = live.renderer.uploads();
        let rejected = live.renderer.submit(&bad);
        let presented_unchanged = live.target.presented_frames() == before;
        live.renderer.present(&mut live.target)?;
        let uploads_unchanged = uploads == live.renderer.uploads();
        let (_, after, _, _) = self.capture(Some("control-after-bad-frame-target.png"))?;
        let kept = self.live.as_ref().and_then(|live| live.last_png.as_ref()).is_some_and(|good| good == &after);
        self.note(
            "control.bad-frame",
            json!({ "rejected": rejected.is_err(), "error": rejected.err(), "presentedUnchanged": presented_unchanged,
                "previousFrameKept": kept, "meshUploadsUnchanged": uploads_unchanged }),
        );
        Ok(())
    }

    fn summary(&self, abnormal: bool) -> Value {
        json!({
            "pid": std::process::id(),
            "hostDeclaresAge": self.with_age,
            "abnormalExit": abnormal,
            "notes": self.notes,
            "error": self.error,
        })
    }

    /// 正常关窗：释放宿主的 GPU 目标并写汇总。
    fn finish(&mut self, loop_: &ActiveEventLoop) {
        let released = self.live.take().map(|live| live.renderer.release());
        let mut summary = self.summary(false);
        summary["releasedTargets"] = released.as_ref().and_then(|r| r.as_ref().ok()).map(|n| json!(n)).unwrap_or(Value::Null);
        summary["releaseError"] = released.as_ref().and_then(|r| r.as_ref().err().map(|e| json!(e))).unwrap_or(Value::Null);
        summary["error"] = self.error.take().filter(|e| e != "__finish__").map(|e| json!(e)).unwrap_or(Value::Null);
        if let Err(error) = write_json(&self.report.join("summary.json"), &summary) {
            eprintln!("汇总写入失败：{error}");
        }
        self.client = None;
        self.serve.stop(&self.pipe);
        loop_.exit();
    }
}

impl ApplicationHandler for Runner {
    fn resumed(&mut self, _loop_: &ActiveEventLoop) {}

    fn window_event(&mut self, loop_: &ActiveEventLoop, id: WindowId, event: WindowEvent) {
        let Some(live) = self.live.as_mut() else { return };
        if id != live.window.id() {
            return;
        }
        match event {
            WindowEvent::CloseRequested => {
                if let Some(rq) = self.client.as_mut() {
                    if let Ok(close) = rq.inner.endpoint.close() {
                        let _ = rq.inner.end.send(&close);
                        self.close_by = Some(Instant::now() + Duration::from_secs(2));
                        return;
                    }
                }
                self.finish(loop_);
            }
            WindowEvent::CursorMoved { position, .. } => {
                let point = position.to_logical::<f32>(live.window.scale_factor());
                self.cursor = [point.x, point.y];
                let [x, y] = self.cursor;
                if self.close_by.is_none() {
                    if let Some(client) = self.client.as_mut() {
                        client.forward_input(|wid| InputMsg::PointerMoved { wid, x, y });
                    }
                }
            }
            WindowEvent::MouseInput { state, button: WinitButton::Left, .. } => {
                let [x, y] = self.cursor;
                if self.close_by.is_none() {
                    if let Some(client) = self.client.as_mut() {
                        client.forward_input(|wid| match state {
                            ElementState::Pressed => InputMsg::PointerPressed { wid, button: MouseButton::Left, x, y, modifiers: 0 },
                            ElementState::Released => InputMsg::PointerReleased { wid, button: MouseButton::Left, x, y, modifiers: 0 },
                        });
                    }
                }
            }
            WindowEvent::MouseWheel { delta, .. } => {
                let (dx, dy) = match delta {
                    winit::event::MouseScrollDelta::LineDelta(x, y) => (x * rqhost::WHEEL_LINE_PX, y * rqhost::WHEEL_LINE_PX),
                    winit::event::MouseScrollDelta::PixelDelta(p) => (p.x as f32, p.y as f32),
                };
                if self.close_by.is_none() {
                    if let Some(client) = self.client.as_mut() {
                        client.forward_input(|wid| InputMsg::Scroll { wid, dx, dy });
                    }
                }
            }
            WindowEvent::ModifiersChanged(mods) => {
                let s = mods.state();
                self.modifiers = u8::from(s.shift_key())
                    | (u8::from(s.control_key()) << 1)
                    | (u8::from(s.alt_key()) << 2)
                    | (u8::from(s.super_key()) << 3);
            }
            WindowEvent::KeyboardInput { event, .. } => {
                if self.close_by.is_some() {
                    return;
                }
                use winit::event::ElementState as S;
                use winit::keyboard::{Key, KeyCode, PhysicalKey};
                let vk = match event.physical_key {
                    PhysicalKey::Code(code) => match code {
                        KeyCode::Backspace => Some(0x08),
                        KeyCode::Tab => Some(0x09),
                        KeyCode::Enter | KeyCode::NumpadEnter => Some(0x0D),
                        KeyCode::Escape => Some(0x1B),
                        KeyCode::Space => Some(0x20),
                        KeyCode::PageUp => Some(0x21),
                        KeyCode::PageDown => Some(0x22),
                        KeyCode::End => Some(0x23),
                        KeyCode::Home => Some(0x24),
                        KeyCode::ArrowLeft => Some(0x25),
                        KeyCode::ArrowUp => Some(0x26),
                        KeyCode::ArrowRight => Some(0x27),
                        KeyCode::ArrowDown => Some(0x28),
                        KeyCode::Delete => Some(0x2E),
                        KeyCode::Digit0 => Some(0x30),
                        KeyCode::Digit1 => Some(0x31),
                        KeyCode::Digit2 => Some(0x32),
                        KeyCode::Digit3 => Some(0x33),
                        KeyCode::Digit4 => Some(0x34),
                        KeyCode::Digit5 => Some(0x35),
                        KeyCode::Digit6 => Some(0x36),
                        KeyCode::Digit7 => Some(0x37),
                        KeyCode::Digit8 => Some(0x38),
                        KeyCode::Digit9 => Some(0x39),
                        KeyCode::KeyA => Some(0x41),
                        KeyCode::KeyB => Some(0x42),
                        KeyCode::KeyC => Some(0x43),
                        KeyCode::KeyD => Some(0x44),
                        KeyCode::KeyE => Some(0x45),
                        KeyCode::KeyF => Some(0x46),
                        KeyCode::KeyG => Some(0x47),
                        KeyCode::KeyH => Some(0x48),
                        KeyCode::KeyI => Some(0x49),
                        KeyCode::KeyJ => Some(0x4A),
                        KeyCode::KeyK => Some(0x4B),
                        KeyCode::KeyL => Some(0x4C),
                        KeyCode::KeyM => Some(0x4D),
                        KeyCode::KeyN => Some(0x4E),
                        KeyCode::KeyO => Some(0x4F),
                        KeyCode::KeyP => Some(0x50),
                        KeyCode::KeyQ => Some(0x51),
                        KeyCode::KeyR => Some(0x52),
                        KeyCode::KeyS => Some(0x53),
                        KeyCode::KeyT => Some(0x54),
                        KeyCode::KeyU => Some(0x55),
                        KeyCode::KeyV => Some(0x56),
                        KeyCode::KeyW => Some(0x57),
                        KeyCode::KeyX => Some(0x58),
                        KeyCode::KeyY => Some(0x59),
                        KeyCode::KeyZ => Some(0x5A),
                        _ => None,
                    },
                    _ => None,
                };
                let modifiers = self.modifiers;
                if event.state == S::Pressed && (modifiers & 0b0110) == 0 {
                    let text_fallback = match &event.logical_key {
                        Key::Character(s) => Some(s.as_str()),
                        _ => None,
                    };
                    if let Some(text) = event.text.as_deref().or(text_fallback) {
                        for ch in text.chars().filter(|ch| ch.is_ascii_graphic() || *ch == ' ') {
                            if let Some(client) = self.client.as_mut() {
                                client.forward_input(|wid| InputMsg::CharTyped { wid, ch });
                            }
                        }
                    }
                }
                if let (Some(key), Some(client)) = (vk, self.client.as_mut()) {
                    client.forward_input(|wid| match event.state {
                        S::Pressed => InputMsg::KeyPressed { wid, key, modifiers },
                        S::Released => InputMsg::KeyReleased { wid, key, modifiers },
                    });
                }
            }
            WindowEvent::Focused(focused) => {
                if self.close_by.is_none() {
                    if let Some(client) = self.client.as_mut() {
                        client.forward_focus(focused);
                    }
                }
            }
            WindowEvent::ScaleFactorChanged { scale_factor, .. } => {
                self.note("window.scale-changed", json!({ "scale": scale_factor }));
            }
            _ => {}
        }
    }

    fn about_to_wait(&mut self, loop_: &ActiveEventLoop) {
        if let Err(error) = self.poll(loop_) {
            if error != "__finish__" {
                self.error = Some(error);
            }
            self.finish(loop_);
            return;
        }
        loop_.set_control_flow(ControlFlow::WaitUntil(Instant::now() + Duration::from_millis(8)));
    }
}

fn run_host(pipe: &str, report: &Path, with_age: bool, hold: bool, with_pointer: bool) -> Result<(), String> {
    std::fs::create_dir_all(report).map_err(|e| e.to_string())?;
    let (serve, claim) = RqServe::start(pipe).map_err(|e| format!("{e:?}"))?;
    let mut runner = Runner {
        pipe: pipe.to_string(),
        serve,
        _claim: claim,
        ids: RqIds::default(),
        client: None,
        close_by: None,
        live: None,
        report: report.to_path_buf(),
        with_age,
        hold,
        with_pointer,
        notes: vec![],
        error: None,
        controls_done: false,
        stable: None,
        last_check: None,
        pointer_sent: false,
        control_at: None,
        reclaimed_at: None,
        cursor: [0.0; 2],
        modifiers: 0,
        started: Instant::now(),
    };
    let mut failure = EventLoop::new().map_err(|e| e.to_string())?.run_app(&mut runner).err().map(|e| e.to_string());
    if runner.live.is_some() {
        // 事件循环异常退出：释放宿主并写汇总。
        let released = runner.live.take().map(|live| live.renderer.release());
        let mut summary = runner.summary(true);
        summary["releasedTargets"] = released.as_ref().and_then(|r| r.as_ref().ok()).map(|n| json!(n)).unwrap_or(Value::Null);
        summary["releaseError"] = released.as_ref().and_then(|r| r.as_ref().err().map(|e| json!(e))).unwrap_or(Value::Null);
        let _ = write_json(&report.join("summary.json"), &summary);
        failure = failure.or_else(|| runner.error.clone().filter(|e| e != "__finish__"));
    }
    runner.serve.stop(pipe);
    failure.map_or(Ok(()), Err)
}

fn main() {
    if let Err(error) = run() {
        eprintln!("AGE 探针失败：{error}");
        std::process::exit(1);
    }
}

fn run() -> Result<(), String> {
    let usage = "用法：auto-pub-age-probe host <pipe> <目录> [--no-age] [--hold] | client <pipe> <目录> [--sample <ad>] [--zoom 0.6]";
    let args: Vec<String> = std::env::args().skip(1).collect();
    let (mode, pipe, dir) = match args.as_slice() {
        [mode, pipe, dir, ..] if mode == "host" || mode == "client" => (mode.as_str(), pipe.as_str(), Path::new(dir)),
        _ => return Err(usage.into()),
    };
    auto_host_runtime::set_ui_host_install_hook(auto_ui_runtime::install_ui_host_capabilities);
    auto_ui_runtime::install_ui_host_capabilities();
    match mode {
        "host" => run_host(
            pipe,
            dir,
            !args.iter().any(|a| a == "--no-age"),
            args.iter().any(|a| a == "--hold"),
            !args.iter().any(|a| a == "--no-pointer"),
        ),
        _ => run_client(pipe, dir),
    }
}
