//! AutoPub 原生壳的共享模块：出版会话客户端、资源定位、锚点几何与证据记录。

pub mod anchors;
pub mod annotations;
pub mod doc;
pub mod outline;
pub mod evidence;
pub mod presets;
pub mod recover;
pub mod preview;
pub mod resources;
pub mod session;
pub mod wininput;

pub use anchors::{hit_anchor, origin_for_offset, Origin};
pub use preview::{Diag, Display, PreviewEvent, PreviewModel, Status};
pub use session::{HostError, Reply, SessionClient};

/// 页面视口的滚动控制器句柄（view 侧 `ScrollControllerBinding` 与滚动意图共用）。
pub const PAGE_PANE: &str = "autopub-page-pane";

/// 把页面视口滚到绝对逻辑偏移 `(x, y)`。视口尚未完成首次测量时意图会保留到
/// 下一拍，调用方无需等待。
pub fn scroll_page_pane_to(x: f32, y: f32) {
    // 普通组件路径由 view 的 `.auto_scroll()` + `.offset()` 写入待处理偏移，渲染层
    // 在下一次更新时执行 scroll_to；这里只更新应用状态，view 每帧读取。
    PENDING_SCROLL.with(|slot| slot.set((x, y)));
}

thread_local! {
    /// 页面视口最近一次程序化请求的滚动偏移。
    static PENDING_SCROLL: std::cell::Cell<(f32, f32)> = const { std::cell::Cell::new((0.0, 0.0)) };
}

/// 页面视口最近一次程序化请求的滚动偏移（view 侧传给 `.offset()`）。
pub fn page_pane_scroll() -> (f32, f32) {
    PENDING_SCROLL.with(|slot| slot.get())
}

