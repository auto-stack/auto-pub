//! 对照实验：仅 winit 的最小窗口，向自身投递 WM_MOUSEMOVE / WM_KEYDOWN，
//! 统计 winit 是否产生 CursorMoved / KeyboardInput 事件。输出一行 JSON。
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::Arc;
use winit::event_loop::{ActiveEventLoop, EventLoop};
use winit::event::WindowEvent;
use winit::event_loop::ControlFlow;
use winit::platform::run_on_demand::EventLoopExtRunOnDemand;
use winit::window::Window;

static MOVES: AtomicU32 = AtomicU32::new(0);
static KEYS: AtomicU32 = AtomicU32::new(0);

#[derive(Default)]
struct App {
    window: Option<Arc<Window>>,
}

impl winit::application::ApplicationHandler for App {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.window.is_none() {
            let attrs = Window::default_attributes().with_title("winit ping").with_inner_size(winit::dpi::LogicalSize::new(640.0, 480.0));
            self.window = event_loop.create_window(attrs).ok().map(Arc::new);
        }
    }
    fn window_event(&mut self, _loop: &ActiveEventLoop, _id: winit::window::WindowId, event: WindowEvent) {
        match event {
            WindowEvent::CursorMoved { .. } => {
                MOVES.fetch_add(1, Ordering::SeqCst);
            }
            WindowEvent::KeyboardInput { .. } => {
                KEYS.fetch_add(1, Ordering::SeqCst);
            }
            _ => {}
        }
    }
}

fn main() {
    let mut event_loop = EventLoop::new().expect("event loop");
    event_loop.set_control_flow(ControlFlow::Wait);
    let mut app = App::default();
    let mover = std::thread::spawn(|| {
        std::thread::sleep(std::time::Duration::from_millis(1500));
        let hwnd = auto_pub::wininput::find_main_window().expect("window");
        auto_pub::wininput::install_counter(hwnd);
        for i in 0..5 {
            auto_pub::wininput::post_mouse_move(hwnd, 100 + i * 10, 200 + i * 10);
            auto_pub::wininput::post_key(hwnd, 0x41, false);
            std::thread::sleep(std::time::Duration::from_millis(60));
        }
        std::thread::sleep(std::time::Duration::from_millis(800));
        let seen = auto_pub::wininput::seen_counts();
        println!("RESULT {{\"cursorMoved\":{}, \"keyboardInput\":{}, \"wndprocSeen\":{:?}}}", MOVES.load(Ordering::SeqCst), KEYS.load(Ordering::SeqCst), seen);
        std::process::exit(0);
    });
    let _ = event_loop.run_app_on_demand(&mut app);
    let _ = mover.join();
}
