//! PLAN-007 T-02：AGE 原生工作区宿主与 RenderQueue 客户端桥接。
//!
//! - [`AgeSurfaceHost`]：基于 AutoUI/AGP `SurfaceRuntime` 合成 UI `DisplayList`
//!   与 1×1 逻辑像素 `AgeScene` 门户，并在窗口大小或系统缩放变化时保持上次有效帧。
//! - [`AgeAppSource`]：包装 `HeadlessFrameSource<App>`，提供 `CAP_AGE_SCENE` 能力、
//!   脏门控 40 ms 节拍、放宽的位图上传预算（128 MiB/s）、快捷键与导出弹窗焦点同步，
//!   以及退出时的旁车清理。
//! - [`run_embedded`]：Windows 默认入口（主线程 winit 窗口 + Win32 对话框 + `AgeSurfaceHost`，
//!   工作线程跑 `ClientPump<AgeAppSource>` 与 `App` 会话）。
//! - [`run_standalone_host`] / [`run_standalone_client`]：显式双进程 RenderQueue 入口，
//!   用于断连回收、能力缺失与独立重开验收。

use super::*;
use agp::assets::glb::{MaterialDef, MeshData, ModelData};
use agp::core::composition::{MountKind, PortalId, Rect, SurfaceId, ViewId};
use agp::host::iced_surface::{SurfaceElement, SurfaceUi};
use agp::host::surface_runtime::{IcedContent, Scene3dContent, SurfaceContent, SurfaceRuntime};
use agp::render3d::{MeshInstance, MeshPipeline, MeshStore};
use agp::renderer::{target::OffscreenTarget, GpuDevice, WindowTarget};
use auto_ui_runtime::ui::desktop_protocol::{
    age_scene::{AgeMesh, AgeScene, CAP_AGE_SCENE},
    client_runtime::{ClientConfig, ClientExit, ClientPump},
    endpoint::{BitmapUpload, FrameSource},
    headless::HeadlessFrameSource,
    message::{
        CapabilitySet, ControlMsg, DisplayList, DisplayOp, FrameMsg, InputMsg, MouseButton,
        ProtocolMsg, WRect,
    },
    rqhost::{self, RqClient, RqEvent, RqIds, RqServe},
    transport::PipeClaim,
};
use auto_ui_runtime::ui::iced::broker_surface::displaylist_wgpu_element;
use glam::Mat4;
use iced_wgpu::core::Color as IcedColor;
use std::collections::BTreeMap;
use std::sync::atomic::AtomicBool;
use std::sync::mpsc;
use winit::{
    application::ApplicationHandler,
    dpi::{LogicalPosition, LogicalSize, PhysicalSize},
    event::{ElementState, Ime, MouseButton as WinitButton, WindowEvent},
    event_loop::{ActiveEventLoop, ControlFlow, EventLoop},
    keyboard::{Key, KeyCode, PhysicalKey},
    window::{Window, WindowId},
};

const APP_NAME: &str = "autopub-age";
const DEFAULT_WIDTH: f32 = 1280.0;
const DEFAULT_HEIGHT: f32 = 800.0;

static AGE_ACTIVE: AtomicBool = AtomicBool::new(false);
static EXIT_REQUESTED: AtomicBool = AtomicBool::new(false);
// Opt-in only for the embedded visual replay. Match the submitted revision
// before capturing so an older frame cannot serve as typing evidence.
pub(super) static VISUAL_CAPTURE: std::sync::OnceLock<PathBuf> = std::sync::OnceLock::new();
pub(super) static LONG_FRAME_EVIDENCE: AtomicBool = AtomicBool::new(false);
pub(super) static PAGE_CAPTURE: AtomicU64 = AtomicU64::new(0);
static VISUAL_REV: AtomicU64 = AtomicU64::new(u64::MAX);
static DIALOG_TX: std::sync::OnceLock<Mutex<Option<mpsc::Sender<DialogRequest>>>> =
    std::sync::OnceLock::new();
static SCALE_OVERRIDE: std::sync::OnceLock<Mutex<Option<f32>>> = std::sync::OnceLock::new();

enum DialogRequest {
    Open {
        filter: String,
        reply: mpsc::SyncSender<String>,
    },
    Save {
        default_name: String,
        reply: mpsc::SyncSender<String>,
    },
}

/// 当前进程是否正运行于 AGE 模式。
pub(crate) fn is_active() -> bool {
    AGE_ACTIVE.load(Ordering::SeqCst)
}

/// 请求 AGE 宿主发起优雅关闭握手并退出主循环。
pub(crate) fn request_exit() {
    EXIT_REQUESTED.store(true, Ordering::SeqCst);
}

/// 若启动时传入 `--age-scale <f32>`，返回显式逻辑缩放覆盖值。
pub(crate) fn scale_override() -> Option<f32> {
    SCALE_OVERRIDE.get().and_then(|m| *m.lock().unwrap())
}

/// 若 AGE 主线程对话框桥在线，在主窗口线程打开系统选择框；否则返回 `None` 由调用方直调。
pub(crate) fn open_dialog_via_host(filter: &str) -> Option<String> {
    let tx = DIALOG_TX.get()?.lock().ok()?.clone()?;
    let (reply_tx, reply_rx) = mpsc::sync_channel(1);
    tx.send(DialogRequest::Open {
        filter: filter.to_string(),
        reply: reply_tx,
    })
    .ok()?;
    Some(reply_rx.recv().unwrap_or_default())
}

/// 若 AGE 主线程对话框桥在线，在主窗口线程打开系统保存框；否则返回 `None` 由调用方直调。
pub(crate) fn save_dialog_via_host(default_name: &str) -> Option<String> {
    let tx = DIALOG_TX.get()?.lock().ok()?.clone()?;
    let (reply_tx, reply_rx) = mpsc::sync_channel(1);
    tx.send(DialogRequest::Save {
        default_name: default_name.to_string(),
        reply: reply_tx,
    })
    .ok()?;
    Some(reply_rx.recv().unwrap_or_default())
}

fn identity_matrix() -> [f32; 16] {
    let mut m = [0.0; 16];
    m[0] = 1.0;
    m[5] = 1.0;
    m[10] = 1.0;
    m[15] = 1.0;
    m
}

fn unit_triangle() -> AgeMesh {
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

struct ReplayPanel(DisplayList, f32);

impl SurfaceUi for ReplayPanel {
    type Message = String;

    fn view(&self) -> SurfaceElement<'_, String> {
        displaylist_wgpu_element(&self.0, self.1)
    }

    fn update(&mut self, _: String) {}

    fn background(&self) -> IcedColor {
        IcedColor::from_rgb8(244, 243, 236)
    }

    fn as_any(&self) -> &dyn std::any::Any {
        self
    }

    fn as_any_mut(&mut self) -> &mut dyn std::any::Any {
        self
    }
}

struct SceneTarget {
    surface: SurfaceId,
    portal: PortalId,
    view: ViewId,
    generation: u64,
    instance: (String, String),
    viewport: WRect,
}

/// 基于 AGP `SurfaceRuntime` 的可调尺寸 AGE 合成宿主。
pub(crate) struct AgeSurfaceHost {
    runtime: SurfaceRuntime,
    ui: SurfaceId,
    view: ViewId,
    scene: Option<SceneTarget>,
    uploads: u64,
    size: [f32; 2],
    scale: f32,
}

impl AgeSurfaceHost {
    fn new(
        gpu: GpuDevice,
        size: [f32; 2],
        scale: f32,
        format: iced_wgpu::wgpu::TextureFormat,
    ) -> Result<Self, String> {
        let ui = IcedContent::borrowed(
            &gpu,
            size,
            Box::new(ReplayPanel(
                DisplayList {
                    clear: None,
                    ops: Vec::new(),
                },
                scale.max(1.0),
            )),
        );
        let mut runtime = SurfaceRuntime::new(gpu).map_err(|error| error.to_string())?;
        runtime.set_window_format(format);
        let ui = runtime
            .add_surface(size, SurfaceContent::Iced(Box::new(ui)))
            .map_err(|error| error.to_string())?;
        let view = runtime
            .add_view(ui, true)
            .map_err(|error| error.to_string())?;
        Ok(Self {
            runtime,
            ui,
            view,
            scene: None,
            uploads: 0,
            size,
            scale: scale.max(1.0),
        })
    }

    fn resize(&mut self, logical_size: [f32; 2], scale: f32) -> Result<(), String> {
        let w = logical_size[0].max(1.0);
        let h = logical_size[1].max(1.0);
        self.runtime
            .resize_surface(self.ui, [w, h])
            .map_err(|error| error.to_string())?;
        self.size = [w, h];
        self.scale = scale.max(1.0);
        self.runtime.with_ui_mut(self.ui, |ui| {
            if let Some(panel) = ui.as_any_mut().downcast_mut::<ReplayPanel>() {
                panel.1 = self.scale;
            }
        });
        Ok(())
    }

    fn submit(&mut self, frame: &DisplayList) -> Result<(), String> {
        let command = frame.age_scene().ok_or("missing AGE scene command")?;
        let area = command.viewport;
        if area.x + area.w > self.size[0] || area.y + area.h > self.size[1] {
            return Err("AGE scene viewport exceeds parent surface".into());
        }
        let needs_mesh = self
            .scene
            .as_ref()
            .is_none_or(|scene| scene.generation != command.mesh_generation);
        let staged = if needs_mesh {
            Some(upload_mesh(self.runtime.gpu(), command)?)
        } else {
            None
        };
        if let Some(scene) = &mut self.scene {
            if scene.viewport != area {
                self.runtime
                    .resize_surface(scene.surface, [area.w, area.h])
                    .map_err(|error| error.to_string())?;
                self.runtime
                    .set_portal_mount(scene.portal, portal_mount(command))
                    .map_err(|error| error.to_string())?;
                scene.viewport = area;
            }
            if let Some((store, instance)) = staged {
                self.runtime
                    .with_scene3d_mut(scene.surface, |content, _| {
                        content.store = store;
                    })
                    .ok_or("missing AGE scene surface")?;
                scene.instance = instance;
                scene.generation = command.mesh_generation;
                self.uploads += 1;
            }
        } else if let Some((store, instance)) = staged {
            let pipeline = MeshPipeline::new(self.runtime.gpu(), OffscreenTarget::FORMAT)
                .map_err(|error| error.to_string())?;
            let content = Scene3dContent {
                screen_overlay: None,
                text_overlay: None,
                hud_overlay: None,
                mesh: pipeline,
                store,
                instances: Vec::new(),
                sky: [0.05, 0.07, 0.1, 1.0],
                view_proj: Mat4::from_cols_array(&command.view_projection),
            };
            let surface = self
                .runtime
                .add_surface([area.w, area.h], SurfaceContent::Scene3d(Box::new(content)))
                .map_err(|error| error.to_string())?;
            let view = match self.runtime.add_view(surface, false) {
                Ok(view) => view,
                Err(error) => {
                    let _ = self.runtime.drop_surface(surface);
                    return Err(error.to_string());
                }
            };
            let portal = match self
                .runtime
                .add_portal(self.view, surface, portal_mount(command), false)
            {
                Ok(portal) => portal,
                Err(error) => {
                    let _ = self.runtime.drop_viewed_surface(view);
                    return Err(error.to_string());
                }
            };
            self.scene = Some(SceneTarget {
                surface,
                portal,
                view,
                generation: command.mesh_generation,
                instance,
                viewport: area,
            });
            self.uploads += 1;
        }
        let scene = self.scene.as_ref().ok_or("missing AGE scene resource")?;
        self.runtime
            .with_scene3d_mut(scene.surface, |content, _| {
                content.view_proj = Mat4::from_cols_array(&command.view_projection);
                content.instances = vec![MeshInstance {
                    mesh: scene.instance.clone(),
                    model: Mat4::from_cols_array(&command.transform),
                }];
            })
            .ok_or("missing AGE scene target")?;
        self.runtime
            .with_ui_mut(self.ui, |ui| {
                if let Some(panel) = ui.as_any_mut().downcast_mut::<ReplayPanel>() {
                    panel.0 = frame.clone();
                    panel
                        .0
                        .ops
                        .retain(|op| !matches!(op, DisplayOp::AgeScene(_)));
                }
            })
            .ok_or("missing AGE UI target")?;
        Ok(())
    }

    fn present(&mut self, target: &mut WindowTarget) -> Result<(), String> {
        self.runtime
            .frame(Some(target), &Default::default())
            .map_err(|error| error.to_string())
    }

    fn gpu(&self) -> &GpuDevice {
        self.runtime.gpu()
    }

    fn uploads(&self) -> u64 {
        self.uploads
    }

    fn capture_window(&mut self) -> Option<(String, Vec<u8>, u32, u32)> {
        self.runtime.capture(self.ui, "autopub-age-window")
    }

    fn release(mut self) -> Result<usize, String> {
        if let Some(scene) = self.scene.take() {
            self.runtime
                .remove_portal(scene.portal)
                .map_err(|error| error.to_string())?;
            self.runtime
                .drop_viewed_surface(scene.view)
                .map_err(|error| error.to_string())?;
        }
        self.runtime
            .drop_viewed_surface(self.view)
            .map_err(|error| error.to_string())?;
        self.runtime
            .gpu()
            .device()
            .poll(iced_wgpu::wgpu::PollType::wait_indefinitely())
            .map_err(|error| error.to_string())?;
        Ok(self.runtime.live_target_slots())
    }
}

fn portal_mount(command: &AgeScene) -> MountKind {
    let rect = command.viewport;
    MountKind::Flat2d {
        offset: [rect.x, rect.y],
        scale: [1.0, 1.0],
        clip: Rect::at(rect.x, rect.y, rect.w, rect.h),
    }
}

fn upload_mesh(gpu: &GpuDevice, command: &AgeScene) -> Result<(MeshStore, (String, String)), String> {
    let mesh = command.mesh.as_ref().ok_or("unresolved AGE mesh")?;
    let name = "mesh".to_owned();
    let identity = format!("age-static/{}", command.mesh_generation);
    let model = ModelData {
        source_sha256: identity.clone(),
        meshes: vec![MeshData {
            visual: None,
            name: name.clone(),
            positions: mesh.vertices.iter().map(|v| [v[0], v[1], v[2]]).collect(),
            normals: mesh.vertices.iter().map(|v| [v[3], v[4], v[5]]).collect(),
            indices: mesh.indices.clone(),
            material: MaterialDef {
                name: name.clone(),
                base_color: mesh.color,
                metallic: 0.0,
                roughness: 0.5,
            },
        }],
    };
    let mut store = MeshStore::default();
    store
        .get_or_upload(gpu, &model, 0)
        .map_err(|error| error.to_string())?;
    Ok((store, (identity, name)))
}

// ---------------------------------------------------------------------------
// 客户端：AutoPub App -> HeadlessFrameSource -> AgeAppSource -> ClientPump
// ---------------------------------------------------------------------------

pub(crate) struct AgeAppSource {
    ui: HeadlessFrameSource<App>,
    rev: u64,
    last_tick: Option<Instant>,
    last_loading_heartbeat: Option<Instant>,
    bitmap_followup: bool,
    pending_mesh: Option<u64>,
    sent_mesh: Option<(u64, u8, u64)>,
    mesh_acknowledged: Option<u64>,
    scene: AgeScene,
    last_display_rev: Option<u64>,
}

impl AgeAppSource {
    fn new(app: App, width: f32, height: f32) -> Self {
        let mut ui = HeadlessFrameSource::new(app, width, height);
        // 多页 Typst 页图首帧可能超过默认 8 MiB/s 预算，放宽窗口上传额度避免回滚死锁。
        ui.set_upload_budget_bytes_per_window(128 * 1024 * 1024);
        Self {
            ui,
            rev: 1,
            last_tick: None,
            last_loading_heartbeat: None,
            bitmap_followup: false,
            pending_mesh: None,
            sent_mesh: None,
            mesh_acknowledged: None,
            scene: AgeScene {
                viewport: WRect {
                    x: 0.0,
                    y: 0.0,
                    w: 1.0,
                    h: 1.0,
                },
                mesh_generation: 1,
                mesh: Some(Arc::new(unit_triangle())),
                transform: identity_matrix(),
                view_projection: identity_matrix(),
            },
            last_display_rev: None,
        }
    }

    fn sync_export_focus(&mut self) {
        if let Some(target_save) = self.ui.component_mut().take_age_export_focus_target() {
            self.ui
                .component_mut()
                .on(Msg::ExportFocused(target_save));
        }
    }

    fn handle_age_shortcut(&mut self, input: &InputMsg) -> bool {
        let InputMsg::KeyPressed { key, modifiers, .. } = input else {
            return false;
        };
        let app = self.ui.component_mut();
        if app.is_export_open() {
            match *key {
                0x1B => {
                    app.on(Msg::ExportClose);
                    self.sync_export_focus();
                    return true;
                }
                0x09 => {
                    app.on(Msg::ExportTab);
                    self.sync_export_focus();
                    return true;
                }
                0x0D => {
                    if app.is_export_save_focused() {
                        app.on(Msg::ExportConfirm);
                    } else {
                        app.on(Msg::ExportClose);
                    }
                    self.sync_export_focus();
                    return true;
                }
                _ => {}
            }
        }
        if let Some(combo) = shortcut_combo(*key, *modifiers) {
            if let Some(msg) = app.key_message(&combo) {
                app.on(msg);
                self.sync_export_focus();
                return true;
            }
        }
        false
    }
}

impl Drop for AgeAppSource {
    fn drop(&mut self) {
        self.ui.component_mut().shutdown_preview();
    }
}

impl FrameSource for AgeAppSource {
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
        if VISUAL_CAPTURE.get().is_some()
            && self.ui.component().writing.visual()
            && (self.ui.component().doc.is_dirty() || self.ui.component().web.open
                || !self.ui.component().notes.painted.is_empty()
                || (PAGE_CAPTURE.load(Ordering::Relaxed) == 15
                    && self.ui.component().current_page() == Some(15)
                    && self.ui.component().preview.page(15).is_some()))
        {
            let _ = VISUAL_REV.compare_exchange(u64::MAX, self.rev, Ordering::Relaxed, Ordering::Relaxed);
        }
        let display_rev = self
            .ui
            .component()
            .preview
            .display
            .as_ref()
            .map(|d| d.revision);
        if display_rev != self.last_display_rev && display_rev.is_some() {
            self.last_display_rev = display_rev;
            self.scene.mesh_generation += 1;
        }
        let mut list = self.ui.render_frame_v2();
        let mut scene = self.scene.clone();
        if self.mesh_acknowledged == Some(scene.mesh_generation) {
            scene.mesh = None;
        }
        self.pending_mesh = scene.mesh.as_ref().map(|_| scene.mesh_generation);
        list.ops.push(DisplayOp::AgeScene(Box::new(scene)));
        list
    }

    fn on_input(&mut self, input: &InputMsg) {
        let app = self.ui.component_mut();
        match input {
            InputMsg::KeyPressed { key, modifiers, .. } if app.palette_key(*key as u32, *modifiers as u32) => {
                self.rev += 1;
                return;
            }
            InputMsg::ImePreedit { text, .. } => app.writing.composing = !text.is_empty(),
            InputMsg::ImeCommit { .. } | InputMsg::ImeCancelled { .. } => app.writing.composing = false,
            InputMsg::KeyPressed { key: key @ (0x59 | 0x5A), modifiers, .. }
                if modifiers & 0b1110 == 0b0010 && app.writing_history_active() =>
            {
                app.history_step(*key == 0x59 || modifiers & 1 != 0);
                self.rev += 1;
                return;
            }
            _ => {}
        }
        if self.handle_age_shortcut(input) {
            self.rev += 1;
            return;
        }
        let before = self.ui.revision();
        self.ui.on_input(input);
        self.sync_export_focus();
        let dirty = self.ui.component_mut().take_age_dirty();
        if self.ui.revision() != before || dirty {
            self.rev += 1;
        }
    }

    fn on_control(&mut self, control: &ControlMsg) {
        if let ControlMsg::Resize { width, height, .. } = control {
            auto_ui_runtime::ui::style::theme::set_window_width(*width);
            auto_ui_runtime::ui::style::theme::set_window_height(*height);
            self.ui
                .component_mut()
                .on_viewport_geometry_changed(*width, *height);
        }
        if matches!(control, ControlMsg::Close { .. }) {
            self.ui.component_mut().shutdown_preview();
        }
        let before = self.ui.revision();
        self.ui.on_control(control);
        if self.ui.revision() != before {
            self.rev += 1;
        }
    }

    fn poll_tick(&mut self) {
        let now = Instant::now();
        if self
            .last_tick
            .is_some_and(|t| now.duration_since(t) < Duration::from_millis(40))
        {
            if std::mem::take(&mut self.bitmap_followup) {
                self.rev += 1;
            }
            return;
        }
        self.last_tick = Some(now);
        self.ui.component_mut().on(Msg::Tick);
        self.sync_export_focus();
        let dirty = self.ui.component_mut().take_age_dirty();
        let loading_pulse = self.ui.component().preview.status.in_progress()
            && self
                .last_loading_heartbeat
                .is_none_or(|t| now.duration_since(t) >= Duration::from_millis(500));
        if loading_pulse {
            self.last_loading_heartbeat = Some(now);
        }
        if dirty || loading_pulse || std::mem::take(&mut self.bitmap_followup) {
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

// ---------------------------------------------------------------------------
// 键盘与修饰映射
// ---------------------------------------------------------------------------

pub(crate) fn vk_from_keycode(code: KeyCode) -> Option<u32> {
    Some(match code {
        KeyCode::Backspace => 0x08,
        KeyCode::Tab => 0x09,
        KeyCode::Enter | KeyCode::NumpadEnter => 0x0D,
        KeyCode::Escape => 0x1B,
        KeyCode::Space => 0x20,
        KeyCode::PageUp => 0x21,
        KeyCode::PageDown => 0x22,
        KeyCode::End => 0x23,
        KeyCode::Home => 0x24,
        KeyCode::ArrowLeft => 0x25,
        KeyCode::ArrowUp => 0x26,
        KeyCode::ArrowRight => 0x27,
        KeyCode::ArrowDown => 0x28,
        KeyCode::Insert => 0x2D,
        KeyCode::Delete => 0x2E,
        KeyCode::Digit0 => 0x30,
        KeyCode::Digit1 => 0x31,
        KeyCode::Digit2 => 0x32,
        KeyCode::Digit3 => 0x33,
        KeyCode::Digit4 => 0x34,
        KeyCode::Digit5 => 0x35,
        KeyCode::Digit6 => 0x36,
        KeyCode::Digit7 => 0x37,
        KeyCode::Digit8 => 0x38,
        KeyCode::Digit9 => 0x39,
        KeyCode::KeyA => 0x41,
        KeyCode::KeyB => 0x42,
        KeyCode::KeyC => 0x43,
        KeyCode::KeyD => 0x44,
        KeyCode::KeyE => 0x45,
        KeyCode::KeyF => 0x46,
        KeyCode::KeyG => 0x47,
        KeyCode::KeyH => 0x48,
        KeyCode::KeyI => 0x49,
        KeyCode::KeyJ => 0x4A,
        KeyCode::KeyK => 0x4B,
        KeyCode::KeyL => 0x4C,
        KeyCode::KeyM => 0x4D,
        KeyCode::KeyN => 0x4E,
        KeyCode::KeyO => 0x4F,
        KeyCode::KeyP => 0x50,
        KeyCode::KeyQ => 0x51,
        KeyCode::KeyR => 0x52,
        KeyCode::KeyS => 0x53,
        KeyCode::KeyT => 0x54,
        KeyCode::KeyU => 0x55,
        KeyCode::KeyV => 0x56,
        KeyCode::KeyW => 0x57,
        KeyCode::KeyX => 0x58,
        KeyCode::KeyY => 0x59,
        KeyCode::KeyZ => 0x5A,
        _ => return None,
    })
}

pub(crate) fn compose_modifiers(winit_mods: u8, armed_ctrl: bool, armed_shift: bool) -> u8 {
    let mut m = winit_mods;
    if armed_shift {
        m |= 0b0001;
    }
    if armed_ctrl {
        m |= 0b0010;
    }
    m
}

/// 将 wire `KeyPressed` 转成 `App::key_message` 的快捷键拼写；
/// `Ctrl+Z/Y/C/V/X/A` 不拦截，保留给 `CodeEditor` 内置撤销／剪贴板／全选。
pub(crate) fn shortcut_combo(vk: u32, modifiers: u8) -> Option<String> {
    let shift = (modifiers & 0b0001) != 0;
    let ctrl = (modifiers & 0b0010) != 0;
    let alt = (modifiers & 0b0100) != 0;
    if vk == 0x09 && !ctrl && !alt {
        return Some(if shift { "Shift+Tab" } else { "Tab" }.to_string());
    }
    if ctrl && !alt && (0x41..=0x5A).contains(&vk) {
        let ch = (vk as u8) as char;
        if matches!(ch, 'Z' | 'Y' | 'C' | 'V' | 'X' | 'A') {
            return None;
        }
        return Some(format!("Ctrl+{ch}"));
    }
    None
}

// ---------------------------------------------------------------------------
// 宿主事件循环（嵌入模式 & 独立宿主）
// ---------------------------------------------------------------------------

struct LiveWindow {
    window: Arc<Window>,
    renderer: AgeSurfaceHost,
    target: WindowTarget,
    revision: Option<u64>,
    scale: f32,
    logical_size: [f32; 2],
    last_png_sha: Option<String>,
    first_frame_logged: bool,
    first_image_frame_logged: bool,
    last_recorded_image_ops: usize,
}

impl LiveWindow {
    fn new(loop_: &ActiveEventLoop, age_scale: Option<f32>) -> Result<Self, String> {
        let init_attrs = match age_scale {
            Some(scale) => Window::default_attributes()
                .with_title("AutoPub")
                .with_inner_size(PhysicalSize::new(
                    (DEFAULT_WIDTH * scale).round() as u32,
                    (DEFAULT_HEIGHT * scale).round() as u32,
                )),
            None => Window::default_attributes()
                .with_title("AutoPub")
                .with_inner_size(LogicalSize::new(DEFAULT_WIDTH, DEFAULT_HEIGHT)),
        };
        let window = Arc::new(loop_.create_window(init_attrs).map_err(|e| e.to_string())?);
        #[cfg(windows)]
        if let Some(hwnd) = wininput::find_main_window() {
            let _ = wininput::install_counter(hwnd);
        }
        let scale = age_scale.unwrap_or_else(|| window.scale_factor() as f32).max(1.0);
        let size = window.inner_size();
        let logical_size = [
            (size.width as f32 / scale).max(1.0),
            (size.height as f32 / scale).max(1.0),
        ];
        let gpu = GpuDevice::new().map_err(|e| e.to_string())?;
        let target =
            WindowTarget::new(&gpu, window.clone(), size.width.max(1), size.height.max(1))
                .map_err(|e| e.to_string())?;
        let renderer = AgeSurfaceHost::new(gpu, logical_size, scale, target.format())?;
        Ok(Self {
            window,
            renderer,
            target,
            revision: None,
            scale,
            logical_size,
            last_png_sha: None,
            first_frame_logged: false,
            first_image_frame_logged: false,
            last_recorded_image_ops: 0,
        })
    }

    fn effective_scale(&self, age_scale: Option<f32>) -> f32 {
        age_scale
            .unwrap_or_else(|| self.window.scale_factor() as f32)
            .max(1.0)
    }
}

fn host_capabilities(with_age: bool) -> CapabilitySet {
    let mut caps = CapabilitySet::all_optional();
    if with_age {
        caps.optional.push(CAP_AGE_SCENE.into());
    }
    caps
}

fn op_counts(list: &DisplayList) -> BTreeMap<String, usize> {
    let mut counts = BTreeMap::new();
    for op in &list.ops {
        let name = format!("{op:?}");
        let name = name.split([' ', '{', '(']).next().unwrap_or("").to_string();
        *counts.entry(name).or_insert(0) += 1;
    }
    counts
}

struct HostRunner {
    pipe: String,
    serve: Arc<RqServe>,
    _claim: PipeClaim,
    ids: RqIds,
    client: Option<RqClient>,
    live: Option<LiveWindow>,
    with_age: bool,
    age_scale: Option<f32>,
    embedded: bool,
    report: Option<PathBuf>,
    dialog_rx: Option<mpsc::Receiver<DialogRequest>>,
    close_by: Option<Instant>,
    reclaimed_at: Option<Instant>,
    cursor: [f32; 2],
    modifiers: u8,
    started: Instant,
    notes: Vec<Value>,
    error: Option<String>,
    finished: bool,
}

impl HostRunner {
    fn note(&mut self, kind: &str, data: Value) {
        if self.embedded {
            record_host_event(kind, data.clone());
        }
        let unix_ms = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_millis() as u64)
            .unwrap_or_default();
        self.notes
            .push(json!({ "kind": kind, "data": data, "unixMs": unix_ms }));
    }

    fn initiate_close(&mut self, loop_: &ActiveEventLoop) {
        if self.close_by.is_some() {
            return;
        }
        if let Some(rq) = self.client.as_mut() {
            if let Ok(close) = rq.inner.endpoint.close() {
                let _ = rq.inner.end.send(&close);
                self.close_by = Some(Instant::now() + Duration::from_secs(5));
                return;
            }
        }
        self.finish(loop_, "NoClient");
    }

    fn present_frame(&mut self, frame: &DisplayList, revision: u64) -> Result<(), String> {
        let counts = op_counts(frame);
        let image_ops = counts.get("Image").copied().unwrap_or(0);
        let age_ops = counts.get("AgeScene").copied().unwrap_or(0);
        let live = self.live.as_mut().ok_or("缺少宿主窗口")?;
        if let Err(error) = live.renderer.submit(frame) {
            live.revision = Some(revision);
            self.note(
                "age.frame.rejected",
                json!({ "revision": revision, "error": error }),
            );
            return Ok(());
        }
        let before = live.target.presented_frames();
        live.renderer.present(&mut live.target)?;
        live.revision = Some(revision);
        let after = live.target.presented_frames();
        if after == before {
            return Ok(());
        }
        let visual = VISUAL_CAPTURE.get().filter(|_| {
            let wanted = VISUAL_REV.load(Ordering::Relaxed);
            wanted != 0 && wanted <= revision
        });
        let should_capture = LONG_FRAME_EVIDENCE.load(Ordering::Relaxed) || visual.is_some()
            || !live.first_frame_logged || (!live.first_image_frame_logged && image_ops >= 2)
            || (image_ops != live.last_recorded_image_ops && image_ops >= 2);
        if should_capture {
            live.first_frame_logged = true;
            if image_ops >= 2 {
                live.first_image_frame_logged = true;
            }
            live.last_recorded_image_ops = image_ops;
            let sha = live
                .renderer
                .capture_window()
                .map(|(s, png, _, _)| {
                    if let Some(path) = visual {
                        if std::fs::File::create_new(path).and_then(|mut file|
                            std::io::Write::write_all(&mut file, &png)).is_ok() {
                            VISUAL_REV.store(0, Ordering::Relaxed);
                        }
                    }
                    s
                })
                .unwrap_or_default();
            live.last_png_sha = Some(sha.clone());
            let phys = live.window.inner_size();
            let device_report = live.renderer.gpu().token().to_report();
            let data = json!({
                "revision": revision,
                "presentedFrames": after,
                "imageOps": image_ops,
                "ageSceneCount": age_ops,
                "meshUploads": live.renderer.uploads(),
                "scale": live.scale,
                "logicalSize": live.logical_size,
                "physicalSize": [phys.width, phys.height],
                "device": device_report,
                "targetPngSha256": sha,
                "visualSnapshot": visual.is_some() && VISUAL_REV.load(Ordering::Relaxed) == 0,
            });
            self.note("age.frame", data);
        }
        Ok(())
    }

    fn sync_window_geometry(&mut self, phys: PhysicalSize<u32>) {
        if phys.width == 0 || phys.height == 0 {
            return;
        }
        let Some(live) = self.live.as_mut() else {
            return;
        };
        let scale = live.effective_scale(self.age_scale);
        let logical = [
            (phys.width as f32 / scale).max(1.0),
            (phys.height as f32 / scale).max(1.0),
        ];
        if let Err(err) = live.target.handle_resize(live.renderer.gpu(), phys.width, phys.height) {
            self.note("age.resize.error", json!({ "error": err.to_string() }));
            return;
        }
        if let Err(err) = live.renderer.resize(logical, scale) {
            self.note("age.resize.error", json!({ "error": err }));
            return;
        }
        live.scale = scale;
        live.logical_size = logical;
        live.first_image_frame_logged = false;
        if self.close_by.is_none() {
            if let Some(rq) = self.client.as_mut() {
                if let Some(surface) = rq.inner.endpoint.surface {
                    let _ = rq.inner.end.send(&ProtocolMsg::Frame(FrameMsg::Resize {
                        surface,
                        width: logical[0],
                        height: logical[1],
                    }));
                }
            }
        }
    }

    fn poll(&mut self, loop_: &ActiveEventLoop) -> Result<(), String> {
        if let Some(rx) = &self.dialog_rx {
            while let Ok(req) = rx.try_recv() {
                match req {
                    DialogRequest::Open { filter, reply } => {
                        let ans = auto_ui_runtime::ui::dialog::open(&filter);
                        let _ = reply.send(ans);
                    }
                    DialogRequest::Save {
                        default_name,
                        reply,
                    } => {
                        let ans = auto_ui_runtime::ui::dialog::save(&default_name);
                        let _ = reply.send(ans);
                    }
                }
            }
        }
        if self.client.is_none() && self.live.is_none() {
            let pending = self
                .serve
                .pending
                .lock()
                .map_err(|e| e.to_string())?
                .pop();
            if let Some((app, end)) = pending {
                self.client = rqhost::adopt_one_with_capabilities(
                    app,
                    end,
                    &mut self.ids,
                    1000,
                    host_capabilities(self.with_age),
                )
                .map(|(client, _)| client);
                self.note(
                    "age.adopted",
                    json!({ "adopted": self.client.is_some(), "hostDeclaresAge": self.with_age }),
                );
                if self.client.is_some() {
                    let live = LiveWindow::new(loop_, self.age_scale)?;
                    let logical = live.logical_size;
                    self.live = Some(live);
                    if let Some(rq) = self.client.as_mut() {
                        if let Some(surface) = rq.inner.endpoint.surface {
                            let _ = rq.inner.end.send(&ProtocolMsg::Frame(FrameMsg::Resize {
                                surface,
                                width: logical[0],
                                height: logical[1],
                            }));
                        }
                    }
                } else if !self.with_age {
                    return Err("__finish__".into());
                }
            } else if self.started.elapsed() > Duration::from_secs(30) {
                return Err("30 秒内没有 AGE 客户端接入".into());
            }
        }

        if EXIT_REQUESTED.load(Ordering::SeqCst) {
            self.initiate_close(loop_);
        }

        let Some(rq) = self.client.as_mut() else {
            return Ok(());
        };
        let (events, alive) = rqhost::pump_client(rq, &mut self.ids);
        let mut ime_req: Option<Option<auto_ui_runtime::ui::desktop_protocol::message::ImeReq>> =
            None;
        let mut saw_reclaim = false;
        for event in &events {
            match event {
                RqEvent::Reclaimed { .. } => saw_reclaim = true,
                RqEvent::ImeRequest { enabled } => ime_req = Some(enabled.clone()),
                _ => {}
            }
        }
        if let (Some(req_opt), Some(live)) = (ime_req, self.live.as_ref()) {
            match req_opt {
                Some(req) => {
                    live.window.set_ime_allowed(true);
                    live.window.set_ime_cursor_area(
                        LogicalPosition::new(req.cursor.x, req.cursor.y),
                        LogicalSize::new(req.cursor.w.max(1.0), req.cursor.h.max(1.0)),
                    );
                }
                None => {
                    live.window.set_ime_allowed(false);
                }
            }
        }
        if saw_reclaim && self.reclaimed_at.is_none() {
            self.reclaimed_at = Some(Instant::now());
        }
        let reclaimed_flushed = self
            .reclaimed_at
            .is_some_and(|at| at.elapsed() >= Duration::from_millis(150));
        if !alive || reclaimed_flushed {
            self.note(
                "age.disconnected",
                json!({ "alive": alive, "reclaimed": self.reclaimed_at.is_some() }),
            );
            return Err("__finish__".into());
        }

        let revision = rq.last_revision;
        if let Some(front) = rqhost::composed_v2(rq) {
            let front = front.clone();
            if self
                .live
                .as_ref()
                .is_none_or(|live| live.revision != Some(revision))
            {
                self.present_frame(&front, revision)?;
            }
        }
        if self
            .close_by
            .is_some_and(|deadline| Instant::now() > deadline)
        {
            return Err("AGE RenderHost 关闭握手超时".into());
        }
        Ok(())
    }

    fn finish(&mut self, loop_: &ActiveEventLoop, reason: &str) {
        if self.finished {
            loop_.exit();
            return;
        }
        self.finished = true;
        let presented_frames = self
            .live
            .as_ref()
            .map(|live| live.target.presented_frames())
            .unwrap_or(0);
        let mesh_uploads = self
            .live
            .as_ref()
            .map(|live| live.renderer.uploads())
            .unwrap_or(0);
        let released = self.live.take().map(|live| live.renderer.release());
        let released_targets = released.as_ref().and_then(|r| r.as_ref().ok()).copied();
        let release_error = released.as_ref().and_then(|r| r.as_ref().err().cloned());
        let shutdown = json!({
            "reason": reason,
            "hostDeclaresAge": self.with_age,
            "releasedTargets": released_targets,
            "releaseError": release_error,
            "presentedFrames": presented_frames,
            "meshUploads": mesh_uploads,
            "error": self.error.as_deref().filter(|e| *e != "__finish__"),
        });
        self.note("age.shutdown", shutdown.clone());
        if let Some(dir) = &self.report {
            let _ = std::fs::create_dir_all(dir);
            let mut summary = shutdown;
            summary["pid"] = json!(std::process::id());
            summary["notes"] = json!(self.notes);
            let _ = write_json_file(&dir.join("host-summary.json"), &summary);
        }
        self.client = None;
        self.serve.stop(&self.pipe);
        loop_.exit();
    }
}

impl ApplicationHandler for HostRunner {
    fn resumed(&mut self, _loop_: &ActiveEventLoop) {}

    fn window_event(&mut self, loop_: &ActiveEventLoop, id: WindowId, event: WindowEvent) {
        let Some(live) = self.live.as_ref() else {
            return;
        };
        if id != live.window.id() {
            return;
        }
        let scale = live.effective_scale(self.age_scale);
        match event {
            WindowEvent::CloseRequested => {
                self.initiate_close(loop_);
            }
            WindowEvent::Resized(phys) => {
                self.sync_window_geometry(phys);
            }
            WindowEvent::ScaleFactorChanged { scale_factor, .. } => {
                let effective = self.age_scale.unwrap_or(scale_factor as f32).max(1.0);
                let phys = self.live.as_ref().map(|l| l.window.inner_size());
                if let Some(phys) = phys {
                    self.sync_window_geometry(phys);
                }
                self.note("age.scale_changed", json!({ "scale": effective }));
            }
            WindowEvent::CursorMoved { position, .. } => {
                let point = position.to_logical::<f32>(scale as f64);
                self.cursor = [point.x, point.y];
                let [x, y] = self.cursor;
                if self.close_by.is_none() {
                    if let Some(client) = self.client.as_mut() {
                        client.forward_input(|wid| InputMsg::PointerMoved { wid, x, y });
                    }
                }
            }
            WindowEvent::MouseInput { state, button, .. } => {
                let btn = match button {
                    WinitButton::Left => MouseButton::Left,
                    WinitButton::Right => MouseButton::Right,
                    WinitButton::Middle => MouseButton::Middle,
                    _ => return,
                };
                let [x, y] = self.cursor;
                let (armed_ctrl, armed_shift) = wininput::active_modifiers();
                let modifiers = compose_modifiers(self.modifiers, armed_ctrl, armed_shift);
                if self.close_by.is_none() {
                    if let Some(client) = self.client.as_mut() {
                        client.forward_input(|wid| match state {
                            ElementState::Pressed => InputMsg::PointerPressed {
                                wid,
                                button: btn,
                                x,
                                y,
                                modifiers,
                            },
                            ElementState::Released => InputMsg::PointerReleased {
                                wid,
                                button: btn,
                                x,
                                y,
                                modifiers,
                            },
                        });
                    }
                }
            }
            WindowEvent::MouseWheel { delta, .. } => {
                let (dx, dy) = match delta {
                    winit::event::MouseScrollDelta::LineDelta(x, y) => {
                        (x * rqhost::WHEEL_LINE_PX, y * rqhost::WHEEL_LINE_PX)
                    }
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
                let vk = match event.physical_key {
                    PhysicalKey::Code(code) => vk_from_keycode(code),
                    _ => None,
                };
                let (armed_ctrl, armed_shift) = wininput::active_modifiers();
                let modifiers = compose_modifiers(self.modifiers, armed_ctrl, armed_shift);
                if event.state == ElementState::Pressed && (modifiers & 0b0110) == 0 {
                    let text_fallback = match &event.logical_key {
                        Key::Character(s) => Some(s.as_str()),
                        _ => None,
                    };
                    if let Some(text) = event.text.as_deref().or(text_fallback) {
                        for ch in text.chars().filter(|ch| !ch.is_control()) {
                            if let Some(client) = self.client.as_mut() {
                                client.forward_input(|wid| InputMsg::CharTyped { wid, ch });
                            }
                        }
                    }
                }
                if let (Some(key), Some(client)) = (vk, self.client.as_mut()) {
                    client.forward_input(|wid| match event.state {
                        ElementState::Pressed => InputMsg::KeyPressed {
                            wid,
                            key,
                            modifiers,
                        },
                        ElementState::Released => InputMsg::KeyReleased {
                            wid,
                            key,
                            modifiers,
                        },
                    });
                }
            }
            WindowEvent::Ime(ime) => {
                if self.close_by.is_some() {
                    return;
                }
                if let Some(client) = self.client.as_mut() {
                    match ime {
                        Ime::Preedit(text, cursor) => {
                            let selection = cursor.map(|(s, e)| (s as u32, e as u32));
                            client.forward_input(|wid| InputMsg::ImePreedit {
                                wid,
                                text,
                                selection,
                            });
                        }
                        Ime::Commit(text) => {
                            client.forward_input(|wid| InputMsg::ImeCommit { wid, text });
                        }
                        Ime::Disabled => {
                            client.forward_input(|wid| InputMsg::ImeCancelled { wid });
                        }
                        Ime::Enabled => {}
                    }
                }
            }
            WindowEvent::Focused(focused) => {
                if self.close_by.is_none() {
                    if let Some(client) = self.client.as_mut() {
                        client.forward_focus(focused);
                    }
                }
            }
            _ => {}
        }
    }

    fn about_to_wait(&mut self, loop_: &ActiveEventLoop) {
        if self.finished {
            loop_.exit();
            return;
        }
        if let Err(error) = self.poll(loop_) {
            let reason = if error == "__finish__" {
                "Closed"
            } else {
                self.error = Some(error);
                "Error"
            };
            self.finish(loop_, reason);
            return;
        }
        loop_.set_control_flow(ControlFlow::WaitUntil(
            Instant::now() + Duration::from_millis(8),
        ));
    }
}

fn write_json_file(path: &Path, value: &Value) -> Result<(), String> {
    let stage = path.with_extension("tmp");
    std::fs::write(&stage, value.to_string()).map_err(|e| e.to_string())?;
    std::fs::rename(&stage, path).map_err(|e| e.to_string())
}

fn run_client_on_pipe(pipe: &str, report: Option<&Path>) -> Result<ClientExit, String> {
    style::theme::set_dark_mode(false);
    style::theme::set_accent_name("emerald");
    code_editor::set_theme_source(false, "emerald");
    style::theme::set_window_width(DEFAULT_WIDTH);
    style::theme::set_window_height(DEFAULT_HEIGHT);

    let app = App::default();
    let source = AgeAppSource::new(app, DEFAULT_WIDTH, DEFAULT_HEIGHT);
    let (_, end) = rqhost::adopt(pipe, APP_NAME, 10_000)
        .map_err(|error| format!("AGE RenderHost 连接失败：{error:?}"))?;
    let mut pump = ClientPump::new(
        end,
        source,
        ClientConfig {
            app_name: APP_NAME.into(),
            title: "AutoPub".into(),
            width: DEFAULT_WIDTH,
            height: DEFAULT_HEIGHT,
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
        let err = format!("AGE RenderHost 未声明所需能力 {CAP_AGE_SCENE}");
        record_host_event(
            "age.capability_missing",
            json!({ "required": CAP_AGE_SCENE, "hostAdvertisedAge": false }),
        );
        if let Some(dir) = report {
            let _ = std::fs::create_dir_all(dir);
            let _ = write_json_file(
                &dir.join("client-summary.json"),
                &json!({ "exit": "CapabilityMissing", "hostAdvertisedAge": false, "required": CAP_AGE_SCENE }),
            );
        }
        return Err(err);
    }
    let (exit, mut source) = pump.run();
    source.ui.component_mut().shutdown_preview();
    if let Some(dir) = report {
        let _ = std::fs::create_dir_all(dir);
        let app = source.ui.component();
        let _ = write_json_file(
            &dir.join("client-summary.json"),
            &json!({
                "exit": format!("{exit:?}"),
                "hostAdvertisedAge": advertised,
                "required": CAP_AGE_SCENE,
                "docPath": app.doc.path,
                "displayRevision": app.preview.display.as_ref().map(|d| d.revision),
                "pages": app.preview.display.as_ref().map(|d| d.pages.len()).unwrap_or(0),
                "sidecarPid": app.preview.client.as_ref().map(|c| c.pid),
            }),
        );
    }
    Ok(exit)
}

/// 默认 Windows AGE 嵌入模式：主线程运行 AGE `SurfaceRuntime` 窗口宿主，工作线程运行 `App` 客户端。
pub(crate) fn run_embedded(
    age_scale: Option<f32>,
    with_age: bool,
) -> auto_ui_runtime::ui::AppResult<()> {
    AGE_ACTIVE.store(true, Ordering::SeqCst);
    EXIT_REQUESTED.store(false, Ordering::SeqCst);
    *SCALE_OVERRIDE.get_or_init(|| Mutex::new(None)).lock().unwrap() = age_scale;

    let (dialog_tx, dialog_rx) = mpsc::channel::<DialogRequest>();
    *DIALOG_TX.get_or_init(|| Mutex::new(None)).lock().unwrap() = Some(dialog_tx);

    let rand_id: u64 = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos() as u64)
        .unwrap_or(1);
    let pipe = format!("autopub-age-{}-{:x}", std::process::id(), rand_id & 0xFFFF_FFFF);
    let (serve, claim) =
        RqServe::start(&pipe).map_err(|e| format!("AGE RenderQueue 启动失败：{e:?}"))?;

    let client_pipe = pipe.clone();
    let client_thread = std::thread::Builder::new()
        .name("autopub-age-client".into())
        .spawn(move || run_client_on_pipe(&client_pipe, None))
        .map_err(|e| format!("启动 AGE 客户端线程失败：{e}"))?;

    let mut runner = HostRunner {
        pipe: pipe.clone(),
        serve,
        _claim: claim,
        ids: RqIds::default(),
        client: None,
        live: None,
        with_age,
        age_scale,
        embedded: true,
        report: None,
        dialog_rx: Some(dialog_rx),
        close_by: None,
        reclaimed_at: None,
        cursor: [0.0; 2],
        modifiers: 0,
        started: Instant::now(),
        notes: Vec::new(),
        error: None,
        finished: false,
    };

    let event_loop = EventLoop::new().map_err(|e| e.to_string())?;
    let loop_err = event_loop.run_app(&mut runner).err().map(|e| e.to_string());
    if runner.live.is_some() {
        let released = runner.live.take().map(|live| live.renderer.release());
        record_host_event(
            "age.shutdown",
            json!({
                "reason": "LoopEnded",
                "releasedTargets": released.as_ref().and_then(|r| r.as_ref().ok()).copied(),
                "error": loop_err,
            }),
        );
    }
    runner.serve.stop(&pipe);
    *DIALOG_TX.get_or_init(|| Mutex::new(None)).lock().unwrap() = None;

    let client_result = client_thread
        .join()
        .map_err(|_| "AGE 客户端线程 panic".to_string())?;
    let client_exit_str = match &client_result {
        Ok(exit) => format!("{exit:?}"),
        Err(err) => err.clone(),
    };
    record_host_event(
        "age.client_exit",
        json!({ "clientExit": client_exit_str }),
    );
    AGE_ACTIVE.store(false, Ordering::SeqCst);

    if let Some(err) = loop_err.or(runner.error) {
        return Err(err.into());
    }
    match client_result {
        Ok(ClientExit::Closed) => Ok(()),
        Ok(other) => Err(format!("AGE 会话异常结束：{other:?}").into()),
        Err(err) => Err(err.into()),
    }
}

/// 显式双进程宿主入口（`auto-pub --age-host <pipe> [--report <dir>] [--no-age]`）。
pub(crate) fn run_standalone_host(
    pipe: &str,
    report: &Path,
    with_age: bool,
    age_scale: Option<f32>,
) -> auto_ui_runtime::ui::AppResult<()> {
    std::fs::create_dir_all(report).map_err(|e| e.to_string())?;
    let (serve, claim) =
        RqServe::start(pipe).map_err(|e| format!("AGE RenderQueue 启动失败：{e:?}"))?;
    let mut runner = HostRunner {
        pipe: pipe.to_string(),
        serve,
        _claim: claim,
        ids: RqIds::default(),
        client: None,
        live: None,
        with_age,
        age_scale,
        embedded: false,
        report: Some(report.to_path_buf()),
        dialog_rx: None,
        close_by: None,
        reclaimed_at: None,
        cursor: [0.0; 2],
        modifiers: 0,
        started: Instant::now(),
        notes: Vec::new(),
        error: None,
        finished: false,
    };
    let event_loop = EventLoop::new().map_err(|e| e.to_string())?;
    let loop_err = event_loop.run_app(&mut runner).err().map(|e| e.to_string());
    if runner.live.is_some() {
        let released = runner.live.take().map(|live| live.renderer.release());
        let summary = json!({
            "pid": std::process::id(),
            "hostDeclaresAge": with_age,
            "abnormalExit": true,
            "releasedTargets": released.as_ref().and_then(|r| r.as_ref().ok()).copied(),
            "releaseError": released.as_ref().and_then(|r| r.as_ref().err().cloned()),
            "notes": runner.notes,
            "error": loop_err.clone().or_else(|| runner.error.clone()),
        });
        let _ = write_json_file(&report.join("host-summary.json"), &summary);
    }
    runner.serve.stop(pipe);
    if let Some(err) = loop_err.or_else(|| runner.error.filter(|e| e != "__finish__")) {
        return Err(err.into());
    }
    Ok(())
}

/// 显式双进程客户端入口（`auto-pub --age-client <pipe> [--report <dir>]`）。
pub(crate) fn run_standalone_client(
    pipe: &str,
    report: &Path,
) -> auto_ui_runtime::ui::AppResult<()> {
    AGE_ACTIVE.store(true, Ordering::SeqCst);
    let result = run_client_on_pipe(pipe, Some(report));
    AGE_ACTIVE.store(false, Ordering::SeqCst);
    match result {
        Ok(ClientExit::Closed) => Ok(()),
        Ok(other) => Err(format!("AGE 客户端退出：{other:?}").into()),
        Err(err) => Err(err.into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paper_navigation_agrees_across_age_editors() {
        use auto_pub::preview::Display;
        let _lock = visual::EDITOR.lock().unwrap_or_else(|e| e.into_inner());
        style::theme::set_window_width(1280.);
        // Captured from the real publication session, including both offset
        // units. Check the entire input before trusting the recorded anchors.
        let fixture: Value =
            serde_json::from_str(include_str!("../../../tests/fixtures/editor-paper.json"))
                .unwrap();
        let path =
            auto_pub::resources::sample("paper.ad").expect("set AUTOPUB_AUTODOWN to publishing");
        let mut app = App::default();
        app.doc = DocumentState::open(&path).unwrap();
        assert_eq!(sha256_hex(app.doc.text.as_bytes()), fixture["sourceHash"]);
        app.push_editor_text();
        let revision = fixture["revision"].as_u64().unwrap();
        let outline = Outline::parse(app.doc.revision, &fixture["outline"]).unwrap();
        let method = outline
            .headings
            .iter()
            .position(|h| h.id == "sec-method")
            .unwrap();
        let line = outline.headings[method].line;
        let mut origins: Vec<Origin> = serde_json::from_value(fixture["origins"].clone()).unwrap();
        for origin in &mut origins {
            origin.origin.as_mut().unwrap().file = path.display().to_string();
        }
        app.outline = Some(outline);
        app.preview.source_path = Some(path);
        app.preview
            .revision_texts
            .insert(revision, app.doc.text.clone());
        app.preview.revision = revision;
        app.preview.status = Status::Success;
        app.preview.display = Some(Display {
            revision,
            origins,
            pages: serde_json::from_value(fixture["pages"].clone()).unwrap(),
            pdf_hash: fixture["pdfHash"].as_str().unwrap().into(),
            manifest_hash: String::new(),
            manifest: Value::Null,
            timings: Value::Null,
        });
        let mut source = AgeAppSource::new(app, 1280., 800.);
        let at_method = |app: &App, visual, action| {
            assert_eq!(app.writing.visual(), visual, "{action} changed editor");
            assert_eq!(
                app.writing_cursor().map(|c| c.0),
                Some(line),
                "{action} visual={visual}"
            );
        };
        for visual in [false, true] {
            if source.ui.component().writing.visual() != visual {
                source.ui.component_mut().on(Msg::SwitchEditor);
            }
            source.render_frame_v2();
            source.ui.component_mut().on(Msg::OutlinePick(method));
            at_method(source.ui.component(), visual, "outline");
            source.ui.component_mut().selected = None;
            source.on_input(&InputMsg::KeyPressed {
                wid: 1,
                key: 0x42,
                modifiers: 2,
            });
            let app = source.ui.component_mut();
            assert_eq!(
                app.preview.origins()[app.selected.unwrap()].node,
                "sec-method"
            );
            app.focus_source(8, 0);
            source.on_input(&InputMsg::KeyPressed {
                wid: 1,
                key: 0x47,
                modifiers: 2,
            });
            at_method(source.ui.component(), visual, "Ctrl+G");
            source.ui.component_mut().focus_source(8, 0);
            source
                .ui
                .component_mut()
                .on(Msg::Query("方法 Method".into()));
            source.render_frame_v2();
            let app = source.ui.component_mut();
            app.on(Msg::FindNext);
            at_method(app, visual, "find");
            app.focus_source(8, 0);
            app.preview.diagnostics = vec![serde_json::from_value(json!({
                "code":"W_LOCATION", "key":"方法 Method"
            }))
            .unwrap()];
            app.on(Msg::DiagPick(0));
            at_method(app, visual, "diagnostic");
            assert!(!app.doc.is_dirty());
            assert_eq!(app.doc.revision, 0);
            assert!(app.preview.display_is_current());
        }
    }

    #[test]
    fn visual_ime_commit_crosses_age_once_and_blocks_mid_composition_switch() {
        let _lock = visual::EDITOR.lock().unwrap_or_else(|e| e.into_inner());
        style::theme::set_window_width(1280.);
        let mut app = App::default();
        let initial = "# 方法\n\n正文\n\n- 列表";
        app.doc.set_text(initial);
        app.push_editor_text();
        if !app.writing.visual() {
            app.on(Msg::SwitchEditor);
        }
        let rev = app.doc.revision;
        let mut source = AgeAppSource::new(app, 1280., 800.);
        source.render_frame_v2();
        let (x, y, button) = (278., 190., MouseButton::Left);
        source.on_input(&InputMsg::PointerMoved { wid: 1, x, y });
        source.on_input(&InputMsg::PointerPressed {
            wid: 1,
            x,
            y,
            button,
            modifiers: 0,
        });
        source.on_input(&InputMsg::PointerReleased {
            wid: 1,
            x,
            y,
            button,
            modifiers: 0,
        });
        source.on_input(&InputMsg::KeyPressed {
            wid: 1,
            key: 0x24,
            modifiers: 0,
        });
        source.on_input(&InputMsg::ImePreedit {
            wid: 1,
            text: "yanjiu".into(),
            selection: Some((6, 6)),
        });
        source.ui.component_mut().on(Msg::SwitchEditor);
        assert!(source.ui.component().writing.visual());
        assert_eq!(source.ui.component().doc.revision, rev);
        source.on_input(&InputMsg::ImeCommit {
            wid: 1,
            text: "研究🙂".into(),
        });
        source.render_frame_v2();
        let edited = initial.replace("方法", "研究🙂方法");
        assert_eq!(source.ui.component().doc.text, edited);
        assert_eq!(source.ui.component().doc.revision, rev + 1);
        source.on_input(&InputMsg::KeyPressed {
            wid: 1,
            key: 0x5A,
            modifiers: 2,
        });
        assert_eq!(source.ui.component().doc.text, initial);
        source.ui.component_mut().on(Msg::SwitchEditor);
        assert!(!source.ui.component().writing.visual());
        source.on_input(&InputMsg::KeyPressed {
            wid: 1,
            key: 0x59,
            modifiers: 2,
        });
        assert_eq!(source.ui.component().doc.text, edited);
    }

    #[test]
    fn vk_mapping_covers_control_and_alnum_keys() {
        assert_eq!(vk_from_keycode(KeyCode::Backspace), Some(0x08));
        assert_eq!(vk_from_keycode(KeyCode::Tab), Some(0x09));
        assert_eq!(vk_from_keycode(KeyCode::Enter), Some(0x0D));
        assert_eq!(vk_from_keycode(KeyCode::Escape), Some(0x1B));
        assert_eq!(vk_from_keycode(KeyCode::ArrowDown), Some(0x28));
        assert_eq!(vk_from_keycode(KeyCode::Digit5), Some(0x35));
        assert_eq!(vk_from_keycode(KeyCode::KeyB), Some(0x42));
        assert_eq!(vk_from_keycode(KeyCode::KeyZ), Some(0x5A));
    }

    #[test]
    fn modifier_merge_and_shortcut_routing() {
        assert_eq!(compose_modifiers(0, true, false), 0b0010);
        assert_eq!(compose_modifiers(0b0100, true, true), 0b0111);
        assert_eq!(shortcut_combo(0x42, 0b0010).as_deref(), Some("Ctrl+B"));
        assert_eq!(shortcut_combo(0x53, 0b0010).as_deref(), Some("Ctrl+S"));
        // Ctrl+Z/Y/C/V/X/A stay with CodeEditor.
        for vk in [0x5A, 0x59, 0x43, 0x56, 0x58, 0x41] {
            assert_eq!(shortcut_combo(vk, 0b0010), None);
        }
        assert_eq!(shortcut_combo(0x09, 0).as_deref(), Some("Tab"));
        assert_eq!(shortcut_combo(0x09, 0b0001).as_deref(), Some("Shift+Tab"));
    }
}
